//! The program itself, started and killed between a bridge and a house that are only played here.
//! It asks no address that is not private, so this machine needs a private one of its own.

use graviola::hashing::{Hash, Sha256};
use hue_reader::things::HERE;
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, DnType, IsCa, KeyPair};
use rcgen::{ExtendedKeyUsagePurpose, PKCS_ECDSA_P256_SHA256};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use rustls_graviola::default_provider;
use std::fs::{self, DirBuilder, File, Permissions};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener};
use std::os::unix::fs::{
    DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, chown, symlink,
};
use std::os::{fd::AsRawFd, unix::net::UnixListener, unix::net::UnixStream};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{env, ops::Range, path::PathBuf, thread};

const KEY: &str = "invented-key-of-the-tests";
const FOUR: [&str; 4] = ["device", "zigbee_connectivity", "room", "light"];
const ALL: [&str; 5] = ["ceiling", "stove", "sofa", "window", "attic"];

/// Three lamps, a plug that the owner has called a lamp, and a number that no lamp has.
const THINGS: &str = r#"{"things":[
    {"thing":"ceiling","lamp":"a0000000-0000-4000-8000-000000000001"},
    {"thing":"stove","lamp":"a0000000-0000-4000-8000-000000000003"},
    {"thing":"sofa","lamp":"a0000000-0000-4000-8000-000000000008"},
    {"thing":"window","lamp":"a0000000-0000-4000-8000-000000000005"},
    {"thing":"attic","lamp":"a0000000-0000-4000-8000-000000000099"}]}"#;

/// What the house hears about them. In the place of AT stands when the lights were asked.
const KNOWN: &str = r#"{"word":"report","thing":"ceiling","at":AT,"holds":90,"on":true,"brightness":10000}
{"word":"report","thing":"stove","at":AT,"holds":90,"on":false,"brightness":4250}
{"word":"report","thing":"sofa","at":AT,"holds":90,"on":true,"brightness":5512}
{"word":"doubt","thing":"window","at":AT,"why":"unfit"}
{"word":"doubt","thing":"attic","at":AT,"why":"silent"}
"#;

const NOT_THERE: &str = "Things of the list that no lamp at the bridge has: 1.";
const CLOSED: &str = "The house has closed the connection.";
const HOUSE_SPOKE: &str = "The house says something, and nobody here listens to it.";

