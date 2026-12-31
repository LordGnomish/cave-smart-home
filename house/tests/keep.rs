use house::keep::{Keeper, No};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

const LIMIT: usize = 1_048_576;
const LOCK_TEST: &str = "lock_is_held_until_keeper_or_process_ends";
const CRASH_TEST: &str = "crashes_leave_a_whole_new_enough_text";
const UMASK_TEST: &str = "rights_are_600_with_umask_zero";
static NEXT_FOLDER: AtomicU64 = AtomicU64::new(0);

struct Folder {
    path: PathBuf,
}

impl Folder {
    fn new(word: &str) -> Self {
        let serial = NEXT_FOLDER.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("house-keep-{word}-{}-{serial}", std::process::id()));
        make_directory(&path);
        Self { path }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn make_directory(path: &Path) -> PathBuf {
    fs::create_dir(path).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    path.to_path_buf()
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

fn write_file(path: &Path, body: &[u8]) {
    let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path).unwrap();
    file.write_all(body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn identity(path: &Path) -> (u64, i64, i64) {
    let meta = fs::metadata(path).unwrap();
    (meta.ino(), meta.mtime(), meta.mtime_nsec())
}

/// Everything below a folder, one line for each file.
fn picture(folder: &Path) -> Vec<String> {
    let mut all = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let about = fs::symlink_metadata(&path).unwrap();
        let body = if about.is_file() { fs::read(&path).unwrap() } else { Vec::new() };
        let (rights, owner, link) = (about.mode(), (about.uid(), about.gid()), fs::read_link(&path).ok());
        let file = (about.ino(), about.nlink(), about.mtime(), about.mtime_nsec());
        all.push(format!("{path:?} {rights:o} {owner:?} {link:?} {file:?} {body:?}"));
        if about.is_dir() {
            all.extend(picture(&path));
        }
    }
    all.sort();
    all
}

/// A program that is just being started holds everything for a moment that this one has open, also a lock. So no test may
/// start one while another test looks whether a lock is free again.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed_without_touching(case: &str, folder: &Folder, path: &Path, wanted: No) {
    let before = picture(&folder.path);
    assert_eq!(Keeper::open(path).err(), Some(wanted), "{case}: wrong error");
    assert_eq!(picture(&folder.path), before, "{case}: files changed");
}

#[test]
fn open_failures_leave_files_unchanged() {
    let f = Folder::new("missing-file");
    let p = f.path.join("text");
    write_file(&beside(&p, ".lock"), b"");
    failed_without_touching("missing file", &f, &p, No::NotThere);

    let f = Folder::new("missing-folder");
    failed_without_touching("missing folder", &f, &f.path.join("absent/text"), No::NotThere);

    let f = Folder::new("not-a-file");
    let p = f.path.join("text");
    make_directory(&p);
    write_file(&beside(&p, ".lock"), b"");
    failed_without_touching("not a file", &f, &p, No::NotAFile);

    let f = Folder::new("second-name");
    let p = f.path.join("text");
    write_file(&p, b"old");
    fs::hard_link(&p, f.path.join("alias")).unwrap();
    write_file(&beside(&p, ".lock"), b"");
    failed_without_touching("second name", &f, &p, No::SecondName);

    let f = Folder::new("open-file");
    let p = f.path.join("text");
    write_file(&p, b"old");
    write_file(&beside(&p, ".lock"), b"");
    fs::set_permissions(&p, fs::Permissions::from_mode(0o604)).unwrap();
    failed_without_touching("open file", &f, &p, No::OpenToOthers);

    for rights in [0o720, 0o702] {
        let f = Folder::new("open-folder");
        let d = make_directory(&f.path.join("folder"));
        let p = d.join("text");
        write_file(&p, b"old");
        write_file(&beside(&p, ".lock"), b"");
        fs::set_permissions(&d, fs::Permissions::from_mode(rights)).unwrap();
        failed_without_touching(&format!("open folder {rights:o}"), &f, &p, No::OpenToOthers);
    }

    let f = Folder::new("open-upper-folder");
    let upper = make_directory(&f.path.join("upper"));
    let d = make_directory(&upper.join("folder"));
    let p = d.join("text");
    write_file(&p, b"old");
    write_file(&beside(&p, ".lock"), b"");
    fs::set_permissions(&upper, fs::Permissions::from_mode(0o777)).unwrap();
    failed_without_touching("open upper folder", &f, &p, No::OpenToOthers);

    let f = Folder::new("too-large");
    let p = f.path.join("text");
    write_file(&p, &vec![b'x'; LIMIT + 1]);
    write_file(&beside(&p, ".lock"), b"");
    failed_without_touching("too large", &f, &p, No::TooLarge);

    let f = Folder::new("not-text");
    let p = f.path.join("text");
    write_file(&p, &[0xff, 0xfe]);
    write_file(&beside(&p, ".lock"), b"");
    failed_without_touching("not text", &f, &p, No::NotText);

    let f = Folder::new("held");
    let p = f.path.join("text");
    write_file(&p, b"old");
    let (first, _) = Keeper::open(&p).unwrap();
    failed_without_touching("held", &f, &p, No::Held);
    drop(first);

    let f = Folder::new("disk");
    let p = f.path.join("x".repeat(251));
    write_file(&p, b"old");
    failed_without_touching("disk", &f, &p, No::Disk);
}

#[test]
fn not_plain_paths_are_refused_without_touching_files() {
    let f = Folder::new("relative");
    failed_without_touching("relative", &f, Path::new("house-keep-relative-text"), No::NotPlain);

    for name in ["text.lock", "text.new"] {
        let f = Folder::new(name);
        write_file(&f.path.join(name), b"old");
        failed_without_touching(name, &f, &f.path.join(name), No::NotPlain);
    }

    let f = Folder::new("slash-at-the-end");
    let d = make_directory(&f.path.join("folder"));
    failed_without_touching("slash at the end", &f, &d.join(""), No::NotPlain);

    let f = Folder::new("dot");
    let p = f.path.join("text");
    write_file(&p, b"old");
    failed_without_touching("dot", &f, &f.path.join("./text"), No::NotPlain);

    let f = Folder::new("dot-dot");
    let p = f.path.join("text");
    write_file(&p, b"old");
    let child = make_directory(&f.path.join("child"));
    failed_without_touching("dot dot", &f, &child.join("../text"), No::NotPlain);

    let f = Folder::new("last-link");
    let real = f.path.join("real");
    let p = f.path.join("text");
    write_file(&real, b"old");
    symlink(&real, &p).unwrap();
    failed_without_touching("last link", &f, &p, No::NotPlain);

    let f = Folder::new("folder-link");
    let real = make_directory(&f.path.join("real"));
    write_file(&real.join("text"), b"old");
    let alias = f.path.join("alias");
    symlink(&real, &alias).unwrap();
    failed_without_touching("folder link", &f, &alias.join("text"), No::NotPlain);

    let f = Folder::new("upper-link");
    let real = make_directory(&f.path.join("real"));
    let one = make_directory(&real.join("one"));
    let two = make_directory(&one.join("two"));
    write_file(&two.join("text"), b"old");
    let alias = f.path.join("alias");
    symlink(&real, &alias).unwrap();
    failed_without_touching("upper link", &f, &alias.join("one/two/text"), No::NotPlain);
}

fn chown_nobody(path: &Path) {
    let status = Command::new("chown").arg("65534").arg(path).status().unwrap();
    assert!(status.success(), "chown failed for {path:?}");
}

#[test]
fn not_ours_matches_the_test_user() {
    let _alone = alone();
    let folder = Folder::new("not-ours");
    if fs::metadata("/proc/self").unwrap().uid() != 0 {
        assert_eq!(Keeper::open(Path::new("/etc/passwd")).err(), Some(No::NotOurs), "ordinary user: /etc/passwd");
        return;
    }

    let p = folder.path.join("text");
    write_file(&p, b"old");
    write_file(&beside(&p, ".lock"), b"");
    chown_nobody(&p);
    assert_eq!(Keeper::open(&p).err(), Some(No::NotOurs), "root: file");

    let d = make_directory(&folder.path.join("folder"));
    let p = d.join("text");
    write_file(&p, b"old");
    chown_nobody(&d);
    assert_eq!(Keeper::open(&p).err(), Some(No::NotOurs), "root: folder");

    let upper = make_directory(&folder.path.join("upper"));
    let p = make_directory(&upper.join("folder")).join("text");
    write_file(&p, b"old");
    chown_nobody(&upper);
    assert_eq!(Keeper::open(&p).err(), Some(No::NotOurs), "root: folder above");

    let p = folder.path.join("lock-owner");
    write_file(&p, b"old");
    let lock = beside(&p, ".lock");
    write_file(&lock, b"");
    chown_nobody(&lock);
    assert_eq!(Keeper::open(&p).err(), Some(No::NotOurs), "root: lock");
}

#[test]
fn lock_file_receives_file_checks_but_not_text_checks() {
    let f = Folder::new("lock-directory");
    let p = f.path.join("text");
    write_file(&p, b"old");
    make_directory(&beside(&p, ".lock"));
    failed_without_touching("lock directory", &f, &p, No::NotAFile);

    let f = Folder::new("lock-second-name");
    let p = f.path.join("text");
    let lock = beside(&p, ".lock");
    write_file(&p, b"old");
    write_file(&lock, b"");
    fs::hard_link(&lock, f.path.join("lock-alias")).unwrap();
    failed_without_touching("lock second name", &f, &p, No::SecondName);

    let f = Folder::new("lock-open");
    let p = f.path.join("text");
    let lock = beside(&p, ".lock");
    write_file(&p, b"old");
    write_file(&lock, b"");
    fs::set_permissions(&lock, fs::Permissions::from_mode(0o604)).unwrap();
    failed_without_touching("lock open", &f, &p, No::OpenToOthers);

    let f = Folder::new("lock-not-text");
    let p = f.path.join("text");
    write_file(&p, b"today");
    write_file(&beside(&p, ".lock"), &vec![0xff; LIMIT + 1]);
    let (keeper, text) = Keeper::open(&p).unwrap();
    assert_eq!(text, "today", "lock contents must not be inspected");
    drop(keeper);
}

#[test]
fn public_values_debug_and_display() {
    fn traits<T: Clone + Copy + PartialEq + Eq + std::fmt::Debug>() {}
    traits::<No>();
    for no in [
        No::NotThere,
        No::NotPlain,
        No::NotAFile,
        No::SecondName,
        No::NotOurs,
        No::OpenToOthers,
        No::TooLarge,
        No::NotText,
        No::Held,
        No::Disk,
    ] {
        assert!(!no.to_string().trim().is_empty(), "{no:?}: empty Display");
    }

    let folder = Folder::new("api");
    let path = folder.path.join("text");
    write_file(&path, b"today");
    let (mut keeper, text) = Keeper::open(&path).unwrap();
    assert_eq!(text, "today");
    assert_eq!(format!("{keeper:?}"), "Keeper { .. }");
    keeper.keep("tomorrow").unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), "tomorrow");
}

