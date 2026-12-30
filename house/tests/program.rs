//! The program itself, started with a folder and a port of its own, and asked over real connections.

mod program {
    mod readers;
    mod start;

    #[cfg(debug_assertions)]
    mod book;
    #[cfg(debug_assertions)]
    mod connections;
}

use house::wire::{Kind, answer};
use sha2::{Digest, Sha256};
use std::fs::{self, DirBuilder, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};
use std::{env, thread};

const DAY: u64 = 86_400_000;
const VALUES: &str = "/api/home/v2/values?ask=for-this-question-only";
const NAMES: &str = "/api/home/v2/names?ask=for-this-question-only";
const LINE: &str = "/api/home/v2/changes";
const HERE: &str = "event: here\ndata: {}\n\n";
const RUN: [&str; 2] = ["run", "settings"];
#[cfg(debug_assertions)] // Only a program that was built for its tests takes their word for the clock.
const WITH_A_CLOCK: [&str; 3] = ["run", "settings", "clock-is-set"];
const NO_CLOCK: &str = "The clock of this machine was not set, or it went back. Nobody gets an answer.";

/// The head of a question as a browser on our own page sends it, and as our app does.
const BROWSER: &str = "GET WAY HTTP/1.1\r\nHost: house.test:8443\r\nConnection: keep-alive\r\nsec-ch-ua-mobile: ?0\r\n\
    User-Agent: Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36\r\n\
    Accept: */*\r\nSec-Fetch-Site: same-origin\r\nSec-Fetch-Mode: cors\r\nSec-Fetch-Dest: empty\r\n\
    Referer: https://house.test:8443/\r\nAccept-Encoding: gzip, deflate, br, zstd\r\nAccept-Language: de-DE,de;q=0.9\r\n\
    Cookie: look=dark; __Host-cave=WORD\r\n\r\n";
const APP: &str = "GET WAY HTTP/1.1\r\nHost: house.test:8443\r\nOrigin: https://house.test:8443\r\n\
    Cookie: __Host-cave=WORD\r\nAccept: */*\r\nUser-Agent: Cave/7 CFNetwork/3860.200.71 Darwin/25.1.0\r\n\
    Accept-Language: de-DE,de;q=0.9\r\nAccept-Encoding: gzip, deflate, br\r\nConnection: keep-alive\r\n\r\n";

/// The owner, a guest who may see one room, and somebody whose key was just taken away.
const BOOK: &str = r#"{"form":"house-book-1","latest":LATEST,"people":[
    {"id":"ada","owner":true,"rooms":null,"key_taken_away":null},
    {"id":"ben","owner":false,"rooms":["room-1"],"key_taken_away":null},
    {"id":"cem","owner":false,"rooms":[],"key_taken_away":LATEST}],"sessions":[SESSIONS]}"#;

fn head(from: &str, way: &str, session: &str) -> String {
    from.replace("WAY", way).replace("WORD", &word(session))
}

/// The 43 signs of a session.
fn word(session: &str) -> String {
    format!("{session:_<43}")
}

