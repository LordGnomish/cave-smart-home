//! Readers that say over the socket what they have heard. The test plays them.

use crate::*;
use house::invented::HOME;
use serde_json::Value;
use std::io::ErrorKind;
use std::net::Shutdown;
use std::os::unix::fs::{MetadataExt, PermissionsExt, chown, symlink};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;

/// The clock was set. And the user behind a socket is the number in the file `who`, which goes away when the house has
/// asked. So one test can play two readers, whoever runs it. Twelve bytes are a whole `ucred`: pid, uid and gid.
pub(crate) const KERNEL: &str = r#"
    #include <stdio.h>
    int adjtimex() { return 0; }
    int getsockopt(int socket, int level, int name, unsigned *pid_uid_gid, unsigned *size) {
        FILE *who = fopen("who", "r");
        int is_right = who && fscanf(who, "%u", pid_uid_gid + 1) == 1 && !fclose(who) && !remove("who");
        if (is_right) *size = 12;
        return is_right ? 0 : -1;
    }"#;
/// Two readers, and what the log says about the other 12 things of the home.
pub(crate) const LAMPS: u32 = 1_001;
pub(crate) const AIR: u32 = 1_002;
pub(crate) const READERS: &str = r#"[{"user":1001,"things":["lamp-1","lamp-2"]},{"user":1002,"things":["air-1"]}]"#;
pub(crate) const WITHOUT: &str = "Things of the home without a reader: 12.";

pub(crate) const CLOSED: &str = "A reader has closed its connection.";
pub(crate) const BROKEN: &str = "A reader has said something wrong, and its connection was closed.";
const QUIET: &str = "A reader has said no whole word for 30 seconds, and its connection was closed.";
const NEWER: &str = "A reader has opened a newer connection, and its older one was closed.";
const NO_READER: &str = "Somebody who is no reader has opened the socket, and his connection was closed.";

