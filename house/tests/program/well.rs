//! `house is-well` at the running program: what its line says, and when the command ends with a 0.

use super::book::{NOT_KEPT, is_closed, unused};
use super::readers::{AIR, BROKEN, CLOSED, KERNEL, LAMPS, READERS, WITHOUT};
use super::readers::{doubt, has_ended, lamp, says, stopwatch, with_readers};
use super::who::played;
use crate::*;
use serde_json::Value;
use std::os::unix::net::UnixStream;

const IS_WELL: [&str; 2] = ["is-well", "settings"];
/// The clock counts. As long as there is a file `full`, the disk takes nothing.
const FULL: &str = "#define _GNU_SOURCE\n#include <dlfcn.h>\n#include <sys/syscall.h>\n#include <unistd.h>
    int adjtimex() { return 0; }
    int rename(const char *old, const char *new) { return access(\"full\", F_OK) ? syscall(SYS_rename, old, new) : -1; }";

/// The line of the program that was built with these tests. `settings` and `readers` stand in it as they are.
fn line(settings: &str, clock: bool, disk: bool, readers: &str) -> String {
    let version = house::well::version(option_env!("HOUSE_VERSION"));
    format!(r#"{{"version":"{version}","settings":{settings},"clock":{clock},"disk":{disk},"readers":[{readers}]}}"#)
}

/// The checksum of the settings that lie there now, as it stands in the line.
fn mark(house: &House) -> String {
    let text = fs::read(house.folder.join("settings")).unwrap();
    format!("\"{}\"", Sha256::digest(text).iter().map(|byte| format!("{byte:02x}")).collect::<String>())
}

/// How the command ends, what is on its screen, and what it says beside it.
fn ends(house: &House) -> (Option<i32>, String, String) {
    let output = house.program(&IS_WELL).output().unwrap();
    let [screen, said] = [output.stdout, output.stderr].map(|bytes| String::from_utf8(bytes).unwrap());
    (output.status.code(), screen, said)
}

/// Its line, and whether it ends with a 0. With a line it says nothing else.
fn asks(house: &House) -> (String, bool) {
    let (code, screen, said) = ends(house);
    assert!(matches!(code, Some(0 | 1)) && said.is_empty(), "{code:?}: {said}");
    (screen.strip_suffix('\n').expect("a whole line").to_owned(), code == Some(0))
}

#[test]
fn a_house_is_well_when_its_clock_counts_and_not_when_it_only_lives() {
    let mut house = House::new("well", now(), &[]);
    house.has_a_port();
    assert_eq!(sentence(&house, &IS_WELL), NOBODY, "it has never run");
    house.asks_no_kernel("#include <unistd.h>\nint adjtimex() { return access(\"is-set\", F_OK) ? 5 : 0; }");
    house.starts(&RUN);
    let files = || [house.book(), house.last_book()].map(|way| fs::read(way).unwrap());
    let (before, good) = (files(), (line(&mark(&house), true, true, ""), true));
    assert!(before[0].starts_with(b"2\n"), "the start has written once, also without a clock");
    assert_eq!(asks(&house), (line(&mark(&house), false, true, ""), false));
    fs::write(house.folder.join("is-set"), "").unwrap();
    assert_eq!(asks(&house), good);
    let number = house.child.as_ref().unwrap().id().to_string();
    let signal = |name: &str| Command::new("kill").args([name, &number]).status().unwrap();
    signal("-STOP");
    assert_eq!(sentence(&house, &IS_WELL), NOBODY, "it is there and does not answer");
    signal("-CONT");
    assert_eq!(asks(&house), good);
    assert_eq!(files(), before);
    house.is_killed_after(&[NO_CLOCK]);
    assert_eq!(sentence(&house, &IS_WELL), NOBODY, "only its socket is still there");
}

#[test]
fn a_book_that_is_not_on_its_disk_makes_a_no_until_a_later_question_gets_it_there() {
    let latest = now();
    let over = [0, 1].map(|number| unused(number, latest));
    let mut house = House::new("well-disk", latest, &over);
    house.starts(&WITH_A_CLOCK);
    let [good, bad] = [true, false].map(|disk| (line(&mark(&house), true, disk, ""), disk));
    // Where the house does not find its lock any more it writes nothing, because this could be another folder.
    let locks = [house.folder.join("home/book.lock"), house.other_disk.join("last.lock")];
    for (number, lock) in locks.into_iter().enumerate() {
        let away = lock.with_extension("away");
        fs::rename(&lock, &away).unwrap();
        assert_eq!(asks(&house), good, "the last text is on the disk");
        // This question finds a session that is over, so the house has to write.
        let question = head(APP, NAMES, &format!("unused-{number}"));
        assert!(house.asks(&question).starts_with("HTTP/1.1 503 "));
        assert_eq!([asks(&house), asks(&house)], [bad.clone(), bad.clone()]);
        assert!(!is_closed(&house, &over[number]));
        fs::rename(&away, &lock).unwrap();
        assert_eq!(asks(&house), good);
        assert!(is_closed(&house, &over[number]), "what it says is true");
    }
    house.is_killed_after(&[NOT_KEPT]);
}

#[test]
fn a_house_that_cannot_write_when_it_starts_stays_and_is_not_well_until_it_can() {
    let mut house = House::new("well-full", now(), &[]);
    house.asks_no_kernel(FULL);
    let full = house.folder.join("full");
    fs::write(&full, "").unwrap();
    house.starts(&RUN);
    assert_eq!(asks(&house), (line(&mark(&house), true, false, ""), false));
    assert!(house.asks(&head(APP, NAMES, "owner")).starts_with("HTTP/1.1 503 "), "as after every later no");
    fs::remove_file(full).unwrap();
    assert_eq!(asks(&house), (line(&mark(&house), true, true, ""), true));
    house.dies();
    assert_eq!(house.log().matches(NOT_KEPT).count(), 1);
}

#[test]
fn it_says_which_reader_is_here_and_when_it_was_heard_and_with_which_settings_it_runs() {
    let mut house = with_readers("well-readers", READERS);
    // Whoever is no played reader is asked at the real kernel.
    let kernel = KERNEL.replace(": -1;", ": syscall(SYS_getsockopt, socket, level, name, pid_uid_gid, size);");
    house.asks_no_kernel(&format!("#include <sys/syscall.h>\n#include <unistd.h>{kernel}"));
    house.starts(&RUN);
    let settings = house.folder.join("settings");
    let (text, mark) = (fs::read_to_string(&settings).unwrap(), mark(&house));
    let is_so = |lamps: bool, air: bool| {
        let readers =
            [(LAMPS, lamps), (AIR, air)].map(|(user, here)| format!(r#"{{"user":{user},"here":{here},"heard":null}}"#));
        asks(&house) == (line(&mark, true, true, &readers.join(",")), false)
    };
    assert!(is_so(false, false), "{:?}", asks(&house));
    // From now on another text lies there. It is right too, and the house does not run with it.
    fs::write(&settings, text + "\n").unwrap();
    let mut lamps = house.hears_from(LAMPS);
    waits_until("one of them is here", || is_so(true, false));
    let mut air = house.hears_from(AIR);
    waits_until("both are here", || is_so(true, true));

    let heard = |one: usize| serde_json::from_str::<Value>(&asks(&house).0).unwrap()["readers"][one]["heard"].as_u64();
    says(&mut lamps, &lamp("lamp-1", stopwatch(), 10));
    waits_until("a report", || heard(0).is_some());
    assert!(!asks(&house).1 && heard(1).is_none(), "nobody has heard the other one");
    says(&mut air, &doubt("air-1", stopwatch()));
    waits_until("a doubt", || asks(&house).1);
    waits_until("two seconds without a word about a thing", || {
        (&lamps).write_all(b"{\"word\":\"here\"}\n").unwrap();
        heard(0) >= Some(2)
    });
    // Neither what comes with a wrong word counts, nor what the house itself says at the end of a connection.
    says(&mut lamps, &(lamp("lamp-1", stopwatch(), 20) + "lamp-1 is on\n"));
    waits_until("the end of a connection", || !asks(&house).1);
    assert!(heard(0) >= Some(2) && asks(&house).0.contains(r#""user":1001,"here":false,"#));
    let _lamps = house.hears_from(LAMPS);
    waits_until("it has come again, and what it has said goes on counting", || asks(&house).1);
    drop(air);
    waits_until("the end of the other one", || !asks(&house).1);
    house.is_killed_after(&[WITHOUT, BROKEN, CLOSED]);
}

#[test]
fn whoever_asks_at_the_first_moment_hears_of_every_reader_and_of_a_disk_that_takes_nothing() {
    let mut house = with_readers("well-start", READERS);
    // After each new thread the start waits for a while, and the thread goes on.
    house.asks_no_kernel(&format!(
        "{FULL}\nint pthread_create(void *thread, void *about, void *work, void *with) {{
            int (*creates)(void *, void *, void *, void *) = dlsym(RTLD_NEXT, \"pthread_create\");
            return creates(thread, about, work, with) || usleep(300000); }}"
    ));
    fs::write(house.folder.join("full"), "").unwrap();
    house.runs(&RUN, Stdio::null());
    waits_until("a socket", || UnixStream::connect(house.folder.join("home/machine")).is_ok());
    let (line, _) = asks(&house);
    let all = [r#""clock":true,"disk":false,"#, r#""user":1001,"#, r#""user":1002,"#];
    assert!(all.iter().all(|part| line.contains(part)), "{line}");
}

#[test]
fn whoever_says_nothing_or_half_a_line_holds_up_no_question_and_the_next_command_not_for_long() {
    let mut house = House::new("well-silent", now(), &[]);
    house.starts(&WITH_A_CLOCK);
    let silent = ["", "is-", "is-well"].map(|half| {
        let mut stream = UnixStream::connect(house.folder.join("home/machine")).unwrap();
        stream.write_all(half.as_bytes()).unwrap();
        stream
    });
    let mut answers = 0;
    thread::scope(|scope| {
        let command = scope.spawn(|| asks(&house));
        while !command.is_finished() {
            assert!(house.asks(&head(APP, NAMES, "owner")).starts_with("HTTP/1.1 200 "));
            answers += 1;
        }
        assert_eq!(command.join().unwrap(), (line(&mark(&house), true, true, ""), true));
    });
    assert!(answers > 10 && silent.iter().all(has_ended), "{answers} answers in three seconds");
    house.is_killed_after(&[]);
}

#[test]
fn only_a_whole_yes_with_a_line_that_says_the_same_ends_with_a_0() {
    let mut house = House::new("well-wrong", now(), &[]);
    // This socket lies in another folder than the book, as in a real home. The test plays the house there.
    let way = house.folder.join("machine");
    house.has_a_port();
    fs::write(house.folder.join("settings"), house.settings().replace("home/machine", "machine")).unwrap();
    let hears = |answer: &str| played(&way, answer, || ends(&house));
    let asked = || "is-well\n".to_owned();
    let [good, bad] = [true, false].map(|clock| line("null", clock, true, ""));
    assert_eq!(hears(&format!("yes {good}\n")), (asked(), (Some(0), format!("{good}\n"), String::new())));
    assert_eq!(hears(&format!("no {bad}\n")), (asked(), (Some(1), format!("{bad}\n"), String::new())));
    let half = &good[..good.len() - 1];
    // One answer stands between two bars.
    let wrong = "|yes\n|yes \n|yes {}\n|yes GOOD|yes HALF\n|yes BAD\n|no GOOD\n|GOOD\n|YES GOOD\n|yes GOOD\nno BAD\n|yes GOODLONG\n";
    for case in wrong.split('|') {
        let answer = case.replace("GOOD", &good).replace("HALF", half).replace("BAD", &bad);
        let answer = answer.replace("LONG", &" ".repeat(4_096));
        assert_eq!(hears(&answer), (asked(), (Some(1), String::new(), format!("{NOBODY}\n"))), "{case:?}");
    }
}
