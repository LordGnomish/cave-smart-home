//! One text in one file, whole at every moment: a new file is renamed into place.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File, Metadata, OpenOptions, TryLockError};
use std::io::{Error, ErrorKind, Read, Write, read_to_string};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// More bytes than this are too large, in the file and in a new text.
pub const LIMIT: u64 = 1_048_576;
/// What stands behind the name of the lock file, and of the new file.
const LOCK: &str = ".lock";
const NEW: &str = ".new";
/// Rights of the lock file and of every new file, from the first moment.
const OURS_ONLY: u32 = 0o600;
// Linux flags: the folder itself, never a link, never a pipe that waits. Other machines have other numbers for them.
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
compile_error!("the numbers of these flags are those of Linux on x86_64");
const O_DIRECTORY: i32 = 0o200_000;
const O_NOFOLLOW: i32 = 0o400_000;
const O_NONBLOCK: i32 = 0o4_000;
// What Linux says when the last part of a way is a link and O_NOFOLLOW is set.
const ELOOP: i32 = 40;

/// Why the keeper says no.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum No {
    NotThere,
    NotPlain,
    NotAFile,
    SecondName,
    NotOurs,
    OpenToOthers,
    TooLarge,
    NotText,
    Held,
    Disk,
}

impl fmt::Display for No {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            No::NotThere => "The folder or the file is not there.",
            No::NotPlain => "The way to the file is not plain.",
            No::NotAFile => "It is no ordinary file.",
            No::SecondName => "It has a second name.",
            No::NotOurs => "It does not belong to us.",
            No::OpenToOthers => "Others may read, write or start it.",
            No::TooLarge => "It is too large.",
            No::NotText => "It is no UTF-8 text.",
            No::Held => "Another keeper holds the lock.",
            No::Disk => "The disk refused it.",
        })
    }
}

/// The right to keep one text in one file.
pub struct Keeper {
    way: PathBuf,
    /// The folder itself. Everything goes through it, so nothing is ever written into another folder that somebody has
    /// put in its place, out of a backup for example.
    folder: Folder,
    name: OsString,
    /// It holds the lock until this keeper is gone. A program that this one is just starting would hold it for a moment
    /// too, but the house starts none.
    lock: File,
    kept: Option<String>,
}

impl fmt::Debug for Keeper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Keeper { .. }")
    }
}

impl Keeper {
    /// Gives the right to keep the file, and the text of today.
    pub fn open(path: &Path) -> Result<(Keeper, String), No> {
        plain(path)?;
        what_is_there(path)?.ok_or(No::NotThere)?;
        let (mut keeper, ours) = Keeper::of(path)?;
        let text = read_today(&keeper.folder.file(&keeper.name, ""), ours)?;
        keeper.kept = Some(text.clone());
        Ok((keeper, text))
    }

    /// Puts a first text into a file that nobody keeps, whatever stood there before. It comes back when the file and its
    /// folder are on the disk.
    pub fn puts(path: &Path, text: &str) -> Result<(), No> {
        let (mut keeper, _) = Keeper::of(path)?;
        if what_is_there(path)?.is_some_and(|about| !about.is_file()) {
            return Err(No::NotAFile);
        }
        keeper.keep(text)
    }

    /// The right to keep a file here, before anybody has looked at the file itself, and the number of our user.
    fn of(path: &Path) -> Result<(Keeper, u32), No> {
        let (way, name) = plain(path)?;
        let ours = fs::metadata("/proc/self").map_err(|_| No::Disk)?.uid();
        let way = PathBuf::from(way);
        let folder = Folder::open(&way)?;
        folder.is_ours(&way, ours)?;
        let lock = take_lock(&folder.file(name, LOCK), ours)?;
        Ok((Keeper { way, folder, name: name.to_os_string(), lock, kept: None }, ours))
    }

    /// Keeps another text in the place of the old one.
    pub fn keep(&mut self, text: &str) -> Result<(), No> {
        // After a no nobody knows what stands in the file. So nothing counts as kept until the next yes.
        let kept = self.kept.take();
        if text.len() as u64 > LIMIT {
            return Err(No::TooLarge);
        }
        self.is_in_its_place()?;
        if kept.as_deref() != Some(text) {
            self.put(text)?;
            // A yes means that the text stands where the way leads, also when the folder was moved in this very moment.
            self.is_in_its_place()?;
        }
        self.kept = Some(text.to_owned());
        Ok(())
    }

