//! Who may use the socket of the readers and the one of the machine, and what survives a connection or a start.

use super::readers::{KERNEL, LAMPS, READERS, has_ended, lamp, says, shines, stopwatch, with_readers};
use crate::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt, chown, symlink};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;

fn root_for(case: &str) -> bool {
    let root = fs::metadata("/proc/self").unwrap().uid() == 0;
    if !root {
        println!("{case}: this part needs root and does nothing here.");
    }
    root
}

struct Children(Vec<Child>);

impl Drop for Children {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl House {
    /// Its folders and both files of the book belong to this user, too.
    fn starts_as(&mut self, uid: u32, gid: u32) {
        for way in [&self.folder, &self.folder.join("home"), &self.book(), &self.other_disk, &self.last_book()] {
            chown(way, Some(uid), Some(gid)).unwrap();
        }
        self.dies();
        self.has_a_port();
        let log = File::create(self.folder.join("log")).unwrap();
        // This user may not go to where cargo has built it, so he gets a copy that belongs to root.
        let copy = self.folder.join("program");
        fs::copy(env!("CARGO_BIN_EXE_house"), &copy).unwrap();
        let mut program = Command::new(copy);
        program.args(RUN).current_dir(&self.folder).env_remove("RUNTIME_DIRECTORY").envs(self.environment.clone());
        self.child =
            Some(program.uid(uid).gid(gid).stdin(Stdio::null()).stdout(Stdio::null()).stderr(log).spawn().unwrap());
        waits_until("a line in the log", || self.log().ends_with('\n'));
        if self.log() == "port: address in use.\n" {
            self.starts_as(uid, gid);
        }
    }
}

#[test]
fn real_users_get_to_the_socket_only_through_its_folder_and_the_kernel() {
    if !root_for("real users") {
        return;
    }
    let readers = r#"[{"user":1102,"things":["lamp-1"]},{"user":1103,"things":["lamp-2"]}]"#;
    let mut house = with_readers("real-users", readers);
    house.asks_no_kernel("int adjtimex() { return 0; }");
    fs::set_permissions(&house.folder, PermissionsExt::from_mode(0o750)).unwrap();
    house.starts_as(1_101, 2_401);
    assert_eq!(fs::metadata(house.folder.join("socket")).unwrap().mode() & 0o777, 0o660);

    let speaks = "import socket, sys, time; s = socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); \
        s.sendall(sys.argv[2].encode()); time.sleep(30)";
    let mut children = Children(Vec::new());
    for (user, thing) in [(1_102, "lamp-1"), (1_103, "lamp-2")] {
        let word = lamp(thing, stopwatch(), 10);
        let mut reader = Command::new("python3");
        reader
            .args(["-I", "-c", speaks])
            .arg(house.folder.join("socket"))
            .arg(word)
            .uid(user)
            .gid(2_401)
            .stderr(Stdio::null());
        children.0.push(reader.spawn().unwrap());
        house.will_say_about(thing, &shines(10, "null"));
    }

    let visit = "import socket, sys; s = socket.socket(socket.AF_UNIX); s.settimeout(5)\n\
        try: s.connect(sys.argv[1])\n\
        except PermissionError: print('folder')\n\
        else: print('closed' if s.recv(1) == b'' else 'answered')";
    let opens = |user, group| {
        let mut visitor = Command::new("python3");
        visitor.args(["-I", "-c", visit]).arg(house.folder.join("socket")).uid(user).gid(group);
        let output = visitor.output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(opens(1_104, 2_404), "folder\n", "a stranger without the group cannot reach the socket");
    let start = Instant::now();
    assert_eq!(opens(1_104, 2_401), "closed\n", "a stranger with the group is no reader");
    assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
    assert_eq!(opens(1_101, 2_401), "closed\n", "the user of the house is no reader either");
}

/// Plays a house at this socket, with this answer to one question. Gives back the question, and what comes out of `asks`.
pub(crate) fn played<T>(way: &std::path::Path, answer: &str, asks: impl FnOnce() -> T) -> (String, T) {
    let _ = fs::remove_file(way);
    let listener = UnixListener::bind(way).unwrap();
    thread::scope(|scope| {
        let plays = scope.spawn(|| {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = String::new();
            BufReader::new(&stream).read_line(&mut asked).unwrap();
            let _ = stream.write_all(answer.as_bytes());
            asked
        });
        let end = asks();
        drop(UnixStream::connect(way)); // When nobody has asked, this is the end of the waiting.
        (plays.join().unwrap(), end)
    })
}

#[test]
fn root_may_only_ask_whether_the_house_is_well_and_a_stranger_may_ask_nothing() {
    if !root_for("root at the socket of the machine") {
        return;
    }
    let mut house = House::new("root-asks", now(), &[]);
    house.asks_no_kernel("int adjtimex() { return 0; }");
    fs::set_permissions(&house.folder, PermissionsExt::from_mode(0o755)).unwrap();
    house.starts_as(1_101, 2_401);
    let (folder, way) = (house.folder.clone(), house.folder.join("home/machine"));
    let asks = |user: u32| {
        let mut command = Command::new(folder.join("program"));
        let output = command.args(["is-well", "settings"]).current_dir(&folder).uid(user).gid(user).output().unwrap();
        (output.status.code(), [output.stdout, output.stderr].map(|bytes| String::from_utf8(bytes).unwrap()))
    };
    let (code, [line, said]) = asks(0);
    assert_eq!((code, said.as_str(), line.contains(r#","clock":true,"disk":true,"#)), (Some(0), "", true), "{line}");
    assert_eq!(asks(1_101), (Some(0), [line.clone(), String::new()]), "the user of the program");
    let nobody = (Some(1), [String::new(), format!("{NOBODY}\n")]);
    assert_eq!(asks(1_104), nobody, "a stranger may not enter the folder");
    assert_eq!(house.log().lines().count(), 1, "a question leaves nothing there");

    let mark = "0".repeat(64);
    for words in [format!("first {mark}\n"), format!("owner-again {mark}\n"), "is-well now\n".to_owned()] {
        let mut root = UnixStream::connect(&way).unwrap();
        root.write_all(words.as_bytes()).unwrap();
        assert_eq!(root.read(&mut [0]).unwrap_or(0), 0, "root says {words}");
    }
    let stranger = "Somebody else has opened the socket of the owner, and his connection was closed.";
    house.is_killed_after(&[stranger]);

    // Now everybody may enter the folder, and only the kernel says who is there.
    house.starts_as(1_101, 2_401);
    fs::set_permissions(folder.join("home"), PermissionsExt::from_mode(0o711)).unwrap();
    fs::set_permissions(&way, PermissionsExt::from_mode(0o666)).unwrap();
    assert_eq!(asks(1_104), nobody);
    house.is_killed_after(&[stranger]);

    // Here root is the house and would say that all is well. But the book belongs to somebody else, so nobody asks it.
    assert_eq!(played(&way, &format!("yes {line}"), || asks(0)), (String::new(), nobody));
}

#[derive(Clone, Copy)]
enum FolderChange {
    Mode(u32),
    LastLink,
    AboveLink,
    AboveWritable(bool),
    Owner,
}

#[test]
fn the_folder_of_the_readers_socket_is_safe_or_nothing_is_left_behind() {
    let cases = [
        ("others may enter", FolderChange::Mode(0o701)),
        ("the group may write", FolderChange::Mode(0o770)),
        ("the folder itself is a link", FolderChange::LastLink),
        ("a folder above it is a link", FolderChange::AboveLink),
        ("everybody can write above it", FolderChange::AboveWritable(false)),
        ("a sticky folder above it", FolderChange::AboveWritable(true)),
        ("the folder belongs to somebody else", FolderChange::Owner),
    ];
    for (number, (case, change)) in cases.into_iter().enumerate() {
        if matches!(change, FolderChange::Owner) && !root_for("a folder of somebody else") {
            continue;
        }
        let mut house = with_readers(&format!("socket-folder-{number}"), READERS);
        let real = house.folder.join("real");
        let folder = real.join("folder");
        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&real, PermissionsExt::from_mode(0o755)).unwrap();
        fs::set_permissions(&folder, PermissionsExt::from_mode(0o750)).unwrap();
        let mut shown = folder.clone();
        match change {
            FolderChange::Mode(mode) => fs::set_permissions(&folder, PermissionsExt::from_mode(mode)).unwrap(),
            FolderChange::LastLink => {
                shown = house.folder.join("linked");
                symlink(&folder, &shown).unwrap();
            }
            FolderChange::AboveLink => {
                let link = house.folder.join("linked");
                symlink(&real, &link).unwrap();
                shown = link.join("folder");
            }
            FolderChange::AboveWritable(sticky) => {
                let mode = if sticky { 0o1777 } else { 0o777 };
                fs::set_permissions(&real, PermissionsExt::from_mode(mode)).unwrap();
            }
            FolderChange::Owner => chown(&folder, Some(1_104), None).unwrap(),
        }
        let socket = shown.join("readers");
        let old = house.folder.join("socket");
        house.home = house.home.replace(&format!("{old:?}"), &format!("{socket:?}"));
        house.has_a_port();
        if matches!(change, FolderChange::AboveWritable(true)) {
            house.starts(&RUN);
            assert!(fs::symlink_metadata(&socket).is_ok(), "{case}: the sticky exception above the folder is right");
            house.dies();
            continue;
        }
        assert_eq!(sentence(&house, &RUN), "socket: permission denied.", "{case}");
        assert!(fs::symlink_metadata(&socket).is_err(), "{case}: a socket was left behind");
        assert!(fs::symlink_metadata(house.folder.join("home/machine")).is_err(), "{case}: machine was left behind");
    }
}

const SET_ONCE: &str = "int adjtimex() { static int asked; return ++asked == 2 ? 0 : 5; }";
const NEVER_SET: &str = "int adjtimex() { return 5; }";

fn clock_status(house: &House) -> String {
    house.asks(&head(APP, NAMES, "guest"))[9..12].to_owned()
}

#[derive(Clone, Copy)]
enum Runtime {
    Right,
    Two,
    Relative,
    LinkAbove,
    Writable,
}

#[test]
fn the_clock_note_counts_only_in_one_safe_runtime_folder() {
    let cases = [
        ("the right folder", Runtime::Right),
        ("two folders with a colon", Runtime::Two),
        ("a relative way", Runtime::Relative),
        ("a link above it", Runtime::LinkAbove),
        ("others can write into it", Runtime::Writable),
    ];
    for (number, (case, kind)) in cases.into_iter().enumerate() {
        let counts = matches!(kind, Runtime::Right);
        let mut house = House::new(&format!("runtime-{number}"), now(), &[]);
        let real = house.folder.join("real");
        let folder = real.join("run");
        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&real, PermissionsExt::from_mode(0o755)).unwrap();
        fs::set_permissions(&folder, PermissionsExt::from_mode(0o700)).unwrap();
        let mut notes = vec![folder.join("clock-was-set")];
        let runtime = match kind {
            Runtime::Right => folder.clone(),
            Runtime::Two => {
                let other = house.folder.join("other");
                fs::create_dir(&other).unwrap();
                notes.push(other.join("clock-was-set"));
                PathBuf::from(format!("{}:{}", folder.display(), other.display()))
            }
            Runtime::Relative => PathBuf::from("real/run"),
            Runtime::LinkAbove => {
                let link = house.folder.join("linked");
                symlink(&real, &link).unwrap();
                link.join("run")
            }
            Runtime::Writable => {
                fs::set_permissions(&folder, PermissionsExt::from_mode(0o702)).unwrap();
                folder.clone()
            }
        };
        house.asks_no_kernel(SET_ONCE);
        house.environment.push(("RUNTIME_DIRECTORY", runtime.clone()));
        house.starts(&RUN);
        waits_until(case, || clock_status(&house) == "200");
        if counts {
            waits_until("a note", || notes[0].exists());
        } else {
            thread::sleep(Duration::from_millis(1_500));
        }
        house.dies();
        for note in &notes {
            assert_eq!(note.exists(), counts, "{case}: what the first start left");
        }

        // A planted note shows whether the second start wrongly believes the folder; it is not one left by the house.
        if !counts {
            let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
            for note in &notes {
                fs::write(note, &boot).unwrap();
                fs::set_permissions(note, PermissionsExt::from_mode(0o600)).unwrap();
            }
        }
        house.asks_no_kernel(NEVER_SET);
        house.environment.push(("RUNTIME_DIRECTORY", runtime));
        house.starts(&RUN);
        if counts {
            waits_until(case, || clock_status(&house) == "200");
        } else {
            assert_eq!(clock_status(&house), "503", "{case}: the planted note must not count");
        }
        house.dies();
        for note in &notes {
            if counts {
                assert!(note.exists(), "{case}: the note is still there");
            } else {
                let _ = fs::remove_file(note);
                assert!(!note.exists(), "{case}: this house left no note");
            }
        }
    }
}

const BOOT_FROM_A_FILE: &str = r#"
    char *strstr(const char *, const char *); int openat64(int, const char *, int, ...);
    int open64(const char *way, int flags, int mode) {
        return openat64(-100, strstr(way, "boot_id") ? "boot" : way, flags, mode); }"#;

#[test]
fn only_a_whole_lower_hexadecimal_number_of_this_start_gets_a_note() {
    let right = "01234567-89ab-4def-8abc-0123456789ab";
    let cases = [
        ("without a line end", right.to_owned(), true),
        ("with one line end", format!("{right}\n"), true),
        ("a capital digit", right.replace('a', "A"), false),
        ("wrong groups", right.replace('-', ""), false),
        ("not hexadecimal", right.replacen('0', "g", 1), false),
        ("too short", right[..right.len() - 1].to_owned(), false),
        ("too long", format!("{right}0"), false),
        ("two line ends", format!("{right}\n\n"), false),
        ("something behind the line end", format!("{right}\n "), false),
    ];
    for (number, (case, text, counts)) in cases.into_iter().enumerate() {
        let mut house = House::new(&format!("boot-number-{number}"), now(), &[]);
        let folder = house.folder.join("run");
        fs::create_dir(&folder).unwrap();
        fs::set_permissions(&folder, PermissionsExt::from_mode(0o700)).unwrap();
        let note = folder.join("clock-was-set");
        fs::write(house.folder.join("boot"), &text).unwrap();
        house.asks_no_kernel(&format!("{SET_ONCE}\n{BOOT_FROM_A_FILE}"));
        house.environment.push(("RUNTIME_DIRECTORY", folder.clone()));
        house.starts(&RUN);
        waits_until(case, || clock_status(&house) == "200");
        if counts {
            waits_until("a note", || note.exists());
        } else {
            thread::sleep(Duration::from_millis(1_500));
        }
        house.dies();
        assert_eq!(note.exists(), counts, "{case}: what the first start left");
        if !counts {
            fs::write(&note, &text).unwrap();
            fs::set_permissions(&note, PermissionsExt::from_mode(0o600)).unwrap();
        }
        house.asks_no_kernel(&format!("{NEVER_SET}\n{BOOT_FROM_A_FILE}"));
        house.environment.push(("RUNTIME_DIRECTORY", folder));
        house.starts(&RUN);
        if counts {
            waits_until(case, || clock_status(&house) == "200");
        } else {
            assert_eq!(clock_status(&house), "503", "{case}: this note must not count");
        }
        house.dies();
        if !counts {
            let _ = fs::remove_file(&note);
        }
        assert_eq!(note.exists(), counts, "{case}");
    }
}

#[test]
fn unknown_users_and_a_short_answer_of_the_kernel_get_in_nowhere() {
    let mut house = with_readers("unknown-settings", READERS);
    house.has_a_port();
    let right = house.settings();
    let mut refusal = None;
    for user in [0, 65_534, u32::MAX] {
        let settings = right.replace("\"user\":1001", &format!("\"user\":{user}"));
        fs::write(house.folder.join("settings"), settings).unwrap();
        let said = sentence(&house, &RUN);
        assert!(said.starts_with("readers[0]: ") && said.ends_with('.'), "{user}: {said}");
        if let Some(wanted) = &refusal {
            assert_eq!(&said, wanted, "{user}: another refusal than for 0");
        } else {
            refusal = Some(said);
        }
    }

    for (number, (case, user, size)) in
        [("nobody", 65_534, 12), ("the unknown user", u32::MAX, 12), ("a short ucred", LAMPS, 4)]
            .into_iter()
            .enumerate()
    {
        let mut house = with_readers(&format!("unknown-peer-{number}"), READERS);
        house.asks_no_kernel(&KERNEL.replace("*size = 12;", &format!("*size = {size};")));
        house.starts(&RUN);
        let reader = house.hears_from(user);
        waits_until(case, || has_ended(&reader));
    }
}

#[test]
fn after_the_first_word_of_a_newer_connection_the_old_things_stay_in_doubt() {
    let mut house = with_readers("two-hundred-ends", READERS);
    house.starts(&RUN);
    let pid = house.child.as_ref().unwrap().id();
    let signal = |name: &str| {
        assert!(Command::new("kill").args([name, &pid.to_string()]).status().unwrap().success());
    };
    for round in 0..200 {
        let at = stopwatch();
        let mut older = house.hears_from(LAMPS);
        says(&mut older, &lamp("lamp-1", at, 10));
        house.will_say_about("lamp-1", &shines(10, "null"));
        signal("-STOP");
        waits_until("a stopped house", || {
            fs::read_to_string(format!("/proc/{pid}/stat")).unwrap().rsplit_once(") ").unwrap().1.starts_with('T')
        });
        says(&mut older, &lamp("lamp-1", at + 1, 11));
        fs::write(house.folder.join("who"), LAMPS.to_string()).unwrap();
        let mut newer = UnixStream::connect(house.folder.join("socket")).unwrap();
        signal("-CONT");

        waits_until("the end of the older connection", || has_ended(&older));
        let at = stopwatch();
        says(&mut newer, &lamp("lamp-2", at, 20));
        house.will_say_about("lamp-2", &shines(20, "null"));
        let possible = [shines(10, r#""apart""#), shines(11, r#""apart""#)];
        assert!(possible.contains(&house.says_about("lamp-1")), "round {round}: the old thing is not in doubt");
        says(&mut newer, &lamp("lamp-2", at + 1, 21));
        house.will_say_about("lamp-2", &shines(21, "null"));
        assert!(possible.contains(&house.says_about("lamp-1")), "round {round}: an old report came after the end");
    }
}