fn wait_ready(case: &str, ready: &Path, child: &mut Child) {
    for _ in 0..500 {
        if ready.exists() {
            return;
        }
        if let Some(status) = child.try_wait().unwrap() {
            panic!("{case}: child exited early: {status}");
        }
        thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
    panic!("{case}: child did not become ready");
}

#[test]
fn lock_is_held_until_keeper_or_process_ends() {
    if env::var_os("HOUSE_KEEP_LOCK_CHILD").is_some() {
        let path = PathBuf::from(env::var_os("HOUSE_KEEP_LOCK_PATH").unwrap());
        let ready = PathBuf::from(env::var_os("HOUSE_KEEP_LOCK_READY").unwrap());
        let (_keeper, _) = Keeper::open(&path).unwrap();
        write_file(&ready, b"ready");
        loop {
            thread::sleep(Duration::from_secs(60));
        }
    }

    let _alone = alone();
    let folder = Folder::new("locking");
    let path = folder.path.join("text");
    let lock = beside(&path, ".lock");
    write_file(&path, b"old");
    let (first, _) = Keeper::open(&path).unwrap();
    assert_eq!(Keeper::open(&path).err(), Some(No::Held), "same process");
    drop(first);
    assert!(lock.exists(), "lock file was deleted with Keeper");
    let (again, _) = Keeper::open(&path).unwrap();
    drop(again);

    let ready = folder.path.join("ready");
    let mut child = Command::new(env::current_exe().unwrap())
        .args([LOCK_TEST, "--exact", "--nocapture"])
        .env("HOUSE_KEEP_LOCK_CHILD", "1")
        .env("HOUSE_KEEP_LOCK_PATH", &path)
        .env("HOUSE_KEEP_LOCK_READY", &ready)
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    wait_ready("other process", &ready, &mut child);
    let held = Keeper::open(&path).err();
    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert_eq!(held, Some(No::Held), "other live process");
    assert!(status.code().is_none(), "lock child was not killed");
    assert!(lock.exists(), "lock file was deleted with process");

    let (keeper, text) = Keeper::open(&path).unwrap();
    assert_eq!(text, "old", "lock was not released by process death");
    drop(keeper);
    assert!(lock.exists());
}

fn crash_text(number: u64) -> String {
    let mut text = format!("{number:020}:");
    text.push_str(&"x".repeat(LIMIT - text.len()));
    text
}

#[test]
fn crashes_leave_a_whole_new_enough_text() {
    if env::var_os("HOUSE_KEEP_CRASH_CHILD").is_some() {
        let path = PathBuf::from(env::var_os("HOUSE_KEEP_CRASH_PATH").unwrap());
        let ready = PathBuf::from(env::var_os("HOUSE_KEEP_CRASH_READY").unwrap());
        let (mut keeper, text) = Keeper::open(&path).unwrap();
        assert_eq!(text, crash_text(0));
        write_file(&ready, b"ready");
        let stdout = std::io::stdout();
        let mut number = 0_u64;
        loop {
            number += 1;
            keeper.keep(&crash_text(number)).unwrap();
            let mut out = stdout.lock();
            writeln!(out, "KEPT:{number:020}").unwrap();
            out.flush().unwrap();
        }
    }

    let _alone = alone();
    let folder = Folder::new("crashes");
    let executable = env::current_exe().unwrap();
    let mut chance = 0x9e37_79b9_7f4a_7c15_u64;
    for round in 0..200 {
        let case = format!("crash {round}");
        let data = make_directory(&folder.path.join(format!("data-{round}")));
        let path = data.join("text");
        let ready = folder.path.join(format!("ready-{round}"));
        write_file(&path, crash_text(0).as_bytes());
        let mut child = Command::new(&executable)
            .args([CRASH_TEST, "--exact", "--nocapture"])
            .env("HOUSE_KEEP_CRASH_CHILD", "1")
            .env("HOUSE_KEEP_CRASH_PATH", &path)
            .env("HOUSE_KEEP_CRASH_READY", &ready)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let output = child.stdout.take().unwrap();
        let reader = thread::spawn(move || {
            let mut last = 0_u64;
            for line in BufReader::new(output).lines() {
                let line = line.unwrap();
                if let Some(digits) = line.strip_prefix("KEPT:").filter(|digits| digits.len() == 20) {
                    last = last.max(digits.parse::<u64>().unwrap());
                }
            }
            last
        });
        wait_ready(&case, &ready, &mut child);
        chance ^= chance << 13;
        chance ^= chance >> 7;
        chance ^= chance << 17;
        thread::sleep(Duration::from_micros(chance % 6_000));
        child.kill().unwrap();
        let status = child.wait().unwrap();
        let last = reader.join().unwrap();
        assert!(status.code().is_none(), "{case}: child exited by itself");

        let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{case}: not whole UTF-8: {error}"));
        assert_eq!(text.len(), LIMIT, "{case}: wrong length");
        let number =
            text.get(..20).and_then(|head| head.parse::<u64>().ok()).unwrap_or_else(|| panic!("{case}: unknown text"));
        assert!(text == crash_text(number), "{case}: partial text");
        assert!(number == last || number == last + 1, "{case}: file has {number}, last acknowledged {last}");
    }
}

#[test]
fn rights_are_600_with_umask_zero() {
    if env::var_os("HOUSE_KEEP_UMASK_CHILD").is_some() {
        let root = PathBuf::from(env::var_os("HOUSE_KEEP_UMASK_ROOT").unwrap());
        let path = root.join("text");
        write_file(&path, b"old");
        let (mut keeper, _) = Keeper::open(&path).unwrap();
        assert_eq!(mode(&beside(&path, ".lock")), 0o600, "umask: lock");
        keeper.keep("new").unwrap();
        assert_eq!(mode(&path), 0o600, "umask: new file");
        return;
    }

    let _alone = alone();
    let folder = Folder::new("umask");
    let status = Command::new("sh")
        .arg("-c")
        .arg(format!("umask 0; exec \"$1\" {UMASK_TEST} --exact --nocapture"))
        .arg("sh")
        .arg(env::current_exe().unwrap())
        .env("HOUSE_KEEP_UMASK_CHILD", "1")
        .env("HOUSE_KEEP_UMASK_ROOT", &folder.path)
        .status()
        .unwrap();
    assert!(status.success(), "umask: child failed");
    assert_eq!(mode(&folder.path.join("text")), 0o600, "umask: final file");
    assert_eq!(mode(&beside(&folder.path.join("text"), ".lock")), 0o600, "umask: final lock");
}

#[test]
fn stale_new_file_forms_cannot_change_anything_outside() {
    for case in ["directory", "file link", "dangling link", "ordinary file"] {
        let folder = Folder::new(case);
        let path = folder.path.join("text");
        let new = beside(&path, ".new");
        let outside = folder.path.join("outside");
        write_file(&path, b"old");
        write_file(&outside, b"do not change");
        let (mut keeper, _) = Keeper::open(&path).unwrap();
        match case {
            "directory" => {
                make_directory(&new);
            }
            "file link" => symlink(&outside, &new).unwrap(),
            "dangling link" => symlink(folder.path.join("absent"), &new).unwrap(),
            "ordinary file" => write_file(&new, b"stale"),
            _ => unreachable!(),
        }
        let before = (identity(&outside), mode(&outside), fs::read(&outside).unwrap());
        let outcome = keeper.keep("fresh");
        match outcome {
            Ok(()) => {
                assert_eq!(fs::read_to_string(&path).unwrap(), "fresh", "{case}");
                assert!(fs::symlink_metadata(&new).is_err(), "{case}: .new remains");
            }
            Err(No::Disk) => {}
            Err(other) => panic!("{case}: unexpected error {other:?}"),
        }
        let after = (identity(&outside), mode(&outside), fs::read(&outside).unwrap());
        assert_eq!(after, before, "{case}: outside file changed");
    }
}

#[test]
fn folder_can_move_away_and_back() {
    let folder = Folder::new("moved-folder");
    let home = make_directory(&folder.path.join("home"));
    let away = folder.path.join("away");
    let path = home.join("text");
    write_file(&path, b"old");
    let (mut keeper, _) = Keeper::open(&path).unwrap();
    fs::rename(&home, &away).unwrap();
    assert_eq!(keeper.keep("new"), Err(No::Disk), "moved away");
    assert_eq!(fs::read_to_string(away.join("text")).unwrap(), "old");
    fs::rename(&away, &home).unwrap();
    keeper.keep("new").expect("same text after Disk must be written");
    assert_eq!(fs::read_to_string(path).unwrap(), "new");
}

#[test]
fn text_sizes_and_contents() {
    let _alone = alone();
    let folder = Folder::new("texts");
    let path = folder.path.join("text");
    write_file(&path, b"start");
    let (mut keeper, _) = Keeper::open(&path).unwrap();
    keeper.keep("").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"", "empty");
    keeper.keep("😀").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "😀", "four-byte sign");

    let at_limit = "x".repeat(LIMIT);
    keeper.keep(&at_limit).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), at_limit, "at limit");
    write_file(&beside(&path, ".new"), b"untouched");
    let before = picture(&folder.path);
    assert_eq!(keeper.keep(&"x".repeat(LIMIT + 1)), Err(No::TooLarge));
    assert_eq!(picture(&folder.path), before, "oversize touched something");
    drop(keeper);
    let (_keeper, text) = Keeper::open(&path).unwrap();
    assert_eq!(text, at_limit, "open at limit");
}