/// What the house says about a thing: the values, and why they do not count.
const UNSEEN: &str = r#"null "unseen""#;
const FRESH_AIR: &str = r#"{"co2":600,"humidity":null,"temperature":21.5} null"#;
pub(crate) fn shines(percent: u32, why: &str) -> String {
    format!(r#"{{"brightness":{percent},"on":true}} {why}"#)
}

pub(crate) fn lamp(thing: &str, at: u64, percent: u32) -> String {
    let values = format!(r#""on":true,"brightness":{percent}00"#);
    format!(r#"{{"word":"report","thing":"{thing}","at":{at},"holds":60,{values}}}"#) + "\n"
}

fn air(at: u64) -> String {
    let values = r#""temperature":2150,"humidity":null,"co2":600"#;
    format!(r#"{{"word":"report","thing":"air-1","at":{at},"holds":60,{values}}}"#) + "\n"
}

pub(crate) fn doubt(thing: &str, at: u64) -> String {
    format!(r#"{{"word":"doubt","thing":"{thing}","at":{at},"why":"silent"}}"#) + "\n"
}

/// The stopwatch of this machine. The file has steps of ten milliseconds, so this waits for longer than one of them.
pub(crate) fn stopwatch() -> u64 {
    thread::sleep(Duration::from_millis(20));
    let uptime = fs::read_to_string("/proc/uptime").unwrap();
    (uptime.split(' ').next().unwrap().parse::<f64>().unwrap() * 1_000.0) as u64
}

/// A house with its home in a file and with these readers. It does not run yet.
pub(crate) fn with_readers(name: &str, readers: &str) -> House {
    let mut house = House::new(name, now(), &[]);
    house.asks_no_kernel(KERNEL);
    let [file, socket] = ["home.json", "socket"].map(|name| house.folder.join(name));
    fs::write(&file, HOME).unwrap();
    house.home = format!(r#""home":{file:?},"socket":{socket:?},"readers":{readers}"#);
    house
}

impl House {
    /// This user opens the socket. After this the house knows who it is.
    pub(crate) fn hears_from(&self, user: u32) -> UnixStream {
        let who = self.folder.join("who");
        fs::write(&who, user.to_string()).unwrap();
        let stream = UnixStream::connect(self.folder.join("socket")).unwrap();
        waits_until("a look at the user", || !who.exists());
        stream
    }

    pub(crate) fn says_about(&self, thing: &str) -> String {
        let text = self.asks(&head(APP, VALUES, "owner"));
        let answer: Value = serde_json::from_str(text.split_once("\r\n\r\n").unwrap().1).unwrap();
        let one = answer["things"].as_array().unwrap().iter().find(|one| one["id"] == thing).unwrap();
        format!("{} {}", one["values"], one["why"])
    }

    pub(crate) fn will_say_about(&self, thing: &str, wanted: &str) {
        waits_until(wanted, || self.says_about(thing) == wanted);
    }
}

pub(crate) fn says(reader: &mut UnixStream, words: &str) {
    reader.write_all(words.as_bytes()).unwrap();
}

/// Whether the house has closed this connection. Words that it has not taken any more make a reset out of the end.
pub(crate) fn has_ended(mut reader: &UnixStream) -> bool {
    reader.set_nonblocking(true).unwrap();
    let end = reader.read(&mut [0]);
    reader.set_nonblocking(false).unwrap();
    end.map_or_else(|error| error.kind() != ErrorKind::WouldBlock, |count| count == 0)
}

#[test]
fn a_report_and_a_doubt_come_out_at_the_values_and_wake_the_open_line() {
    let mut house = with_readers("report", READERS);
    house.starts(&RUN);
    let mut line = BufReader::new(house.sends(&head(BROWSER, LINE, "guest")));
    assert!(next_word(&mut line, 1_000).ends_with(HERE));
    assert_eq!(house.says_about("lamp-1"), UNSEEN);
    let mut tells = |wanted: String| {
        let changed = "event: changed\ndata: {\"rooms\":[\"room-1\"]}\n\n";
        assert_eq!(next_word(&mut line, 2_000), changed, "{wanted}");
        assert_eq!(house.says_about("lamp-1"), wanted);
    };

    let mut reader = house.hears_from(LAMPS);
    says(&mut reader, &lamp("lamp-1", stopwatch(), 42));
    tells(shines(42, "null"));
    says(&mut reader, &doubt("lamp-1", stopwatch()));
    tells(shines(42, r#""silent""#));
    // Tomorrow has not come, so this cannot be true. It is over with the next word, and not only tomorrow.
    says(&mut reader, &lamp("lamp-1", stopwatch() + DAY, 43));
    tells(shines(42, r#""unfit""#));
    says(&mut reader, &lamp("lamp-1", stopwatch(), 44));
    tells(shines(44, "null"));
    reader.shutdown(Shutdown::Both).unwrap();
    tells(shines(44, r#""apart""#));
    assert_eq!(house.says_about("lamp-2"), UNSEEN, "nobody has said anything about it");
    house.is_killed_after(&[WITHOUT, CLOSED]);
}

#[test]
fn when_one_of_two_readers_ends_only_its_things_are_apart_until_a_new_report() {
    let mut house = with_readers("two-readers", READERS);
    house.starts(&RUN);
    let (mut lamps, mut other) = (house.hears_from(LAMPS), house.hears_from(AIR));
    says(&mut lamps, &lamp("lamp-1", stopwatch(), 10));
    says(&mut other, &air(stopwatch()));
    house.will_say_about("lamp-1", &shines(10, "null"));
    house.will_say_about("air-1", FRESH_AIR);
    drop(lamps);
    house.will_say_about("lamp-1", &shines(10, r#""apart""#));
    assert_eq!(["lamp-2", "air-1"].map(|thing| house.says_about(thing)), [UNSEEN, FRESH_AIR]);
    assert!(!has_ended(&other));

    // What was heard before the end does not take the doubt away. The word about lamp-2 shows that it was taken.
    let (long_ago, mut lamps) = (stopwatch() - 5_000, house.hears_from(LAMPS));
    says(&mut lamps, &(lamp("lamp-1", long_ago, 20) + &lamp("lamp-2", long_ago, 20)));
    house.will_say_about("lamp-2", &shines(20, "null"));
    assert_eq!(house.says_about("lamp-1"), shines(10, r#""apart""#));
    says(&mut lamps, &lamp("lamp-1", stopwatch(), 30));
    house.will_say_about("lamp-1", &shines(30, "null"));
    house.is_killed_after(&[WITHOUT, CLOSED]);
}

#[test]
fn a_wrong_word_or_a_thing_of_somebody_else_ends_the_connection_and_nothing_beside_it_counts() {
    let mut house = with_readers("wrong-word", READERS);
    house.starts(&RUN);
    let mut other = house.hears_from(AIR);
    says(&mut other, &air(stopwatch()));
    house.will_say_about("air-1", FRESH_AIR);
    let cases = [
        ("no word", "lamp-2 is on\n".to_owned()),
        ("a line without an end", "a".repeat(1_025)),
        ("a report about a thing of the other reader", air(stopwatch())),
        ("a doubt about it", doubt("air-1", stopwatch())),
        ("a thing without a reader", lamp("lamp-3", stopwatch(), 50)),
        ("a thing that is not in the home", lamp("lamp-99", stopwatch(), 50)),
    ];
    for (percent, (case, wrong)) in (10..).zip(cases) {
        let mut lamps = house.hears_from(LAMPS);
        says(&mut lamps, &lamp("lamp-1", stopwatch(), percent));
        house.will_say_about("lamp-1", &shines(percent, "null"));
        // All of this comes in with one read. Lamp-2 is his, too, but he has not said anything about it before.
        says(&mut lamps, &(lamp("lamp-1", stopwatch(), 99) + &lamp("lamp-2", stopwatch(), 99) + &wrong));
        waits_until(case, || has_ended(&lamps));
        assert_eq!(house.says_about("lamp-1"), shines(percent, r#""apart""#), "{case}");
        let others = ["lamp-2", "lamp-3", "air-1"].map(|thing| house.says_about(thing));
        assert_eq!(others, [UNSEEN, UNSEEN, FRESH_AIR], "{case}");
    }
    assert!(!has_ended(&other));
    house.is_killed_after(&[WITHOUT, BROKEN]);
}

#[test]
fn a_reader_that_says_nothing_whole_for_30_seconds_is_closed() {
    // This house is asleep for all that time, and its readers are not.
    let mut asleep = with_readers("asleep", READERS);
    asleep.starts(&RUN);
    let mut awake = [LAMPS, AIR].map(|user| asleep.hears_from(user));
    says(&mut awake[0], &lamp("lamp-1", stopwatch(), 10));
    asleep.will_say_about("lamp-1", &shines(10, "null"));
    // Now it waits for the next word. When it is stopped in this moment, the kernel breaks off its read.
    thread::sleep(Duration::from_millis(150));
    let signal = |name: &str| {
        let house = asleep.child.as_ref().unwrap().id().to_string();
        assert!(Command::new("kill").args([name, &house]).status().unwrap().success());
    };
    signal("-STOP");

    let mut house = with_readers("quiet", READERS);
    house.starts(&RUN);
    let (mut lamps, mut other) = (house.hears_from(LAMPS), house.hears_from(AIR));
    says(&mut lamps, &lamp("lamp-1", stopwatch(), 10));
    let start = Instant::now();
    house.will_say_about("lamp-1", &shines(10, "null"));
    while !has_ended(&lamps) {
        assert!(start.elapsed() < Duration::from_secs(32), "it stays open");
        let _ = lamps.write_all(b" ");
        awake.iter_mut().chain([&mut other]).for_each(|reader| says(reader, "{\"word\":\"here\"}\n"));
        thread::sleep(Duration::from_millis(250));
    }
    assert!(start.elapsed() > Duration::from_secs(29), "{:?}", start.elapsed());
    assert_eq!(house.says_about("lamp-1"), shines(10, r#""apart""#));
    assert!(!has_ended(&other), "a word without a thing is a word, too");
    house.is_killed_after(&[WITHOUT, QUIET]);

    signal("-CONT");
    thread::sleep(Duration::from_secs(1));
    assert!(!awake.iter().any(has_ended), "the house was asleep and not they");
    assert_eq!(asleep.says_about("lamp-1"), shines(10, "null"));
    asleep.is_killed_after(&[WITHOUT]);
}

#[test]
fn a_newer_connection_is_heard_only_after_the_end_of_the_older_one() {
    let mut house = with_readers("newer", READERS);
    house.starts(&RUN);
    let mut first = house.hears_from(LAMPS);
    says(&mut first, &lamp("lamp-1", stopwatch(), 10));
    house.will_say_about("lamp-1", &shines(10, "null"));
    // The first one is silent, and the house waits for its next word. The second one is overtaken before it is heard.
    thread::sleep(Duration::from_millis(200));
    let start = Instant::now();
    let [second, mut older] = [(); 2].map(|()| house.hears_from(LAMPS));
    waits_until("the end of two connections", || has_ended(&first) && has_ended(&second));
    assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
    assert_eq!(house.says_about("lamp-1"), shines(10, r#""apart""#));

    // Now the older one says something all the time, and the newer one as well.
    let mut newer = house.hears_from(LAMPS);
    waits_until("a word of the newer one", || {
        let is_heard = house.says_about("lamp-1").starts_with(&shines(20, ""));
        assert!(!is_heard || has_ended(&older), "both of them are open and heard");
        let _ = (&older).write_all(lamp("lamp-1", stopwatch(), 10).as_bytes());
        (&newer).write_all(lamp("lamp-1", stopwatch(), 20).as_bytes()).unwrap();
        is_heard
    });
    says(&mut newer, &lamp("lamp-1", stopwatch(), 21));
    house.will_say_about("lamp-1", &shines(21, "null"));
    assert!(older.write_all(b" ").is_err() && !has_ended(&newer));
    house.is_killed_after(&[WITHOUT, NEWER]);
}

#[test]
fn a_reader_that_says_as_much_as_it_can_holds_up_nobody_else() {
    let mut house = with_readers("flood", READERS);
    house.starts(&RUN);
    let (mut lamps, mut other) = (house.hears_from(LAMPS), house.hears_from(AIR));
    // Each word says something new, and none of them is older than the one before.
    let words = (lamp("lamp-1", 1, 10) + &lamp("lamp-1", 1, 20)).repeat(50);
    let start = Instant::now();
    let flood = thread::spawn(move || {
        let mut bytes = 0;
        while start.elapsed() < Duration::from_secs(5) {
            bytes += lamps.write(words.as_bytes()).unwrap();
        }
        bytes
    });
    waits_until("a word of the first one", || house.says_about("lamp-1") != UNSEEN);
    says(&mut other, &air(stopwatch()));
    house.will_say_about("air-1", FRESH_AIR);
    assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
    while start.elapsed() < Duration::from_secs(5) {
        let asked = Instant::now();
        assert_eq!(house.says_about("air-1"), FRESH_AIR);
        assert!(asked.elapsed() < Duration::from_millis(500), "{:?}", asked.elapsed());
    }
    // 4096 bytes and 20 times in a second make 409600, and the kernel holds some for the house.
    let bytes = flood.join().unwrap();
    assert!((300_000..1_000_000).contains(&bytes), "{bytes} bytes in five seconds");
    house.is_killed_after(&[WITHOUT, CLOSED]);
}

#[test]
fn when_the_stopwatch_fails_while_readers_speak_the_house_says_one_sentence_and_ends() {
    let mut house = with_readers("broken-clock", READERS);
    // 7 is the stopwatch. The end takes a little while here, so that whoever has noticed it has the time to speak.
    house.asks_no_kernel(&format!(
        "{KERNEL}\n#include <sys/syscall.h>\n#include <unistd.h>\nvoid exit(int code) {{ usleep(100000); _exit(code); }}
        int clock_gettime(int clock, void *time) {{
            return clock == 7 && !access(\"broken\", F_OK) ? -1 : syscall(SYS_clock_gettime, clock, time); }}"
    ));
    house.starts(&RUN);
    let mut readers = [LAMPS, AIR].map(|user| house.hears_from(user));
    says(&mut readers[0], &lamp("lamp-1", stopwatch(), 10));
    house.will_say_about("lamp-1", &shines(10, "null"));
    let start = Instant::now();
    fs::write(house.folder.join("broken"), "").unwrap();
    while house.child.as_mut().unwrap().try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(1), "it is still there");
        readers.iter_mut().for_each(|reader| drop(reader.write_all(b"{\"word\":\"here\"}\n")));
        thread::sleep(Duration::from_millis(2));
    }
    house.is_killed_after(&[WITHOUT, "clock: the kernel gives no stopwatch."]);
}

#[test]
fn the_kernel_says_who_a_reader_is_and_everybody_else_is_closed_at_once() {
    // Root is no reader, so it takes another user here. Whoever else runs this test is the reader himself.
    let us = fs::metadata("/proc/self").unwrap().uid();
    let user = if us == 0 { 4_321 } else { us };
    let readers = |user: u32| format!(r#"[{{"user":{user},"things":["lamp-1"]}}]"#);
    let mut house = with_readers("real-kernel", &readers(user + 1));
    house.asks_no_kernel("int adjtimex() { return 0; }");
    let group = if us == 0 { 5_321 } else { fs::metadata(&house.folder).unwrap().gid() };
    if us == 0 {
        chown(&house.folder, None, Some(group)).unwrap();
    }
    // With the 2 in front, the socket gets the group of its folder, as it does under systemd with `Group=`.
    fs::set_permissions(&house.folder, PermissionsExt::from_mode(if us == 0 { 0o2_750 } else { 0o700 })).unwrap();
    let reads = |house: &House| {
        let program = "import socket, sys; house = socket.socket(socket.AF_UNIX); house.settimeout(5); \
            house.connect('socket'); house.send(sys.argv[1].encode()); house.recv(1)";
        let word = lamp("lamp-1", stopwatch(), 10);
        let mut reader = Command::new("python3");
        reader.args(["-I", "-c", program, &word]).current_dir(&house.folder).uid(user).gid(group).stderr(Stdio::null());
        reader.spawn().unwrap()
    };
    house.starts(&RUN);
    let mode = fs::metadata(house.folder.join("socket")).unwrap().mode();
    assert_eq!(mode & 0o777, 0o660, "the owner and the group of the folder may open it");
    let start = Instant::now();
    reads(&house).wait().unwrap();
    assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
    assert_eq!(house.says_about("lamp-1"), UNSEEN);
    let without = "Things of the home without a reader: 14.";
    house.is_killed_after(&[without, NO_READER]);

    house.home = house.home.replace(&readers(user + 1), &readers(user));
    house.starts(&RUN);
    let mut reader = reads(&house);
    house.will_say_about("lamp-1", &shines(10, "null"));
    reader.kill().unwrap();
    reader.wait().unwrap();
    house.will_say_about("lamp-1", &shines(10, r#""apart""#));
    house.is_killed_after(&[without, CLOSED]);
}

#[test]
fn only_an_old_socket_is_taken_away_and_nothing_else_that_has_its_name() {
    let mut house = with_readers("socket", READERS);
    let [socket, elsewhere] = ["socket", "elsewhere"].map(|name| house.folder.join(name));
    // The second start finds the socket of the first one, which was killed.
    for _ in 0..2 {
        house.starts(&RUN);
        says(&mut house.hears_from(LAMPS), &lamp("lamp-1", stopwatch(), 10));
        house.will_say_about("lamp-1", &shines(10, r#""apart""#));
    }
    house.dies();
    let stays = |case: &str| {
        let before = fs::symlink_metadata(&socket).unwrap().ino();
        assert_eq!(sentence(&house, &RUN), "socket: address in use.", "{case}");
        assert_eq!(fs::symlink_metadata(&socket).unwrap().ino(), before, "{case}");
        fs::remove_file(&socket).unwrap();
    };
    fs::remove_file(&socket).unwrap();
    fs::write(&socket, "a letter").unwrap();
    stays("a file");
    drop(UnixListener::bind(&elsewhere).unwrap());
    symlink(&elsewhere, &socket).unwrap();
    stays("a link to an old socket");
    let _somebody = UnixListener::bind(&socket).unwrap();
    stays("a socket where somebody listens");
}

#[test]
fn a_wrong_file_of_the_home_gets_one_sentence_and_no_start() {
    let mut house = with_readers("wrong-home", READERS);
    house.starts(&RUN);
    house.dies();
    let file = house.folder.join("home.json");
    let refuses = |wanted: &str| assert_eq!(sentence(&house, &RUN), wanted);
    let taken = TcpListener::bind(("127.0.0.1", house.port)).unwrap();
    for (bytes, wanted) in [(262_145, "home: home is more than the house reads."), (262_144, "port: address in use.")] {
        fs::write(&file, HOME.to_owned() + &" ".repeat(bytes - HOME.len())).unwrap();
        refuses(wanted);
    }
    drop(taken);
    // A thousand gigabytes, and none of them needs a place on the disk.
    File::create(&file).unwrap().set_len(1 << 40).unwrap();
    refuses("home: home is more than the house reads.");
    fs::write(&file, HOME.replacen("lamp-2", "Lamp-2", 1)).unwrap();
    refuses("home: things[1].id is not an id of the contract.");
    fs::write(&file, HOME.replacen("air-1", "air-9", 1)).unwrap();
    refuses("readers[1]: one of its things is not in the home.");
    fs::remove_file(&file).unwrap();
    refuses("home: entity not found.");
    assert!(Command::new("mkfifo").arg(&file).status().unwrap().success());
    refuses("home: it is no ordinary file.");
}

#[test]
fn a_wrong_setting_about_the_home_gets_one_sentence_with_its_place() {
    let house = with_readers("settings", READERS);
    let (right, settings) = (house.settings().replace(":0,", ":8080,"), house.folder.join("settings"));
    let all = |count: usize| (0..count).map(|number| format!("\"t{number}\"")).collect::<Vec<_>>().join(",");
    let seventeen = (1..=17).map(|user| format!(r#"{{"user":{user},"things":["t{user}"]}}"#)).collect::<Vec<_>>();
    let (long, too_many) = ("a".repeat(108), format!("[{}]", all(257)));
    for (place, before, after) in [
        ("home", "\"home\":\"/", "\"home\":\""),
        ("home", "home.json", "home.new"),
        ("home", "\"home\":", "\"house\":"),
        ("socket", "\"socket\":", "\"sockets\":"),
        ("socket", "/socket\"", "/socket.lock\""),
        ("socket", "/socket\"", &format!("/{long}\"")),
        ("readers", "\"readers\":", "\"reader\":"),
        ("readers", READERS, "{}"),
        ("readers", READERS, "[]"),
        ("readers", READERS, &format!("[{}]", seventeen.join(","))),
        ("readers[1]", "\"user\":1002", "\"user\":-1"),
        ("readers[1]", "\"user\":1002", "\"user\":1002.0"),
        ("readers[1]", "\"user\":1002", "\"user\":\"1002\""),
        ("readers[1]", "\"user\":1002", "\"person\":1002"),
        ("readers[1]", "\"user\":1002", "\"user\":1002,\"name\":\"air\""),
        ("readers[1]", "\"user\":1002", "\"user\":1001"),
        ("readers[1]", "[\"air-1\"]", "[\"lamp-2\"]"),
        ("readers[1]", "[\"air-1\"]", "[\"Air-1\"]"),
        ("readers[1]", "[\"air-1\"]", "[1]"),
        ("readers[1]", "[\"air-1\"]", "[]"),
        ("readers[1]", "[\"air-1\"]", "\"air-1\""),
        ("readers[1]", "[\"air-1\"]", &too_many),
        ("readers[1]", ",{\"user\":1002,\"things\":[\"air-1\"]}", ",7"),
        ("readers[0]", "[\"lamp-1\",\"lamp-2\"]", "[\"lamp-1\",\"lamp-1\"]"),
        ("settings", "\"readers\":", "\"note\":1,\"readers\":"),
        ("settings", &format!("{:?}", house.folder.join("home.json")), "\"invented\""),
    ] {
        assert_eq!(right.matches(before).count(), 1, "{before}");
        fs::write(&settings, right.replace(before, after)).unwrap();
        let said = sentence(&house, &RUN);
        assert!(said.starts_with(&format!("{place}: ")) && said.ends_with('.'), "{after}: {said}");
        assert!(said.contains(" has to be ") || said.contains(" twice."), "too late, it was read already: {said}");
        for private in ["lamp-", "air", "100", "tmp", "json", "house-program"] {
            assert!(!said.contains(private), "{after}: {said}");
        }
    }
    // The most that is right: 16 readers, 256 things, and ids of 64 signs. Only the home does not know them.
    let id = |number: usize| format!("\"{number:a>64}\"");
    let things = |reader: usize| (0..16).map(|number| id(reader * 16 + number)).collect::<Vec<_>>().join(",");
    let user = |reader: usize| if reader == 0 { 1 } else { u32::MAX - reader as u32 };
    let most = (0..16).map(|reader| format!(r#"{{"user":{},"things":[{}]}}"#, user(reader), things(reader)));
    for readers in
        [format!("[{}]", most.collect::<Vec<_>>().join(",")), format!(r#"[{{"user":1,"things":[{}]}}]"#, all(256))]
    {
        fs::write(&settings, right.replace(READERS, &readers)).unwrap();
        assert_eq!(sentence(&house, &RUN), "readers[0]: one of its things is not in the home.");
    }
}