/// What the bridge sends instead of its good answer. Mostly this is the word that the program then
/// has to say. When nothing is left to send, the bridge stays silent.
fn instead_of(good: String, does: &str) -> String {
    match does {
        "good" | "NoProof" => good,
        "changed" => good
            .replace(r#"{"on":false}"#, r#"{"on":true }"#)
            .replace(r#"/8","type":"light"#, r#"/8","type":"gone!"#),
        "OtherStatus" => good.replace("200 OK", "503 Service Unavailable"),
        "Redirect" => good.replace("200 OK", "302 Found\r\nLocation: /light"),
        "HeaderTwice" => good.replace("Content-L", "content-length: 1\r\nContent-L"),
        "OtherContent" => good.replace("application/json", "text/html"),
        "TooLong" => good.replace("Length: ", "Length: 9999"),
        "CutOff" => good.chars().take(1_000).collect(),
        "TooLate" => String::new(),
        "BadAnswer" => whole(r#"{"errors":[],"data":[{"id":"a0000000-"#),
        "an error" => whole(r#"{"errors":[{"description":"x"}],"data":[]}"#),
        "empty" => whole(""),
        _ => panic!("no bridge does this: {does}"),
    }
}

/// The clock of the kernel, but the file takes the stopwatch away. That is number 7.
const CLOCK: &str = r#"
    #include <sys/syscall.h>
    #include <unistd.h>
    int clock_gettime(long clock, void *time) {
        int is_gone = clock == 7 && !access("no-stopwatch", F_OK);
        return is_gone ? -1 : syscall(SYS_clock_gettime, clock, time);
    }"#;

/// How the bridge answers from now on, one question after the other. The last one stays.
type Script = Mutex<Vec<&'static str>>;
/// What the bridge was asked, and when.
type Asked = Mutex<Vec<(u64, String)>>;

/// All that stands around the program. It goes away with the test, also when the test fails.
struct Stage {
    folder: PathBuf,
    bridge: Arc<(Script, Asked)>,
    program: Option<Child>,
    house_user: u32,
    /// A library with functions that it asks in the place of the kernel, if there is one.
    kernel: &'static str,
}

impl Stage {
    fn new(name: &str) -> Stage {
        let folder = env::temp_dir().join(format!("hue-reader-{name}-{}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&folder).unwrap();
        let house_user = fs::metadata(&folder).unwrap().uid();
        let stage = Stage { folder, bridge: Arc::default(), program: None, house_user, kernel: "" };
        let listener = TcpListener::bind((own_address(), 0)).unwrap();
        let (ip, port) = (own_address(), listener.local_addr().unwrap().port());
        let maker = sign("root-bridge", None);
        let sum = Sha256::hash(maker.der());
        let sum: String = sum.as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
        stage.writes("ca.pem", &maker.pem());
        stage.writes("ca.sha256", &sum);
        let binding = format!(r#"{{"ip":"{ip}","port":{port},"bridge_id":"ecb5fafffe000001"}}"#);
        stage.writes("binding.json", &binding);
        stage.writes("app.key", KEY);
        stage.writes("things", THINGS);
        stage.bridge_does(&["good"]);
        let bridge = stage.bridge.clone();
        let shows = [1, 2].map(|n| config(&sign(&format!("ecb5fafffe00000{n}"), Some(&maker))));
        thread::spawn(move || plays_the_bridge(&listener, &shows, &bridge.0, &bridge.1));
        stage
    }

    fn writes(&self, name: &str, text: &str) {
        fs::write(self.folder.join(name), text).unwrap();
        fs::set_permissions(self.folder.join(name), Permissions::from_mode(0o600)).unwrap();
    }

    fn bridge_does(&self, script: &[&'static str]) {
        *self.bridge.0.lock().unwrap() = script.to_vec();
    }

    /// When the bridge was asked, and for what. This also shows that nothing else ever came to it.
    fn asked(&self) -> (Vec<u64>, Vec<&'static str>) {
        let asked = self.bridge.1.lock().unwrap();
        asked.iter().map(|(moment, question)| (*moment, name_of(question))).unzip()
    }

    /// From now on the house listens, at a new socket.
    fn house(&self) -> UnixListener {
        let _ = fs::remove_file(self.folder.join("house"));
        let house = UnixListener::bind(self.folder.join("house")).unwrap();
        house.set_nonblocking(true).unwrap();
        house
    }

    /// It has started when this comes back.
    fn starts(&mut self, more: &[&str]) {
        let log = File::create(self.folder.join("log")).unwrap();
        self.starts_with_log(more, log.into());
        waits_until("the line of the start", || self.reads("log").ends_with('\n'));
    }

    /// The house listens, the program starts, and this is their first connection.
    fn begins(&mut self, more: &[&str]) -> (UnixListener, UnixStream) {
        let house = self.house();
        self.starts(more);
        let talk = comes(&house, 0..4_000);
        (house, talk)
    }

    fn starts_with_log(&mut self, more: &[&str], log: Stdio) {
        let mut program = Command::new(env!("CARGO_BIN_EXE_hue-reader"));
        program.current_dir(&self.folder).args(["run", ".", "things", "house", "--house-user"]);
        program.arg(self.house_user.to_string()).args(more).env("LD_PRELOAD", self.kernel);
        self.program = Some(program.stdin(Stdio::null()).stderr(log).spawn().unwrap());
    }

    fn asks_no_kernel(&mut self, functions: &str) {
        self.writes("kernel.c", functions);
        let mut makes = Command::new("cc");
        makes.current_dir(&self.folder).args(["-shared", "-fPIC", "-o", "kernel.so", "kernel.c"]);
        assert!(makes.status().unwrap().success());
        self.kernel = "./kernel.so";
    }

    /// The number with which the program ends by itself.
    fn ends_by_itself(&mut self) -> Option<i32> {
        let program = self.program.as_mut().unwrap();
        waits_until("its end", || program.try_wait().unwrap().is_some());
        program.wait().unwrap().code()
    }

    fn reads(&self, name: &str) -> String {
        fs::read_to_string(self.folder.join(name)).unwrap()
    }

    /// The program still runs, and its whole log is the line of the start and these lines.
    fn ends(mut self, lines: &[&str]) {
        let count = self.reads("things").matches("\"lamp\"").count();
        let start = format!("The reader has started. Its list has {count} things.");
        waits_until("the last line", || self.reads("log").lines().count() > lines.len());
        assert_eq!(self.reads("log").lines().collect::<Vec<_>>(), [&[&*start], lines].concat());
        self.asked();
        let program = self.program.as_mut().unwrap();
        assert!(program.try_wait().unwrap().is_none(), "it has ended by itself");
        // The time on the processor, in hundredths of a second: the 14th and 15th of 52 numbers.
        let about = fs::read_to_string(format!("/proc/{}/stat", program.id())).unwrap();
        let used: u32 = about.rsplit(' ').skip(37).take(2).flat_map(str::parse::<u32>).sum();
        assert!(used < 100, "it mostly has to wait, and this was {used}");
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.program.iter_mut().for_each(|it| drop((it.kill(), it.wait())));
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// A private address of this machine. Nobody outside of it is asked.
fn own_address() -> Ipv4Addr {
    let known = fs::read_to_string("/proc/net/fib_trie").unwrap();
    let own = known.split("|-- ").filter(|part| part.contains("/32 host LOCAL"));
    let mut own = own.filter_map(|part| part.split_whitespace().next()?.parse::<Ipv4Addr>().ok());
    own.find(Ipv4Addr::is_private).expect("one, as after: ip address add 10.99.0.1/32 dev lo")
}

/// What the house hears about these things when nobody knows anything about their lamps.
fn silent(things: &[&str]) -> String {
    let line = |thing| format!(r#"{{"word":"doubt","thing":"{thing}","at":AT,"why":"silent"}}"#);
    things.iter().map(|thing| line(thing) + "\n").collect()
}

/// A pipe that is full, and stays full as long as its reader lives.
fn full_pipe() -> (io::PipeReader, io::PipeWriter) {
    let (reader, writer) = io::pipe().unwrap();
    // The same pipe once more, but whoever writes here does not wait.
    let end = format!("/proc/self/fd/{}", writer.as_raw_fd());
    let mut fills = File::options().write(true).custom_flags(libc::O_NONBLOCK).open(end).unwrap();
    while fills.write(&[b'.'; 4096]).is_ok() {}
    (reader, writer)
}

/// Makes a new key, and a certificate for it like the one of a real bridge or of its maker.
fn sign(name: &str, maker: Option<&CertifiedIssuer<KeyPair>>) -> CertifiedIssuer<'static, KeyPair> {
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
    let mut paper = CertificateParams::default();
    paper.distinguished_name.push(DnType::CommonName, name);
    paper.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    if let Some(maker) = maker {
        return CertifiedIssuer::signed_by(paper, key, maker).unwrap();
    }
    paper.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    CertifiedIssuer::self_signed(paper, key).unwrap()
}

fn config(bridge: &CertifiedIssuer<KeyPair>) -> Arc<ServerConfig> {
    let config = ServerConfig::builder_with_provider(Arc::new(default_provider()));
    let config = config.with_safe_default_protocol_versions().unwrap().with_no_client_auth();
    let key = bridge.key().serialize_der().try_into().unwrap();
    Arc::new(config.with_single_cert(vec![bridge.der().clone()], key).unwrap())
}

/// Takes one connection after the other, for as long as the tests run.
fn plays_the_bridge(at: &TcpListener, shows: &[Arc<ServerConfig>], script: &Script, asked: &Asked) {
    for socket in at.incoming() {
        let mut script = script.lock().unwrap();
        let does = if script.len() > 1 { script.remove(0) } else { script[0] };
        drop(script);
        let config = shows[usize::from(does == "NoProof")].clone();
        let mut talk = StreamOwned::new(ServerConnection::new(config).unwrap(), socket.unwrap());
        let mut question = vec![0; 2_000];
        let count = talk.read(&mut question).unwrap_or(0);
        let question = String::from_utf8_lossy(&question[..count]).into_owned();
        asked.lock().unwrap().push((uptime(), question.clone()));
        let answer = instead_of(good_answer(&question), does);
        thread::sleep(Duration::from_millis(200)); // So it shows what was before the answer.
        if !answer.is_empty() {
            let _ = talk.write_all(answer.as_bytes());
            talk.conn.send_close_notify();
            let _ = talk.flush();
            let _ = talk.sock.shutdown(Shutdown::Write);
        }
        // Whatever else comes over this connection belongs to the question and makes it a wrong one.
        let mut more = String::new();
        let _ = talk.read_to_string(&mut more);
        asked.lock().unwrap().last_mut().unwrap().1 += &more;
    }
}

fn good_answer(question: &str) -> String {
    whole(match name_of(question) {
        "light" => include_str!("../../examples/hue-answers/light.json"),
        "device" => include_str!("../../examples/hue-answers/device.json"),
        "room" => include_str!("../../examples/hue-answers/room.json"),
        _ => include_str!("../../examples/hue-answers/zigbee_connectivity.json"),
    })
}

fn whole(body: &str) -> String {
    let (kind, length) = ("Content-Type: application/json", body.len());
    format!("HTTP/1.1 200 OK\r\n{kind}\r\nContent-Length: {length}\r\n\r\n{body}")
}

/// Which of the four questions this is, letter by letter and with exactly one key. A connection
/// over which nothing came has an empty name.
fn name_of(question: &str) -> &'static str {
    for name in FOUR {
        let first = format!("GET /clip/v2/resource/{name} HTTP/1.1\r\nHost: {}\r\n", own_address());
        let last = "Accept: application/json\r\nConnection: close\r\n\r\n";
        if question == format!("{first}hue-application-key: {KEY}\r\n{last}") {
            return name;
        }
    }
    assert_eq!(question, "", "nothing else may ever come to the bridge");
    ""
}

/// The line in the log for each word of a refusal.
fn no_answer(refusal: &str) -> String {
    let other = "The other side could not show that it is our bridge";
    let bad = "The bridge has given no good answer";
    format!("{}: {refusal}.", if refusal == "NoProof" { other } else { bad })
}

/// Milliseconds since the machine has started, from the kernel, in whole hundredths of a second.
fn uptime() -> u64 {
    let text = fs::read_to_string("/proc/uptime").unwrap();
    text.split(' ').next().unwrap().replace('.', "").parse::<u64>().unwrap() * 10
}

/// The same clock in whole milliseconds: the stopwatch that the program reads for the `at` in
/// its words, so that a moment here can be compared with an `at` to the millisecond. The
/// hundredths of a second in `/proc/uptime` are too coarse for that.
#[allow(unsafe_code)]
fn stopwatch() -> u64 {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut time) }, 0);
    time.tv_sec as u64 * 1_000 + time.tv_nsec as u64 / 1_000_000
}

/// For 45 seconds at most.
fn waits_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < Duration::from_secs(45), "after 45 seconds still not: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn is_in_time(what: &str, start: Instant, when: &Range<u64>) {
    let after = start.elapsed().as_millis() as u64;
    assert!(when.contains(&after), "{what} after {after} ms, and not in {when:?}");
}

/// The next connection of the program. It has to come in this time, in milliseconds from now.
fn comes(house: &UnixListener, when: Range<u64>) -> UnixStream {
    let (start, mut found) = (Instant::now(), None);
    waits_until("the program comes", || house.accept().map(|it| found = Some(it.0)).is_ok());
    is_in_time("the program came", start, &when);
    found.unwrap()
}

/// The next words of the program, and the moment that stands in them. They have to come in this
/// time and in one piece. They are empty when the program has hung up.
fn hears(talk: &mut UnixStream, when: Range<u64>) -> (u64, String) {
    let (start, mut bytes) = (Instant::now(), vec![0; 65_536]);
    talk.set_read_timeout(Some(Duration::from_millis(when.end))).unwrap();
    let count = talk.read(&mut bytes).unwrap_or_else(|_| panic!("no words in {when:?}"));
    is_in_time("words", start, &when);
    let words = String::from_utf8(bytes[..count].to_vec()).unwrap();
    let at = words.split("\"at\":").nth(1).map_or("0", |it| it.split(',').next().unwrap());
    (at.parse().unwrap(), words.replace(&format!("\"at\":{at},"), "\"at\":AT,"))
}

/// The next words of the program, when they came in milliseconds since the machine has started,
/// and the moment that stands in them. They have to come within this many milliseconds; when
/// exactly is for the caller to check against an `at`, because the clock is read after they came.
fn hears_came(talk: &mut UnixStream, within: u64) -> (u64, u64, String) {
    let (at, words) = hears(talk, 0..within);
    (stopwatch(), at, words)
}

/// Most of the time in these stories goes by with waiting, so all of them run at the same time.
#[test]
fn stories() {
    type Story = fn(Stage);
    let stories: [(&str, Story); 12] = [
        ("whole-way", the_whole_way),
        ("comes-and-goes", a_house_that_comes_and_goes),
        ("busy", |it| the_bridge_turns_bad(it, "OtherStatus")),
        ("half", |it| the_bridge_turns_bad(it, "CutOff")),
        ("other", |it| the_bridge_turns_bad(it, "NoProof")),
        ("mute", |it| the_bridge_turns_bad(it, "TooLate")),
        ("broken", a_broken_answer_takes_the_place_of_no_good_one),
        ("only-here", a_bridge_that_was_never_good),
        ("takes-nothing", a_house_that_takes_nothing),
        ("other-user", |it| somebody_else(it, 1, None)),
        ("other-owner", |it| somebody_else(it, 0, Some(1))),
        ("everything", everything_goes_wrong_and_nobody_takes_the_log),
    ];
    thread::scope(|scope| {
        for (name, story) in stories {
            let thread = thread::Builder::new().name(name.to_owned());
            thread.spawn_scoped(scope, move || story(Stage::new(name))).unwrap();
        }
    });
}

fn the_whole_way(mut stage: Stage) {
    stage.writes("things", &format!("{THINGS}{}", " ".repeat(65_536 - THINGS.len())));
    stage.bridge_does(&["good", "good", "good", "good", "changed"]);
    let (house, mut talk) = stage.begins(&[]);
    let (at, words) = hears(&mut talk, 0..6_000);
    assert_eq!(words, KNOWN);
    let (moments, names) = stage.asked();
    assert_eq!(names, FOUR);
    assert!((moments[2]..moments[3] + 10).contains(&at), "{at}, and the lights: {moments:?}");
    // In the meantime somebody has switched the stove on, and has taken the lamp at the sofa away.
    let (later, words) = hears(&mut talk, 4_000..7_000);
    let sofa = KNOWN.split_inclusive('\n').nth(2).unwrap();
    let changed = KNOWN.replace("false", "true").replace(sofa, &silent(&["sofa"]));
    assert_eq!(words, changed);
    assert!((5_000..6_000).contains(&(later - at)), "{at} and {later}");
    // Between two questions it has one connection, the one to the house, and no port.
    let files = format!("/proc/{}/fd", stage.program.as_ref().unwrap().id());
    let files = fs::read_dir(files).unwrap().flatten().flat_map(|it| fs::read_link(it.path()));
    assert_eq!(files.filter(|it| it.to_string_lossy().starts_with("socket:")).count(), 1);
    // A byte from the house ends the connection at once: the house hears nothing more, and the
    // connection is over within a second. The log has the sentence about it, and nothing of
    // what the house has said.
    talk.write_all(b"Good evening.\n").unwrap();
    assert_eq!(hears(&mut talk, 0..1_000).1, "");
    drop(talk);
    // The program comes back by itself and says everything anew, after the one second of pause
    // that a connection shorter than thirty seconds earns. The lower bound is 500 because the end
    // of the connection is seen before that pause begins.
    let mut talk = comes(&house, 500..4_000);
    let (again, words) = hears(&mut talk, 0..6_000);
    assert_eq!(words, changed);
    assert!(again > later, "{later} and {again}");
    stage.ends(&[NOT_THERE, HOUSE_SPOKE]); // Now it is two, but that is no other kind of trouble.
}

fn a_house_that_comes_and_goes(mut stage: Stage) {
    stage.starts(&[]);
    // It has looked at once and after one second. It looks again after two more.
    thread::sleep(Duration::from_millis(1_500));
    let house = stage.house();
    let talk = comes(&house, 1_000..2_500);
    waits_until("a first question", || stage.asked().1.len() == 1);
    drop(talk);
    // In the third pause the bridge gets nothing more than the question that was on its way.
    thread::sleep(Duration::from_millis(3_500));
    assert_eq!(stage.asked().1, FOUR[..1]);
    let mut talk = comes(&house, 500..2_000);
    assert_eq!(hears(&mut talk, 0..3_000).1, KNOWN);
    // After more than 30 seconds the house goes away, and comes back with a new socket.
    thread::sleep(Duration::from_secs(32));
    let count = stage.asked().1.len();
    drop((talk, house));
    let house = stage.house();
    thread::sleep(Duration::from_millis(800));
    assert_eq!(stage.asked().1.len(), count, "nobody asks the bridge when nobody listens");
    let mut talk = comes(&house, 100..1_100);
    assert_eq!(hears(&mut talk, 0..3_000).1, KNOWN);
    assert_eq!(stage.asked().1[count..], FOUR, "it has forgotten what it has heard");
    stage.ends(&["The house does not listen: entity not found.", CLOSED, NOT_THERE]);
}

/// First the bridge is good. Then the house hears what it knows for 15 seconds, and then doubts.
fn the_bridge_turns_bad(mut stage: Stage, refusal: &'static str) {
    let (_house, mut talk) = stage.begins(&[]);
    let (at, words) = hears(&mut talk, 0..4_000);
    assert_eq!(words, KNOWN);
    stage.bridge_does(&[refusal]);
    let silent = silent(&ALL);
    if refusal == "NoProof" {
        // Right after the question that had no proof, every thing of the list is silent at once,
        // with the moment of the last question about the lights.
        assert_eq!(hears(&mut talk, 4_500..6_500), (at, silent.clone()));
        // After that only the word `here` comes, about every ten seconds, and the bridge is not
        // asked again.
        for when in [9_500..11_500, 9_500..11_500] {
            assert_eq!(hears(&mut talk, when).1, HERE);
        }
    } else {
        // The next questions come when they came before: after 5 seconds, and the others after
        // 2, 4 and 8 more. What the house hears after them is what the program still knows.
        // The first of them takes ten seconds when the bridge says nothing, and then the doubt is
        // the next word that the house hears.
        if refusal != "TooLate" {
            for (from, words) in [(4_500, KNOWN), (1_500, KNOWN), (3_500, KNOWN)] {
                assert_eq!(hears(&mut talk, from..from + 2_000), (at, words.to_owned()));
            }
        }
        // The doubt comes in the moment in which the 15 seconds since the last good question about
        // the lights are over: not earlier than 15 seconds after `at`, and not more than one second
        // later. A question that takes ten seconds can be on its way at that moment, and then the
        // doubt comes when this question has ended: never later than 26 seconds after `at`.
        let until = if refusal == "TooLate" { 26_000 } else { 16_000 };
        let (came, doubt_at, words) =
            hears_came(&mut talk, (at + until).saturating_sub(stopwatch()) + 4_000);
        assert!((at + 15_000..at + until).contains(&came), "{at}, and it came at {came}");
        assert_eq!((doubt_at, words), (at, silent.clone()));
        if refusal != "TooLate" {
            // The next question comes when it came before, and the house hears the doubt after it.
            assert_eq!(hears(&mut talk, 3_500..5_500), (at, silent.clone()));
        }
    }
    let lights = &["light"; 4][..if refusal == "TooLate" { 2 } else { 4 }];
    let asked = if refusal == "NoProof" { &[""][..] } else { lights };
    waits_until("the last question", || stage.asked().1.len() >= 4 + asked.len());
    assert_eq!(stage.asked().1[4..], *asked);
    stage.ends(&[NOT_THERE, &no_answer(refusal)]);
}

fn a_broken_answer_takes_the_place_of_no_good_one(mut stage: Stage) {
    stage.bridge_does(&["an error", "good"]);
    let (_house, mut talk) = stage.begins(&[]);
    // The devices are asked for again after two seconds, and not after ten minutes.
    waits_until("the devices again", || stage.asked().1.len() == 5);
    assert_eq!(stage.asked().1, ["device", "zigbee_connectivity", "room", "light", "device"]);
    thread::sleep(Duration::from_millis(500));
    // Until then nobody knows which of them is a plug.
    let (at, words) = hears(&mut talk, 0..500);
    assert_eq!(words, silent(&ALL) + KNOWN);

    stage.bridge_does(&["BadAnswer", "an error", "empty", "good"]);
    for when in [3_500..6_000, 1_500..3_500, 3_500..5_500] {
        assert_eq!(hears(&mut talk, when), (at, KNOWN.to_owned()));
    }
    // The doubt comes in the moment in which the 15 seconds since the last good question about
    // the lights are over: not earlier than 15 seconds after `at`, and not more than one second
    // later. No question is on its way at that moment.
    let (came, doubt_at, words) =
        hears_came(&mut talk, (at + 16_000).saturating_sub(stopwatch()) + 4_000);
    assert!((at + 15_000..at + 16_000).contains(&came), "{at}, and it came at {came}");
    assert_eq!((doubt_at, words), (at, silent(&ALL)));
    // The last question comes when it came before, and the house hears what it knows again.
    let (later, words) = hears(&mut talk, 3_500..5_500);
    assert!(later > at && words == KNOWN, "{at} and {later}: {words}");
    assert_eq!(stage.asked().1[5..], ["light"; 4]);
    stage.ends(&[&no_answer("BadAnswer"), NOT_THERE]);
}

/// The house hears a word every ten seconds: between two questions that take as long, and later.
fn a_bridge_that_was_never_good(mut stage: Stage) {
    stage.bridge_does(&["TooLate", "TooLate", "NoProof"]);
    let (_house, mut talk) = stage.begins(&[]);
    for _ in 0..3 {
        assert_eq!(hears(&mut talk, 9_500..11_500).1, HERE);
    }
    assert_eq!(stage.asked().1, ["device", "zigbee_connectivity", ""]);
    stage.ends(&[&no_answer("TooLate"), &no_answer("NoProof")]);
}

fn a_house_that_takes_nothing(mut stage: Stage) {
    let entry = |n| format!(r#"{{"thing":"{n:a<64}","lamp":"a0000000-0000-4000-8000-{n:012}"}}"#);
    let entries: Vec<String> = (0..256).map(entry).collect();
    stage.writes("things", &format!(r#"{{"things":[{}]}}"#, entries.join(",")));
    let (house, _takes_nothing) = stage.begins(&[]);
    // After half a minute the socket is full. The next words have ten seconds to get through, and
    // then the program comes back after one more. In the meantime it does not ask the bridge.
    let mut talk = comes(&house, 30_000..45_000);
    let came = uptime();
    let last = stage.asked().0.into_iter().rfind(|moment| moment + 500 < came).unwrap();
    assert!((10_900..12_900).contains(&(came - last)), "it came after {} ms", came - last);
    assert_eq!(hears(&mut talk, 0..4_000).1.lines().count(), 256, "all of them in one piece");
    stage.ends(&[&NOT_THERE.replace("1.", "242."), "The house does not take what it is told."]);
}

/// Whoever is not the owner of the socket or not the one that was named hears nothing at all.
fn somebody_else(mut stage: Stage, more: u32, owner: Option<u32>) {
    stage.house_user += more;
    let house = stage.house();
    // Only root can give a file away. If somebody else runs this test, that story says nothing.
    if chown(stage.folder.join("house"), owner, None).is_err() {
        return;
    }
    stage.starts(&[]);
    for when in [0..4_000, 900..1_900, 1_900..3_500] {
        assert_eq!(hears(&mut comes(&house, when), 0..1_000).1, "");
    }
    assert_eq!(stage.asked().1, [""; 0]);
    stage.ends(&["Somebody else listens in the place of the house."]);
}

fn everything_goes_wrong_and_nobody_takes_the_log(mut stage: Stage) {
    let bad = "OtherStatus Redirect HeaderTwice OtherContent TooLong CutOff BadAnswer";
    let mut script: Vec<_> = bad.split(' ').flat_map(|does| [does, "good"]).collect();
    script.extend(["TooLate", "NoProof"]);
    stage.bridge_does(&script);
    let (_reader, log) = full_pipe();
    let house = stage.house();
    stage.starts_with_log(&[], log.into());
    let mut talk = comes(&house, 0..4_000);
    let first = hears(&mut talk, 0..8_000).0;
    // Six lines are more than the log has room for. New words about the lamps come all the same.
    waits_until("new words", || hears(&mut talk, 0..8_000).0 >= first + 5_000);
    drop(talk);
    let _talk = comes(&house, 500..1_900);
    waits_until("the last question", || stage.asked().1.len() == script.len());
}

#[test]
fn a_wrong_start_is_one_sentence_and_a_1_and_has_no_word_of_the_owner_in_it() {
    let stage = Stage::new("start");
    let sentence = |words: &str| {
        // One that hangs is stopped after ten seconds, and that is another number than 1.
        let mut program = Command::new("timeout");
        program.current_dir(&stage.folder).args(["10", env!("CARGO_BIN_EXE_hue-reader")]);
        let ended = program.args(words.split_whitespace()).output().unwrap();
        let said = String::from_utf8(ended.stderr).unwrap();
        assert_eq!((ended.status.code(), ended.stdout.len()), (Some(1), 0), "{words}: {said}");
        said
    };
    let usage = "Say: hue-reader run BRIDGE THINGS SOCKET --house-user NUMBER.\n";
    for user in ["", "0", "--house-user", "--house-user ada", "--house-user 0 0", "--user 0"] {
        assert_eq!(sentence(&format!("run . things house {user}")), usage, "{user}");
    }
    for words in ["", "run", "walk . things house --house-user 0"] {
        assert_eq!(sentence(words), usage, "{words}");
    }
    // Only a program that was built for its tests knows this word.
    let said = sentence("run . no-list house --house-user 0 ten-minutes-are-four-seconds");
    assert_eq!(said == usage, !cfg!(debug_assertions), "{said}");
    // From here on it is about the files.
    let sentence = |words: &str| sentence(&format!("run {words} house --house-user 0"));

    let safe =
        "things: it has to be an ordinary file of ours or root's that nobody else can write.\n";
    assert!(Command::new("mkfifo").arg(stage.folder.join("pipe")).status().unwrap().success());
    for file in ["pipe", "/dev/zero", "."] {
        assert_eq!(sentence(&format!(". {file}")), safe);
    }
    assert_eq!(sentence(". no-list"), "things: entity not found.\n");
    stage.writes("things", &format!("{THINGS}{}", " ".repeat(65_537 - THINGS.len())));
    assert_eq!(sentence(". things"), "things: it is more than this reader takes.\n");
    stage.writes("things", &THINGS.replace("attic", "Attic of Ada"));
    assert_eq!(sentence(". things"), "things[4]: thing is no id of the contract.\n");
    // A list that is good but not safe gets the same sentence: a link to it, a second name for
    // it, or a right that lets somebody else write it.
    stage.writes("things", THINGS);
    symlink("things", stage.folder.join("link")).unwrap();
    assert_eq!(sentence(". link"), safe);
    fs::hard_link(stage.folder.join("things"), stage.folder.join("second")).unwrap();
    assert_eq!(sentence(". second"), safe);
    for mode in [0o620, 0o602] {
        fs::set_permissions(stage.folder.join("things"), Permissions::from_mode(mode)).unwrap();
        assert_eq!(sentence(". things"), safe);
    }
    fs::remove_file(stage.folder.join("link")).unwrap();
    fs::remove_file(stage.folder.join("second")).unwrap();
    fs::set_permissions(stage.folder.join("things"), Permissions::from_mode(0o600)).unwrap();
    // With the rights 600 a good list gets as far as the bridge again.
    assert_eq!(sentence("pipe things"), "bridge: BadFolder.\n");
    stage.writes("binding.json", r#"{"ip":"192.0.2.7","port":1,"bridge_id":"ecb5fafffe000001"}"#);
    assert_eq!(sentence(". things"), "bridge: AddressNotPrivate.\n");
    assert_eq!(stage.asked().1, [""; 0]);
}

#[test]
fn without_a_stopwatch_or_a_thread_it_ends_within_a_second_also_when_nobody_takes_its_log() {
    let mut stage = Stage::new("end");
    stage.asks_no_kernel(CLOCK);
    let (_house, mut talk) = stage.begins(&[]);
    assert_eq!(hears(&mut talk, 0..4_000).1, KNOWN);
    stage.writes("no-stopwatch", "");
    assert_eq!(stage.ends_by_itself(), Some(1), "in the middle");
    let no_stopwatch = "clock: the kernel gives no stopwatch.\n";
    assert!(stage.reads("log").ends_with(no_stopwatch));
    stage.starts(&[]);
    assert_eq!((stage.ends_by_itself(), &*stage.reads("log")), (Some(1), no_stopwatch));
    // Without a list it does not start either. Now nobody takes the sentence about it.
    fs::remove_file(stage.folder.join("things")).unwrap();
    let (_reader, log) = full_pipe();
    for functions in ["", "int pthread_create() { return 11; }"] {
        stage.asks_no_kernel(functions);
        stage.starts_with_log(&[], log.try_clone().unwrap().into());
        let start = Instant::now();
        assert_eq!(stage.ends_by_itself(), Some(1), "{functions}");
        is_in_time("its end came", start, &(0..1_500));
    }
}

#[cfg(debug_assertions)] // Only a program that was built for its tests has such short ten minutes.
#[test]
fn after_no_proof_the_bridge_has_ten_minutes_of_peace_also_when_the_house_comes_anew() {
    let mut stage = Stage::new("no-proof");
    stage.bridge_does(&["NoProof"]);
    let (house, talk) = stage.begins(&["ten-minutes-are-four-seconds"]);
    waits_until("a first question", || stage.asked().1.len() == 1);
    drop(talk);
    let _talk = comes(&house, 500..1_900);
    waits_until("a second question", || stage.asked().1.len() == 2);
    let moments = stage.asked().0;
    assert!((4_000..9_000).contains(&(moments[1] - moments[0])), "{moments:?}");
    let no_proof = no_answer("NoProof");
    stage.ends(&[&no_proof, CLOSED, &no_proof]);
}
