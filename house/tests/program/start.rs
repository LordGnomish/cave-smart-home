//! The start, what the program holds open, and the word of the owner. No test here needs a clock that was set.

use crate::*;
use serde_json::Value;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;

/// The one sentence of a program that does not start. It ends with a 1 and says nothing else. One that hangs is stopped
/// after ten seconds, and that is another number.
fn sentence(house: &House, words: &[&str]) -> String {
    let mut program = Command::new("timeout");
    program.current_dir(&house.folder).args(["10", env!("CARGO_BIN_EXE_house")]).args(words);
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
    for (bytes, wanted) in [(8_193, too_long), (8_192, "port: address in use.")] {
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
    assert_eq!(sentence(&house, &RUN), "home: this home cannot be run yet.");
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
    waits_until("nothing is left", || (house.threads(), files().len()) == (3, before));
}