    /// The way still leads to the folder of this keeper, and the lock file in it is still the one that he holds.
    fn is_in_its_place(&self) -> Result<(), No> {
        let lock = self.lock.metadata().map_err(|_| No::Disk)?;
        let there = fs::symlink_metadata(self.folder.file(&self.name, LOCK)).map_err(|_| No::Disk)?;
        if self.folder.is_at(&self.way) && same_file(&there, &lock) { Ok(()) } else { Err(No::Disk) }
    }

    /// Writes the text into a new file beside the old one and renames it in.
    fn put(&self, text: &str) -> Result<(), No> {
        let fresh = self.folder.file(&self.name, NEW);
        let mut file = fresh_file(&fresh)?;
        let written = file
            .write_all(text.as_bytes())
            .and_then(|()| file.sync_all())
            .and_then(|()| fs::rename(&fresh, self.folder.file(&self.name, "")));
        if written.is_err() {
            let _ = fs::remove_file(&fresh);
            return Err(No::Disk);
        }
        self.folder.0.sync_all().map_err(|_| No::Disk)
    }
}

/// An open folder. It stays the same one, wherever somebody moves it.
struct Folder(File);

impl Folder {
    fn open(way: &Path) -> Result<Self, No> {
        let flags = O_DIRECTORY | O_NOFOLLOW | O_NONBLOCK;
        let folder = Self(File::options().read(true).custom_flags(flags).open(way).map_err(refused)?);
        if folder.is_at(way) { Ok(folder) } else { Err(No::NotPlain) }
    }

    fn is_at(&self, way: &Path) -> bool {
        matches!((fs::symlink_metadata(way), self.0.metadata()), (Ok(there), Ok(held)) if same_file(&there, &held))
    }

    /// The folder belongs to us and is closed to others. Each one above it belongs to us or to root, and lets nobody
    /// else write, or it has the sticky bit as `/tmp` has it: then nobody can take away what is not his.
    fn is_ours(&self, way: &Path, ours: u32) -> Result<(), No> {
        let own = self.0.metadata().map_err(|_| No::Disk)?;
        let above: Result<Vec<Metadata>, Error> = way.ancestors().skip(1).map(fs::metadata).collect();
        let above = above.map_err(|_| No::Disk)?;
        if own.uid() != ours || above.iter().any(|one| one.uid() != ours && one.uid() != 0) {
            return Err(No::NotOurs);
        }
        let is_open = |one: &Metadata| one.mode() & 0o022 != 0;
        if is_open(&own) || above.iter().any(|one| is_open(one) && one.mode() & 0o1000 == 0) {
            return Err(No::OpenToOthers);
        }
        Ok(())
    }

    /// The way to a file of this folder, through the open folder itself.
    fn file(&self, name: &OsStr, end: &str) -> PathBuf {
        let mut name = name.to_os_string();
        name.push(end);
        PathBuf::from(format!("/proc/self/fd/{}", self.0.as_raw_fd())).join(name)
    }
}

/// The way is plain: the path begins at the top, and the folder stands as written. Gives the folder and the name.
fn plain(path: &Path) -> Result<(&OsStr, &OsStr), No> {
    let bytes = path.as_os_str().as_bytes();
    let cut = bytes.iter().rposition(|b| *b == b'/').ok_or(No::NotPlain)?;
    let folder = OsStr::from_bytes(&bytes[..cut.max(1)]);
    let name = OsStr::from_bytes(&bytes[cut + 1..]);
    // The files beside it have these names, and one keeper must not take the file of another for his own.
    if name.is_empty() || [LOCK, NEW].iter().any(|end| name.as_bytes().ends_with(end.as_bytes())) {
        return Err(No::NotPlain);
    }
    let canonical = fs::canonicalize(folder).map_err(refused)?;
    // This also refuses a way that does not begin at the top.
    if canonical.as_os_str() != folder {
        return Err(No::NotPlain);
    }
    Ok((folder, name))
}