fn set_old_time(path: &Path) {
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_times(fs::FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(10))).unwrap();
}

#[test]
fn same_text_does_not_rewrite_the_file() {
    let folder = Folder::new("same-text");
    let path = folder.path.join("text");
    write_file(&path, b"same");
    set_old_time(&path);
    let (mut keeper, _) = Keeper::open(&path).unwrap();
    let before = identity(&path);
    keeper.keep("same").unwrap();
    assert_eq!(identity(&path), before, "text read by open was rewritten");

    keeper.keep("different").unwrap();
    set_old_time(&path);
    let before = identity(&path);
    keeper.keep("different").unwrap();
    assert_eq!(identity(&path), before, "acknowledged text was rewritten");
}

#[test]
fn over_holds_the_lock_and_writes_whatever_stands_there_only_where_nobody_else_can_write() {
    let _alone = alone();
    let folder = Folder::new("over");
    let (path, other_name) = (folder.path.join("text"), folder.path.join("other-name"));
    let write = |way: &Path, text: &str| {
        let mut keeper = Keeper::over(way)?;
        keeper.keep(text)
    };
    assert_eq!(write(&path, "first"), Ok(()));
    // Now something is there that nobody could open.
    fs::write(&path, [0xff]).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    fs::hard_link(&path, &other_name).unwrap();
    assert_eq!(Keeper::open(&path).err(), Some(No::SecondName));
    assert_eq!(write(&path, "second"), Ok(()));
    let about = fs::symlink_metadata(&path).unwrap();
    assert_eq!((about.mode() & 0o777, about.nlink()), (0o600, 1), "ours only");
    assert_eq!((fs::read(&path).unwrap(), fs::read(&other_name).unwrap()), (b"second".to_vec(), vec![0xff]));
    let (keeper, text) = Keeper::open(&path).expect("the lock is free again");
    assert_eq!(text, "second");
    assert_eq!(Keeper::over(&path).err(), Some(No::Held), "while somebody keeps it");
    drop(keeper);
    type Make = fn(&Path);
    let others: [(&str, Make, No); 3] = [
        ("a folder", |way| fs::create_dir(way).unwrap(), No::NotAFile),
        ("a link to nothing", |way| symlink("nothing", way).unwrap(), No::NotPlain),
        ("a link to a file", |way| symlink("text", way).unwrap(), No::NotPlain),
    ];
    for (number, (case, make, wanted)) in others.into_iter().enumerate() {
        let way = folder.path.join(format!("other-{number}"));
        make(&way);
        assert_eq!(Keeper::over(&way).err(), Some(wanted), "{case}");
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), "second", "nothing is written through a link");
    assert_eq!(Keeper::over(&folder.path.join("no-folder/text")).err(), Some(No::NotThere));
    assert_eq!(Keeper::over(&folder.path.join("text.new")).err(), Some(No::NotPlain));
    assert_eq!(write(&folder.path.join("large"), &"x".repeat(LIMIT + 1)), Err(No::TooLarge));
    assert!(!folder.path.join("large").exists());
    fs::set_permissions(&folder.path, fs::Permissions::from_mode(0o770)).unwrap();
    assert_eq!(Keeper::over(&folder.path.join("open")).err(), Some(No::OpenToOthers));
    fs::set_permissions(&folder.path, fs::Permissions::from_mode(0o700)).unwrap();
}
