use crate::*;
use house::keep::Keeper;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::Path;

const ONLY_THE_USER: &str = "user: only the user of the program can say this, for example with sudo -u.";
const HELD: &str = "book: Another keeper holds the lock.";
const PLAYED_DISK: &str = r#"
    #include <stdio.h>
    #include <stdlib.h>
    #include <unistd.h>
    #include <sys/syscall.h>
    static int calls = 0;
    static int step(int result) {
        const char *stop = getenv("HOUSE_STEP_STOP");
        const char *wait = getenv("HOUSE_STEP_WAIT");
        calls++;
        if (stop && calls == atoi(stop)) _exit(73);
        if (wait && calls == atoi(wait)) {
            FILE *ready = fopen("waiting", "w");
            if (ready) fclose(ready);
            while (access("go", F_OK)) usleep(10000);
        }
        return result;
    }
    int fsync(int fd) { return step(syscall(SYS_fsync, fd)); }
    int rename(const char *old, const char *new) { return step(syscall(SYS_rename, old, new)); }
"#;

fn a_house(name: &str) -> House {
    let mut house = House::new(name, now(), &[]);
    house.has_a_port();
    fs::write(house.folder.join("yes"), "yes\n").unwrap();
    house
}

fn backup(house: &House) -> PathBuf {
    let way = house.folder.join("backup");
    fs::copy(house.book(), &way).unwrap();
    way
}

fn restoration(house: &House, file: &Path) -> Command {
    let words = ["book-from-backup", "settings", file.to_str().unwrap(), "clock-is-set"];
    let mut command = house.program(&words);
    command.stdin(File::open(house.folder.join("yes")).unwrap());
    command
}

fn says_as(house: &House, words: &[&str], user: Option<u32>) -> Result<String, String> {
    let mut command = house.program(words);
    command.stdin(File::open(house.folder.join("yes")).unwrap());
    if let Some(user) = user {
        command.uid(user).gid(user);
    }
    let output = command.output().unwrap();
    let [screen, sentence] = [output.stdout, output.stderr].map(|bytes| String::from_utf8(bytes).unwrap());
    if output.status.success() { Ok(screen) } else { Err(sentence.trim_end().to_owned()) }
}

fn says(house: &House, words: &[&str]) -> Result<String, String> {
    says_as(house, words, None)
}

/// Uses the book itself, so this also works when there is no second file and no other backup.
fn repairs(house: &mut House) {
    let book = house.book();
    let file = book.to_str().unwrap();
    says(house, &["book-from-backup", "settings", file, "clock-is-set"]).unwrap();
    house.starts(&WITH_A_CLOCK);
    house.is_killed_after(&[]);
}

#[test]
fn book_from_backup_asks_nothing_and_changes_nothing_while_the_house_runs() {
    let mut house = a_house("running-house");
    house.starts(&WITH_A_CLOCK);
    let before = [fs::read(house.book()).unwrap(), fs::read(house.last_book()).unwrap()];
    let output = restoration(&house, &house.book()).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "a question was asked: {output:?}");
    assert_eq!(String::from_utf8(output.stderr).unwrap().trim_end(), HELD);
    let after = [fs::read(house.book()).unwrap(), fs::read(house.last_book()).unwrap()];
    assert_eq!(after, before);
    house.is_killed_after(&[]);
}

#[test]
fn the_second_file_is_locked_before_the_book_can_change() {
    let house = a_house("second-lock");
    let backup = backup(&house);
    let before = fs::read(house.book()).unwrap();
    let (_held, _) = Keeper::open(&house.last_book()).unwrap();
    let file = backup.to_str().unwrap();
    let said = says(&house, &["book-from-backup", "settings", file, "clock-is-set"]);
    assert_eq!(said, Err("last_book: Another keeper holds the lock.".to_owned()));
    assert_eq!(fs::read(house.book()).unwrap(), before);
}

#[test]
fn a_new_book_with_an_old_or_missing_second_file_is_refused_and_repaired() {
    for old_second in [true, false] {
        let name = if old_second { "old-second" } else { "missing-second" };
        let mut house = a_house(name);
        let (book, _) = TwoFiles::first(&written(now() + DAY, Vec::new()).write());
        fs::write(house.book(), book).unwrap();
        if !old_second {
            fs::remove_file(house.last_book()).unwrap();
        }
        let said = sentence(&house, &WITH_A_CLOCK);
        let place = if old_second { "book: " } else { "last_book: " };
        assert!(said.starts_with(place), "{said}");
        assert!(said.contains("book-from-backup"), "{said}");
        repairs(&mut house);
    }
}

#[test]
fn a_stop_after_every_disk_step_leaves_a_pair_or_a_refusal_and_the_book_repairs_it() {
    let mut house = a_house("steps");
    house.asks_no_kernel(PLAYED_DISK);
    let backup = backup(&house);
    for step in 1..=6 {
        let mut command = restoration(&house, &backup);
        let output = command.env("HOUSE_STEP_STOP", step.to_string()).output().unwrap();
        assert_eq!(output.status.code(), Some(73), "step {step}: {output:?}");
        if matches!(step, 1 | 5 | 6) {
            house.starts(&WITH_A_CLOCK);
            house.is_killed_after(&[]);
        } else {
            let said = sentence(&house, &WITH_A_CLOCK);
            assert!(said.starts_with("book: "), "step {step}: {said}");
            assert!(said.contains("book-from-backup"), "step {step}: {said}");
        }
        repairs(&mut house);
    }
}