/// What has this name, or nothing. A link is never right.
fn what_is_there(path: &Path) -> Result<Option<Metadata>, No> {
    match fs::symlink_metadata(path) {
        Ok(about) if about.file_type().is_symlink() => Err(No::NotPlain),
        Ok(about) => Ok(Some(about)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(refused(error)),
    }
}

/// Makes the lock file if it is not there, takes its lock, and looks again
/// whether the path still leads to this lock file.
fn take_lock(lock_file: &Path, ours: u32) -> Result<File, No> {
    for _ in 0..32 {
        let lock = open_lock(lock_file)?;
        if let Err(e) = lock.try_lock() {
            return Err(if matches!(e, TryLockError::WouldBlock) { No::Held } else { No::Disk });
        }
        let about = lock.metadata().map_err(|_| No::Disk)?;
        let leads = fs::symlink_metadata(lock_file).is_ok_and(|m| same_file(&m, &about));
        if !leads {
            continue;
        }
        plain_file(&about, ours)?;
        return Ok(lock);
    }
    Err(No::Disk)
}

/// Makes the lock file with the rights 600 if it is not there, else opens it.
fn open_lock(path: &Path) -> Result<File, No> {
    match OpenOptions::new().write(true).create_new(true).mode(OURS_ONLY).open(path) {
        Ok(lock) => Ok(lock),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => open_read(path),
        Err(e) => Err(refused(e)),
    }
}

/// Opens for reading only, never following a link at the last part.
fn open_read(path: &Path) -> Result<File, No> {
    File::options().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK).open(path).map_err(refused)
}

/// Opens the file only now and reads the text of today.
fn read_today(path: &Path, ours: u32) -> Result<String, No> {
    let looked = fs::symlink_metadata(path).map_err(refused)?;
    plain_file(&looked, ours)?;
    let file = open_read(path)?;
    let held = file.metadata().map_err(|_| No::Disk)?;
    if !same_file(&looked, &held) {
        return Err(No::NotPlain);
    }
    // One byte more than the limit is enough to know, also when the file grows while it is read.
    match read_to_string(file.take(LIMIT + 1)) {
        Ok(text) if text.len() as u64 > LIMIT => Err(No::TooLarge),
        Ok(text) => Ok(text),
        Err(e) if e.kind() == ErrorKind::InvalidData => Err(No::NotText),
        Err(_) => Err(No::Disk),
    }
}

/// An ordinary file with one name, ours, and closed to others.
fn plain_file(about: &Metadata, ours: u32) -> Result<(), No> {
    if !about.is_file() {
        return Err(No::NotAFile);
    }
    if about.nlink() != 1 {
        return Err(No::SecondName);
    }
    if about.uid() != ours {
        return Err(No::NotOurs);
    }
    if about.mode() & 0o077 != 0 {
        return Err(No::OpenToOthers);
    }
    Ok(())
}

/// One file seen by the path and by the open file: same device and number.
fn same_file(looked: &Metadata, held: &Metadata) -> bool {
    looked.dev() == held.dev() && looked.ino() == held.ino()
}

/// Takes away a .new from an earlier crash, also a link, and makes the new file.
fn fresh_file(path: &Path) -> Result<File, No> {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
        Err(_) => return Err(No::Disk),
    }
    OpenOptions::new().write(true).create_new(true).mode(OURS_ONLY).open(path).map_err(|_| No::Disk)
}