/// A session as it stands in the book.
fn session(name: &str, person: &str, began: u64, last_used: u64) -> String {
    let mark: String = Sha256::digest(word(name)).iter().map(|byte| format!("{byte:02x}")).collect();
    let moments = format!(r#""began":{began},"last_used":{last_used},"closed":false,"last_yes":null"#);
    format!(r#"{{"mark":"{mark}","person":"{person}",{moments}}}"#)
}

fn now() -> u64 {
    SystemTime::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

/// What comes on a line up to the end of the next word. It is empty when the line has ended.
fn next_word(line: &mut BufReader<TcpStream>, milliseconds: u64) -> String {
    line.get_ref().set_read_timeout(Some(Duration::from_millis(milliseconds))).unwrap();
    let mut word = String::new();
    while !word.ends_with("\n\n") && line.read_line(&mut word).expect("a word or an end in time") > 0 {}
    word
}

/// For ten seconds at most.
fn waits_until(what: &str, is_so: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < Duration::from_secs(10), "after ten seconds still not: {what}");
        thread::sleep(Duration::from_millis(2));
    }
}

/// The one sentence of a program that does not start. It ends with a 1 and says nothing else. One that hangs is stopped
/// after ten seconds, and that is another number.
fn sentence(house: &House, words: &[&str]) -> String {
    let mut program = Command::new("timeout");
    program.current_dir(&house.folder).envs(house.environment.clone());
    program.args(["10", env!("CARGO_BIN_EXE_house")]).args(words);
    let output = program.output().unwrap();
    let said = String::from_utf8(output.stderr).unwrap();
    assert_eq!((output.status.code(), said.lines().count(), output.stdout.len()), (Some(1), 1, 0), "{words:?}: {said}");
    said.trim_end().to_owned()
}

/// The program and its folder. Both go away with the test, also when it fails.
struct House {
    folder: PathBuf,
    port: u16,
    /// What the settings say about the home.
    home: String,
    child: Option<Child>,
    /// What only the program finds in its environment.
    environment: Vec<(&'static str, PathBuf)>,
}

impl House {
    /// It does not run yet. Its book has the sessions `owner` and `guest`, and these.
    fn new(name: &str, latest: u64, more: &[String]) -> House {
        let folder = env::temp_dir().join(format!("house-program-{name}-{}", std::process::id()));
        let home = r#""home":"invented""#.to_owned();
        let house = House { folder, port: 0, home, child: None, environment: Vec::new() };
        DirBuilder::new().recursive(true).mode(0o700).create(house.folder.join("home")).unwrap();
        let own = [session("owner", "ada", latest - DAY, latest), session("guest", "ben", latest - DAY, latest)];
        let sessions = [&own[..], more].concat().join(",");
        let book = BOOK.replace("LATEST", &latest.to_string()).replace("SESSIONS", &sessions);
        let mut file = File::options().write(true).create_new(true).mode(0o600).open(house.book()).unwrap();
        file.write_all(book.as_bytes()).unwrap();
        house
    }

    fn book(&self) -> PathBuf {
        self.folder.join("home/book")
    }

    fn settings(&self) -> String {
        let (port, book, home) = (self.port, self.book(), &self.home);
        format!(r#"{{"address":"https://house.test:8443","port":{port},"book":{book:?},{home}}}"#)
    }

    fn program(&self, words: &[&str]) -> Command {
        let mut program = Command::new(env!("CARGO_BIN_EXE_house"));
        program.current_dir(&self.folder).args(words);
        program.env_remove("RUNTIME_DIRECTORY").envs(self.environment.clone());
        program
    }

    /// From now on the program asks this function in C, and not the kernel.
    fn asks_no_kernel(&mut self, function: &str) {
        let [source, library] = ["kernel.c", "kernel.so"].map(|name| self.folder.join(name));
        fs::write(&source, function).unwrap();
        let made = Command::new("cc").args(["-shared", "-fPIC", "-o"]).args([&library, &source]).status();
        assert!(made.unwrap().success());
        self.environment = vec![("LD_PRELOAD", library)];
    }

    /// Starts it on a free port, and its log goes here.
    fn runs(&mut self, words: &[&str], log: Stdio) {
        self.dies();
        self.port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        fs::write(self.folder.join("settings"), self.settings()).unwrap();
        let mut program = self.program(words);
        self.child = Some(program.stdin(Stdio::null()).stdout(Stdio::null()).stderr(log).spawn().unwrap());
    }

    /// The same with a log that can be read. When somebody else was faster and has the port now, it tries another one.
    fn starts(&mut self, words: &[&str]) {
        self.runs(words, File::create(self.folder.join("log")).unwrap().into());
        waits_until("a line in the log", || self.log().ends_with('\n'));
        if self.log() == "port: address in use.\n" {
            self.starts(words);
        }
    }

    /// One for the connections, one for the home, one for the minute, one for the log, and one for each open connection.
    fn threads(&self) -> usize {
        fs::read_dir(format!("/proc/{}/task", self.child.as_ref().unwrap().id())).unwrap().count()
    }

    fn log(&self) -> String {
        fs::read_to_string(self.folder.join("log")).unwrap()
    }

    fn dies(&mut self) {
        if let Some(mut child) = self.child.take() {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }

    /// Kills it. Its whole log is the line of the start and these troubles, so nothing else ever got into it.
    fn is_killed_after(&mut self, troubles: &[&str]) {
        waits_until("all lines in the log", || self.log().lines().count() > troubles.len());
        self.dies();
        let home = if self.home.contains("invented") { "invented" } else { "in a file" };
        let start = format!("The house answers on port {}. Its home is {home}.", self.port);
        assert_eq!(self.log().lines().collect::<Vec<_>>(), [&[start.as_str()], troubles].concat());
    }

    fn sends(&self, bytes: &str) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        stream.write_all(bytes.as_bytes()).unwrap();
        stream
    }

    /// The whole answer. It ends when the program closes the connection.
    fn asks(&self, head: &str) -> String {
        let mut answer = String::new();
        self.sends(head).read_to_string(&mut answer).unwrap();
        answer
    }
}

impl Drop for House {
    fn drop(&mut self) {
        self.dies();
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Asks every kind of question once as a browser and once as our app. Without a clock only a wrong head is no 503.
fn asks_everything(name: &str, words: &[&str], clock_is_set: bool) {
    let latest = now();
    let of = |name, person, began, last_used| session(name, person, latest - began * DAY, latest - last_used * DAY);
    let closed = of("closed", "ada", 1, 0).replace(r#""closed":false"#, r#""closed":true"#);
    let over = [closed, of("unused", "ada", 31, 30), of("old", "ada", 180, 0), of("no-key", "cem", 1, 0)];
    let mut house = House::new(name, latest, &over);
    house.environment.push(("RUNTIME_DIRECTORY", house.folder.clone()));
    house.starts(words);
    let room = |id: &str| format!("{VALUES}&room={id}");
    for from in [BROWSER, APP] {
        let other = from.replace("same-origin", "cross-site").replace("Origin: https://house", "Origin: https://other");
        let with_body = from.replace("\r\n\r\n", "\r\nContent-Length: 2\r\n\r\n{}");
        let cases = [
            (200, "the values of the home", head(from, VALUES, "owner")),
            (200, "the values of a room", head(from, &room("room-1"), "guest")),
            (200, "the names", head(from, NAMES, "guest")),
            (400, "a way that is not there", head(from, "/api/home/v2/lamps", "owner")),
            (400, "another method", head(&from.replace("GET", "POST"), VALUES, "owner")),
            (401, "no session", head(&from.replace("__Host-cave", "cave"), VALUES, "owner")),
            (401, "a session that nobody knows", head(from, VALUES, "nobody")),
            (401, "a session that was closed", head(from, VALUES, "closed")),
            (401, "a session that nobody has used for 30 days", head(from, VALUES, "unused")),
            (401, "a session of 180 days", head(from, VALUES, "old")),
            (401, "a session whose key was taken away", head(from, VALUES, "no-key")),
            (403, "from the page of somebody else", head(&other, VALUES, "owner")),
            (403, "for another host", head(&from.replace("Host: house", "Host: other"), VALUES, "owner")),
            (403, "a room that he may not see", head(from, &room("room-2"), "guest")),
            (403, "a room that is not there", head(from, &room("cellar"), "owner")),
        ];
        let wrong_heads = [
            (400, "a body behind the head", head(&with_body, VALUES, "owner")),
            (400, "a head of HTTP/1.0 from nobody", head(&from.replace("/1.1", "/1.0"), VALUES, "nobody")),
            (400, "a head that is too long", head(from, &"a".repeat(16_384), "owner")[..16_384].to_owned()),
        ];
        let cases = cases.map(|(status, case, head)| (if clock_is_set { status } else { 503 }, case, head));
        for (status, case, question) in cases.into_iter().chain(wrong_heads) {
            let text = house.asks(&question);
            let body = text.split_once("\r\n\r\n").expect("a whole head").1;
            let kind = if status == 200 { Kind::Json } else { Kind::Nothing };
            assert_eq!(text.as_bytes(), answer(status, kind, body.as_bytes()), "{case}");
            assert_eq!(body.contains(r#""ask":"for-this-question-only""#), status == 200, "{case}");
        }
    }
    house.is_killed_after(if clock_is_set { &[] } else { &[NO_CLOCK] });
    assert!(words == RUN || !house.folder.join("clock-was-set").exists(), "the word of a test gets into no note");
}

#[cfg(debug_assertions)]
#[test]
fn every_kind_of_question_gets_its_answer() {
    asks_everything("answers", &WITH_A_CLOCK, true);
}