#[test]
fn both_locks_are_held_while_either_file_is_written() {
    let mut house = a_house("held-between");
    house.asks_no_kernel(PLAYED_DISK);
    let backup = backup(&house);
    let file = backup.to_str().unwrap();
    let words = ["book-from-backup", "settings", file, "clock-is-set"];
    for step in [2, 5] {
        for name in ["waiting", "go"] {
            let _ = fs::remove_file(house.folder.join(name));
        }
        let mut command = restoration(&house, &backup);
        command.env("HOUSE_STEP_WAIT", step.to_string());
        command.stdout(Stdio::null()).stderr(Stdio::piped());
        let child = command.spawn().unwrap();
        waits_until("the played disk waits", || house.folder.join("waiting").exists());
        assert_eq!(sentence(&house, &WITH_A_CLOCK), HELD, "house at step {step}");
        assert_eq!(says(&house, &words), Err(HELD.to_owned()), "second command at step {step}");
        fs::write(house.folder.join("go"), "").unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "step {step}: {output:?}");
        house.starts(&WITH_A_CLOCK);
        house.is_killed_after(&[]);
    }
}

#[test]
fn two_first_commands_at_once_leave_one_good_pair() {
    let mut house = House::without_a_book("two-first");
    house.has_a_port();
    fs::write(house.folder.join("yes"), "yes\n").unwrap();
    house.asks_no_kernel(PLAYED_DISK);
    let words = ["first", "settings", "clock-is-set"];
    let mut command = house.program(&words);
    command.env("HOUSE_STEP_WAIT", "2").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let child = command.spawn().unwrap();
    waits_until("the first command waits", || house.folder.join("waiting").exists());

    let before = fs::read(house.book()).unwrap();
    assert!(!house.last_book().exists(), "the first command made a second file already");
    assert_eq!(says(&house, &words), Err(HELD.to_owned()));
    assert_eq!(fs::read(house.book()).unwrap(), before, "the second command changed the book");
    assert!(!house.last_book().exists(), "the second command made a second file");

    fs::write(house.folder.join("go"), "").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(house.reads_the_book().people.is_empty());
    house.starts(&WITH_A_CLOCK);
    house.is_killed_after(&[]);
}

#[test]
fn no_command_waits_for_more_than_five_seconds_for_a_house_that_hangs() {
    let mut house = a_house("full-queue");
    house.starts(&WITH_A_CLOCK);
    let number = house.child.as_ref().unwrap().id().to_string();
    assert!(Command::new("kill").args(["-STOP", &number]).status().unwrap().success());
    // The queue of a socket has one place more than the kernel says. When it is full, a connect waits for ever.
    let places: usize = fs::read_to_string("/proc/sys/net/core/somaxconn").unwrap().trim().parse().unwrap();
    for _ in 0..=places {
        drop(UnixStream::connect(house.folder.join("home/machine")).unwrap());
    }
    for what in ["is-well", "owner-again"] {
        let mut command = Command::new("timeout");
        command.args(["8", env!("CARGO_BIN_EXE_house"), what, "settings"]).current_dir(&house.folder);
        let output = command.stdin(File::open(house.folder.join("yes")).unwrap()).output().unwrap();
        let said = String::from_utf8(output.stderr).unwrap();
        assert_eq!((output.status.code(), said), (Some(1), format!("{NOBODY}\n")), "{what}");
    }
}

#[test]
fn only_the_user_of_the_program_can_say_a_command() {
    if fs::metadata("/proc/self").unwrap().uid() != 0 {
        println!("only_the_user_of_the_program_can_say_a_command needs root; nothing was done.");
        return;
    }
    let mut house = a_house("command-user");
    let backup = backup(&house);
    fs::write(house.folder.join("log"), "").unwrap();
    for folder in [&house.folder, &house.other_disk] {
        let status = Command::new("chown").args(["-R", "1001:1001"]).arg(folder).status().unwrap();
        assert!(status.success());
    }
    fs::set_permissions(&house.folder, PermissionsExt::from_mode(0o711)).unwrap();
    let file = backup.to_str().unwrap();
    for words in [
        &["first", "settings"][..],
        &["owner-again", "settings"][..],
        &["the-clock-is-right", "settings"][..],
        &["book-from-backup", "settings", file, "clock-is-set"][..],
    ] {
        assert_eq!(says_as(&house, words, Some(0)), Err(ONLY_THE_USER.to_owned()), "{words:?}");
    }
    let other = says_as(&house, &["owner-again", "settings"], Some(1002)).unwrap_err();
    assert!(other == ONLY_THE_USER || other.starts_with("settings: "), "{other}");

    house.has_a_port();
    let log = File::create(house.folder.join("log")).unwrap();
    let mut start = house.program(&WITH_A_CLOCK);
    start.uid(1001).gid(1001).stdin(Stdio::null()).stdout(Stdio::null()).stderr(log);
    house.child = Some(start.spawn().unwrap());
    waits_until("a start as user 1001", || house.log().ends_with('\n'));
    assert!(house.log().starts_with("The house answers"), "{}", house.log());
    let screen = says_as(&house, &["owner-again", "settings"], Some(1001)).unwrap();
    assert!(screen.contains("\nhttps://house.test:8443/new#"), "{screen}");
    house.is_killed_after(&[]);
}