/// What the system refuses on a way that is walked here.
fn refused(e: Error) -> No {
    match e.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => No::NotThere,
        _ if e.raw_os_error() == Some(ELOOP) => No::NotPlain,
        _ => No::Disk,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    /// A folder that goes away with the test.
    struct Own(PathBuf);

    impl Drop for Own {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl std::ops::Deref for Own {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    fn setup(tag: &str, content: &str) -> (Own, PathBuf) {
        let dir = std::env::temp_dir().join(format!("keep-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, PermissionsExt::from_mode(0o700)).unwrap();
        let file = dir.join("text");
        fs::write(&file, content).unwrap();
        fs::set_permissions(&file, PermissionsExt::from_mode(0o600)).unwrap();
        (Own(dir), file)
    }

    #[test]
    fn a_new_from_a_crash_is_taken_away_and_a_link_is_not_written_through() {
        let (dir, file) = setup("new", "old");
        let (mut keeper, _) = Keeper::open(&file).unwrap();
        fs::write(dir.join("text.new"), "from a crash").unwrap();
        keeper.keep("first").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "first");
        let victim = dir.join("victim");
        fs::write(&victim, "stays").unwrap();
        std::os::unix::fs::symlink("victim", dir.join("text.new")).unwrap();
        keeper.keep("second").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "second");
        assert_eq!(fs::read_to_string(&victim).unwrap(), "stays");
    }

    /// Somebody moves the folder away and puts another one in its place. `put` alone shows what would happen if he did it
    /// right after the keeper has looked.
    #[test]
    fn another_folder_in_its_place_is_never_written() {
        let (home, _) = setup("another", "");
        let (dir, file) = (home.join("book"), home.join("book/text"));
        let make = |text| {
            fs::create_dir(&dir).unwrap();
            fs::write(&file, text).unwrap();
            fs::set_permissions(&dir, PermissionsExt::from_mode(0o700)).unwrap();
            fs::set_permissions(&file, PermissionsExt::from_mode(0o600)).unwrap();
        };
        make("old");
        let (mut first, _) = Keeper::open(&file).unwrap();
        fs::rename(&dir, home.join("away")).unwrap();
        assert_eq!(first.keep("new"), Err(No::Disk), "no folder is there");
        make("out of a backup");
        let (mut second, _) = Keeper::open(&file).unwrap();
        for text in ["new", "old"] {
            assert_eq!(first.keep(text), Err(No::Disk), "another folder is there");
        }
        first.put("too late").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "out of a backup");
        assert_eq!(fs::read_to_string(home.join("away/text")).unwrap(), "too late");
        second.keep("of the second").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "of the second");
    }

    /// Somebody writes into the file while the keeper can not. The old text is written again then, although it was kept.
    #[test]
    fn after_a_no_nothing_counts_as_kept() {
        for case in ["a folder in the way", "the folder away", "too large"] {
            let (dir, file) = setup("unsure", "old");
            let (mut keeper, _) = Keeper::open(&file).unwrap();
            let (new, away) = (dir.join("text.new"), dir.with_extension("away"));
            match case {
                "a folder in the way" => fs::create_dir(&new).unwrap(),
                "the folder away" => fs::rename(&*dir, &away).unwrap(),
                _ => {}
            }
            let text = if case == "too large" { "x".repeat(LIMIT as usize + 1) } else { "old and new".to_owned() };
            assert!(keeper.keep(&text).is_err(), "{case}");
            match case {
                "a folder in the way" => fs::remove_dir(&new).unwrap(),
                "the folder away" => fs::rename(&away, &*dir).unwrap(),
                _ => {}
            }
            fs::write(&file, "somebody else").unwrap();
            keeper.keep("old").unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), "old", "{case}");
        }
    }

    #[test]
    fn a_file_or_its_lock_that_others_may_touch_is_refused() {
        for name in ["text", "text.lock"] {
            for rights in [0o640, 0o620, 0o610, 0o604, 0o602, 0o601] {
                let (dir, file) = setup("rights", "old");
                fs::write(dir.join("text.lock"), "").unwrap();
                fs::set_permissions(dir.join("text.lock"), PermissionsExt::from_mode(0o600)).unwrap();
                fs::set_permissions(dir.join(name), PermissionsExt::from_mode(rights)).unwrap();
                assert_eq!(Keeper::open(&file).err(), Some(No::OpenToOthers), "{name} {rights:o}");
            }
        }
    }

    #[test]
    fn a_lock_that_is_a_link_or_a_pipe_is_refused_at_once() {
        let (dir, file) = setup("odd-lock", "old");
        std::os::unix::fs::symlink("text", dir.join("text.lock")).unwrap();
        assert_eq!(Keeper::open(&file).err(), Some(No::NotPlain));
        fs::remove_file(dir.join("text.lock")).unwrap();
        let made = std::process::Command::new("mkfifo").args(["-m", "600"]).arg(dir.join("text.lock")).status();
        assert!(made.unwrap().success());
        assert_eq!(Keeper::open(&file).err(), Some(No::NotAFile));
        assert_eq!(Keeper::open(&file.join("text")).err(), Some(No::NotThere), "a file in the place of the folder");
    }

    #[test]
    fn whoever_has_lost_his_lock_writes_nothing() {
        let (dir, file) = setup("lost-lock", "old");
        let (mut keeper, _) = Keeper::open(&file).unwrap();
        fs::remove_file(dir.join("text.lock")).unwrap();
        assert_eq!(keeper.keep("new"), Err(No::Disk), "nobody has it");
        let (_other, _) = Keeper::open(&file).unwrap();
        assert_eq!(keeper.keep("new"), Err(No::Disk), "another keeper has it");
        assert_eq!(fs::read_to_string(&file).unwrap(), "old");
    }

    #[test]
    fn a_new_file_that_finds_no_place_is_taken_away() {
        let (dir, file) = setup("no-place", "old");
        let (mut keeper, _) = Keeper::open(&file).unwrap();
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert_eq!(keeper.keep("new"), Err(No::Disk));
        assert!(!dir.join("text.new").exists());
    }

    #[test]
    fn every_no_has_a_sentence_and_none_of_them_holds_the_text() {
        let (_dir, file) = setup("words", "a secret text 4321");
        let (_, text) = Keeper::open(&file).unwrap();
        let all = [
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
        ];
        for one in all {
            let sentence = one.to_string();
            assert!(!sentence.is_empty());
            assert!(!sentence.contains("secret") && !sentence.contains(&text));
        }
    }
}
