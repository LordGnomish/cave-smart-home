//! The start, what the program holds open, and the word of the owner. No test here needs a clock that was set.

use crate::*;
use serde_json::Value;
use std::fs::Permissions;
use std::io::{PipeReader, PipeWriter};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt, chown, symlink};
use std::path::Path;

/// The clock is set between two looks, and after that the kernel takes its word back. 5 is TIME_ERROR.
const SET_ONCE: &str = "int adjtimex() { static int asked; return ++asked == 2 ? 0 : 5; }";
const NEVER_SET: &str = "int adjtimex() { return 5; }";
const NO_CLOCK_AT_ALL: &str = "int clock_gettime() { return -1; }";
/// Where the number of this start of the machine should stand, there is nothing. -100 is the folder where we are.
const NO_NUMBER: &str =
    "char *strstr(const char *, const char *); int openat64(int, const char *, int, ...); int adjtimex() { return 5; }
    int open64(const char *way, int flags, int mode) {
        return openat64(-100, strstr(way, \"boot_id\") ? \"/dev/null\" : way, flags, mode); }";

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

#[test]
fn a_wrong_book_wrong_settings_or_a_taken_port_get_one_sentence_and_no_start() {
    let mut house = House::new("wrong", now(), &[]);
    house.starts(&RUN);
    assert_eq!(sentence(&house, &RUN), "book: Another keeper holds the lock.", "a second program");
    house.is_killed_after(&[]);

    let taken = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    house.port = taken.local_addr().unwrap().port();
    let right = house.settings();
    let too_long = "settings: the text is more than the house reads.";
    for (bytes, wanted) in [(32_769, too_long), (32_768, "port: address in use.")] {
        fs::write(house.folder.join("settings"), format!("{right:bytes$}")).unwrap();
        assert_eq!(sentence(&house, &RUN), wanted, "settings with {bytes} bytes");
    }

    fs::set_permissions(house.book(), Permissions::from_mode(0o644)).unwrap();
    assert_eq!(sentence(&house, &RUN), "book: Others may read, write or start it.");
    fs::set_permissions(house.book(), Permissions::from_mode(0o600)).unwrap();
    let book = fs::read_to_string(house.book()).unwrap();
    fs::write(house.book(), book.replace(r#""rooms":["room-1"]"#, r#""rooms":["room-1","Attic"]"#)).unwrap();
    assert_eq!(sentence(&house, &RUN), "book: people[1] has another form.");

    fs::write(house.folder.join("settings"), house.settings().replace("invented", "castle")).unwrap();
    let wanted =
        "home: there has to be the word invented, or the whole way to a file that does not end with .lock or .new.";
    assert_eq!(sentence(&house, &RUN), wanted);
    assert_eq!(sentence(&house, &["run", "no-settings"]), "settings: entity not found.");
    assert!(Command::new("mkfifo").arg(house.folder.join("pipe")).status().unwrap().success());
    for file in ["pipe", "/dev/zero", "home"] {
        assert_eq!(sentence(&house, &["run", file]), "settings: it is no ordinary file.", "{file}");
    }
}

#[test]
fn only_a_program_that_was_built_for_its_tests_knows_the_word_for_the_clock() {
    let house = House::new("words", now(), &[]);
    let usage = "Say: house run SETTINGS, or house the-clock-is-right SETTINGS.";
    for words in [&[][..], &["run"], &["walk", "settings"], &["run", "settings", "clock-was-set"]] {
        assert_eq!(sentence(&house, words), usage, "{words:?}");
    }
    let said = sentence(&house, &["run", "settings", "clock-is-set"]);
    assert_eq!(said == usage, !cfg!(debug_assertions), "there are no settings yet, and it says: {said}");
}

/// What the kernel says, asked by somebody else than our own program.
fn kernel_says_the_clock_is_set() -> bool {
    let ask = "import ctypes; about = (ctypes.c_long * 64)(); state = ctypes.CDLL(None).adjtimex(about); \
        print(state in range(5) and not about[5] & 64)";
    Command::new("python3").args(["-I", "-c", ask]).output().unwrap().stdout == b"True\n"
}

#[test]
fn on_a_machine_whose_clock_was_not_set_every_question_gets_503_and_the_log_one_line() {
    asks_everything("kernel", &RUN, kernel_says_the_clock_is_set());
}

/// The number that the kernel gives to this start of the machine.
fn boot() -> String {
    fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap()
}

#[test]
fn a_clock_that_was_set_once_counts_until_the_machine_starts_anew() {
    let mut house = House::new("set-once", now(), &[]);
    let [note, elsewhere] = ["clock-was-set", "elsewhere"].map(|name| house.folder.join(name));
    fs::write(&elsewhere, "00000000-0000-4000-8000-000000000000\n").unwrap();
    symlink(&elsewhere, &note).unwrap();
    // Each time it starts anew. When systemd has named no folder, the variable is empty here.
    for (kernel, has_folder, wanted, case) in [
        (SET_ONCE, false, "200", "the program remembers it"),
        (NEVER_SET, true, "503", "but it has told nobody, and the note is from another start of the machine"),
        (NEVER_SET, true, "503", "and a clock that nobody has set leaves no note"),
        (SET_ONCE, true, "200", "it leaves a note in the place of the old one"),
        (NEVER_SET, true, "200", "and finds it"),
        (NEVER_SET, false, "503", "it looks nowhere else"),
    ] {
        house.asks_no_kernel(kernel);
        house.environment.push(("RUNTIME_DIRECTORY", if has_folder { house.folder.clone() } else { PathBuf::new() }));
        house.starts(&RUN);
        let gets = || house.asks(&head(APP, NAMES, "guest"))[9..12].to_owned();
        waits_until(case, || gets() == wanted);
        assert_eq!(gets(), wanted, "{case}");
        waits_until("a note", || !has_folder || wanted == "503" || fs::read_to_string(&note).ok() == Some(boot()));
    }
    assert_eq!(fs::symlink_metadata(note).unwrap().mode(), 0o100_600);
    assert!(fs::read_to_string(elsewhere).unwrap().starts_with("0000"), "nothing is written through a link");
}

#[test]
fn a_note_counts_only_when_nobody_else_can_have_written_it_and_not_before_this_start_of_the_machine() {
    let mut house = House::new("notes", now(), &[]);
    let rights = |way: &Path, mode: u32| fs::set_permissions(way, Permissions::from_mode(mode)).unwrap();
    let aside = |way: &Path| fs::rename(way, way.with_extension("old")).map(|()| way.with_extension("old")).unwrap();
    // Only root can give something to another user. Everybody else gives too many rights here, which counts as little.
    let gives_away = |way: &Path| chown(way, Some(4_321), None).unwrap_or_else(|_| rights(way, 0o777));
    // One thing is different each time in a folder and a note that are right.
    type Change<'a> = &'a dyn Fn(&Path, &Path);
    let cases: [(&str, &str, Change); 17] = [
        ("nothing", "200", &|_, _| ()),
        ("the note can only be read", "200", &|_, note| rights(note, 0o400)),
        ("it is empty", "503", &|_, note| fs::write(note, "").unwrap()),
        ("its last sign is another one", "503", &|_, note| fs::write(note, boot().replace('\n', " ")).unwrap()),
        ("there is more behind it", "503", &|_, note| fs::write(note, boot() + "\n").unwrap()),
        ("the group can read it", "503", &|_, note| rights(note, 0o640)),
        ("others can write it", "503", &|_, note| rights(note, 0o602)),
        ("it can be started", "503", &|_, note| rights(note, 0o700)),
        ("it belongs to somebody else", "503", &|_, note| gives_away(note)),
        ("it is a link", "503", &|_, note| symlink(aside(note), note).unwrap()),
        ("it is a folder", "503", &|_, note| drop((aside(note), fs::create_dir(note), rights(note, 0o600)))),
        ("it is a pipe with the right text in it", "503", &|_, note| {
            aside(note);
            assert!(Command::new("mkfifo").args(["-m", "600"]).arg(note).status().unwrap().success());
            // The text stays in the pipe as long as somebody holds this end of it.
            std::mem::forget(File::options().read(true).custom_flags(libc::O_NONBLOCK).open(note).unwrap());
            fs::write(note, boot()).unwrap();
        }),
        ("the group can write into the folder", "503", &|folder, _| rights(folder, 0o720)),
        ("others can write into the folder", "503", &|folder, _| rights(folder, 0o1702)),
        ("the folder belongs to somebody else", "503", &|folder, _| gives_away(folder)),
        ("the folder is a link", "503", &|folder, _| symlink(aside(folder), folder).unwrap()),
        ("the kernel gives no number, and the note is empty", "503", &|_, note| fs::write(note, "").unwrap()),
    ];
    for (number, (case, wanted, changes)) in cases.into_iter().enumerate() {
        let folder = house.folder.join(format!("run-{number}"));
        let note = folder.join("clock-was-set");
        DirBuilder::new().mode(0o700).create(&folder).unwrap();
        fs::write(&note, boot()).unwrap();
        rights(&note, 0o600);
        changes(&folder, &note);
        house.asks_no_kernel(if case.starts_with("the kernel") { NO_NUMBER } else { NEVER_SET });
        house.environment.push(("RUNTIME_DIRECTORY", folder));
        house.starts(&RUN);
        assert_eq!(&house.asks(&head(APP, NAMES, "guest"))[9..12], wanted, "{case}");
    }
}

#[test]
fn a_house_without_a_stopwatch_does_not_run() {
    let mut house = House::new("no-stopwatch", now(), &[]);
    for kernel in [NO_CLOCK_AT_ALL, "int clock_gettime(int clock, long *time) { time[0] = -1; return time[1] = 0; }"] {
        house.asks_no_kernel(kernel);
        assert_eq!(sentence(&house, &RUN), "clock: the kernel gives no stopwatch.", "{kernel}");
    }
}

/// A pipe that is full, and the end of it where nobody reads.
fn full_pipe() -> (PipeReader, PipeWriter) {
    let (reads, log) = std::io::pipe().unwrap();
    // The same pipe once more, but whoever writes here does not wait.
    let end = format!("/proc/self/fd/{}", log.as_raw_fd());
    let mut fills = File::options().write(true).custom_flags(libc::O_NONBLOCK).open(end).unwrap();
    while fills.write(&[b'\n'; 4096]).is_ok() {}
    (reads, log)
}

#[test]
fn the_program_ends_within_a_second_when_nobody_reads_why() {
    let mut house = House::new("full-end", now(), &[]);
    let ends_within = |house: &mut House, limit: u64| {
        let (start, child) = (Instant::now(), house.child.as_mut().unwrap());
        while child.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_millis(limit) {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(child.try_wait().unwrap().map(|end| end.code()), Some(Some(1)), "after {:?}", start.elapsed());
    };
    let no_thread = "int pthread_create() { return 11; }"; // This is EAGAIN: the machine gives none.
    for kernel in [NO_CLOCK_AT_ALL, no_thread, &format!("{NO_CLOCK_AT_ALL} {no_thread}")] {
        house.asks_no_kernel(kernel);
        let (_nobody_reads, log) = full_pipe();
        house.runs(&RUN, log.into());
        ends_within(&mut house, 1_000);
    }
    // While it runs, the stopwatch (7) fails under the lock, and another clock (1) stops fifty threads at the same moment.
    for (clock, is_read) in [(7, false), (1, false), (1, true)] {
        // The end takes a little while here, so that all threads have the time to speak.
        house.asks_no_kernel(&format!(
            "#include <sys/syscall.h>\n#include <unistd.h>\nvoid exit(int code) {{ usleep(100000); _exit(code); }}
            int clock_gettime(int clock, void *time) {{
                return clock == {clock} && !access(\"broken\", F_OK) ? -1 : syscall(SYS_clock_gettime, clock, time); }}"
        ));
        let (reads, log) = full_pipe();
        house.runs(&RUN, log.into());
        waits_until("a house", || TcpStream::connect(("127.0.0.1", house.port)).is_ok());
        let mut clients: Vec<TcpStream> = (0..50).map(|_| house.sends("")).collect();
        waits_until("a thread for each of them", || house.threads() > 50);
        fs::write(house.folder.join("broken"), "").unwrap();
        clients.iter_mut().for_each(|client| drop(client.write_all(b"G")));
        if is_read {
            // Somebody reads in time, and only one thread says where it was. It does not say a value.
            thread::sleep(Duration::from_millis(200));
            let log = std::io::read_to_string(reads).unwrap();
            assert_eq!((log.trim().lines().count(), log.matches(':').count()), (2, 3), "file, line and column: {log}");
        }
        ends_within(&mut house, 1_200); // The next look at the stopwatch comes after 200 milliseconds at the latest.
        fs::remove_file(house.folder.join("broken")).unwrap();
    }
}

#[test]
fn a_log_that_nobody_reads_holds_nobody_up() {
    let mut house = House::new("full-log", now(), &[]);
    house.asks_no_kernel(NEVER_SET);
    let (reads, log) = full_pipe();
    house.runs(&RUN, log.into());
    waits_until("a house", || TcpStream::connect(("127.0.0.1", house.port)).is_ok());
    assert!(house.asks(&head(APP, NAMES, "guest")).starts_with("HTTP/1.1 503 "));
    let read = Command::new("timeout").args(["2", "cat"]).stdin(reads).output().unwrap().stdout;
    assert!(String::from_utf8(read).unwrap().ends_with(&format!(" Its home is invented.\n{NO_CLOCK}\n")));
}

#[test]
fn a_house_that_has_believed_tomorrow_answers_nobody_until_the_owner_says_yes() {
    let mut house = House::new("owner", now() + DAY, &[]);
    let says = |house: &House, word: &str| {
        let file = house.folder.join("word");
        fs::write(&file, word).unwrap();
        house.program(&["the-clock-is-right", "settings"]).stdin(File::open(file).unwrap()).output().unwrap()
    };
    house.starts(&RUN);
    for question in [head(BROWSER, NAMES, "owner"), head(APP, VALUES, "guest"), head(APP, "/", "nobody")] {
        assert_eq!(house.asks(&question).as_bytes(), answer(503, Kind::Nothing, b""));
    }
    assert_eq!(says(&house, "yes\n").stderr, b"book: Another keeper holds the lock.\n", "while the program runs");
    house.is_killed_after(&[NO_CLOCK]);

    let book = || fs::read_to_string(house.book()).unwrap();
    let before = book();
    for word in ["", "\n", "no\n", "y\n", "Yes\n", "yes \n", "yes yes\n"] {
        let output = says(&house, word);
        assert_eq!((output.status.code(), &output.stderr[..]), (Some(1), &b"Nothing was changed.\n"[..]), "{word:?}");
        assert_eq!(book(), before, "{word:?}");
    }

    let (earliest, date) =
        (now(), Command::new("date").args(["-u", "+%-d %B %Y"]).env("LC_ALL", "C").output().unwrap());
    let output = says(&house, "yes\n");
    assert!(output.status.success());
    let [question, date] = [output, date].map(|output| String::from_utf8(output.stdout).unwrap());
    assert!(question.contains(date.trim()), "{question}");
    assert_eq!(question.contains("nobody has set the clock"), !kernel_says_the_clock_is_set(), "{question}");
    let after: Value = serde_json::from_str(&book()).unwrap();
    assert!((earliest..=now()).contains(&after["latest"].as_u64().unwrap()));
    assert!(after["sessions"].as_array().unwrap().iter().all(|session| session["closed"] == true));
}

#[test]
fn it_listens_on_127_0_0_1_only_and_nothing_is_left_of_thirty_connections_that_broke_off() {
    let mut house = House::new("listens", now(), &[]);
    house.starts(&RUN);
    let about = |what: &str| format!("/proc/{}/{what}", house.child.as_ref().unwrap().id());
    let files = || {
        let links = fs::read_dir(about("fd")).unwrap().flatten().flat_map(|link| fs::read_link(link.path()));
        links.map(|file| file.display().to_string()).collect::<Vec<_>>()
    };
    // It has one socket. In the list of the kernel that one stands with 127.0.0.1, its port, and the state that listens.
    let sockets: Vec<_> = files().into_iter().filter(|file| file.starts_with("socket:")).collect();
    let all = fs::read_to_string(about("net/tcp")).unwrap();
    let ours = all.lines().filter(|line| sockets == [format!("socket:[{}]", line.split_whitespace().nth(9).unwrap())]);
    let place = format!(" 0100007F:{:04X} 00000000:0000 0A ", house.port);
    assert_eq!(ours.map(|line| line.contains(&place)).collect::<Vec<_>>(), [true], "{sockets:?}");

    let before = files().len();
    for _ in 0..10 {
        for start in ["", "GET /api/home", &head(BROWSER, VALUES, "owner")] {
            drop(house.sends(start));
        }
    }
    waits_until("nothing is left", || (house.threads(), files().len()) == (4, before));
}
