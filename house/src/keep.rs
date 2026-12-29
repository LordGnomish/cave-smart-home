//! One text in one file, whole at every moment: a new file is renamed into place.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File, Metadata, OpenOptions, TryLockError};
use std::io::{Error, ErrorKind, Read, Write, read_to_string};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// More bytes than this are too large, in the file and in a new text.
const LIMIT: u64 = 262_144;
/// What stands behind the name of the lock file, and of the new file.
const LOCK: &str = ".lock";
const NEW: &str = ".new";
/// Rights of the lock file and of every new file, from the first moment.
const OURS_ONLY: u32 = 0o600;
// Linux flags: the folder itself, never a link, never a pipe that waits.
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
    file: PathBuf,
    fresh: PathBuf,
    folder: PathBuf,
    lock_file: PathBuf,
    lock: File, // it holds the lock until this keeper is gone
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
        let (folder, name) = plain(path)?;
        let ours = fs::metadata("/proc/self").map_err(|_| No::Disk)?.uid();
        let folder = PathBuf::from(folder);
        checked_folder(&folder, ours)?;
        let lock_file = folder.join(with(name, LOCK));
        let lock = take_lock(&lock_file, ours)?;
        let text = read_today(path, ours)?;
        let keeper = Keeper {
            file: path.to_path_buf(),
            fresh: folder.join(with(name, NEW)),
            folder,
            lock_file,
            lock,
            kept: Some(text.clone()),
        };
        Ok((keeper, text))
    }

    /// Keeps another text in the place of the old one.
    pub fn keep(&mut self, text: &str) -> Result<(), No> {
        let answer = self.store(text);
        if answer.is_err() {
            self.kept = None;
        }
        answer
    }

    /// Writes the text into a new file beside the old one and renames it in.
    fn store(&mut self, text: &str) -> Result<(), No> {
        if text.len() as u64 > LIMIT {
            return Err(No::TooLarge);
        }
        self.look_at_the_lock()?;
        if self.kept.as_deref() == Some(text) {
            return Ok(());
        }
        let mut fresh = fresh_file(&self.fresh)?;
        let answer = fresh
            .write_all(text.as_bytes())
            .and_then(|()| fresh.sync_all())
            .and_then(|()| fs::rename(&self.fresh, &self.file))
            .map_err(|_| No::Disk)
            .and_then(|()| sync_folder(&self.folder));
        if let Err(no) = answer {
            let _ = fs::remove_file(&self.fresh);
            return Err(no);
        }
        self.kept = Some(text.to_owned());
        Ok(())
    }

    /// The lock beside the file is still the one that this keeper holds. It is not when somebody has put another folder
    /// in the place of this one, out of a backup for example. Then nothing is written there any more.
    fn look_at_the_lock(&self) -> Result<(), No> {
        let there = fs::symlink_metadata(&self.lock_file).map_err(|_| No::Disk)?;
        let held = self.lock.metadata().map_err(|_| No::Disk)?;
        if same_file(&there, &held) { Ok(()) } else { Err(No::Held) }
    }
}

fn with(name: &OsStr, end: &str) -> OsString {
    let mut name = name.to_os_string();
    name.push(end);
    name
}

/// The way is plain: the path begins at the top, the folder stands as written,
/// and the last part is no link. Gives the folder and the name.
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
    match fs::symlink_metadata(path) {
        Ok(about) if about.file_type().is_symlink() => Err(No::NotPlain),
        Ok(_) => Ok((folder, name)),
        Err(e) => Err(refused(e)),
    }
}

/// The folder belongs to us and is closed to others. Each one above it belongs to us or to root, and lets nobody else
/// write, or it has the sticky bit as `/tmp` has it: then nobody can take away what is not his.
fn checked_folder(folder: &Path, ours: u32) -> Result<(), No> {
    let all: Result<Vec<Metadata>, Error> = folder.ancestors().map(fs::metadata).collect();
    let all = all.map_err(|_| No::Disk)?;
    let (own, above) = all.split_first().ok_or(No::Disk)?;
    if own.uid() != ours || above.iter().any(|one| one.uid() != ours && one.uid() != 0) {
        return Err(No::NotOurs);
    }
    let is_open = |one: &Metadata| one.mode() & 0o022 != 0;
    if is_open(own) || above.iter().any(|one| is_open(one) && one.mode() & 0o1000 == 0) {
        return Err(No::OpenToOthers);
    }
    Ok(())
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
    let made = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(OURS_ONLY)
        .custom_flags(O_NOFOLLOW | O_NONBLOCK)
        .open(path);
    match made {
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

/// Brings the folder to the disk through the opened folder.
fn sync_folder(folder: &Path) -> Result<(), No> {
    let dir = File::options()
        .read(true)
        .custom_flags(O_DIRECTORY | O_NOFOLLOW | O_NONBLOCK)
        .open(folder)
        .map_err(|_| No::Disk)?;
    dir.sync_all().map_err(|_| No::Disk)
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
    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl std::ops::Deref for Folder {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    fn setup(tag: &str, content: &str) -> (Folder, PathBuf) {
        let dir = std::env::temp_dir().join(format!("keep-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, PermissionsExt::from_mode(0o700)).unwrap();
        let file = dir.join("text");
        fs::write(&file, content).unwrap();
        fs::set_permissions(&file, PermissionsExt::from_mode(0o600)).unwrap();
        (Folder(dir), file)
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

    #[test]
    fn another_folder_in_its_place_is_never_written() {
        let (dir, file) = setup("another", "old");
        let (mut first, _) = Keeper::open(&file).unwrap();
        fs::remove_dir_all(&*dir).unwrap();
        assert_eq!(first.keep("new"), Err(No::Disk));
        let (_again, file) = setup("another", "out of a backup");
        assert_eq!(first.keep("new"), Err(No::Disk), "nobody holds the new folder");
        let (mut second, text) = Keeper::open(&file).unwrap();
        assert_eq!(text, "out of a backup");
        for text in ["new", "old"] {
            assert_eq!(first.keep(text), Err(No::Held), "a second keeper holds it");
        }
        second.keep("of the second").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "of the second");
    }

    /// The new file is in its place, but the folder could not be brought to the disk. Root can do that always, so only
    /// an ordinary user sees the no.
    #[test]
    fn what_is_not_on_the_disk_for_sure_is_written_again() {
        let (dir, file) = setup("unsure", "old");
        let (mut keeper, _) = Keeper::open(&file).unwrap();
        fs::set_permissions(&*dir, PermissionsExt::from_mode(0o300)).unwrap();
        let answer = keeper.keep("new");
        fs::set_permissions(&*dir, PermissionsExt::from_mode(0o700)).unwrap();
        let is_root = fs::metadata("/proc/self").unwrap().uid() == 0;
        assert_eq!(answer, if is_root { Ok(()) } else { Err(No::Disk) });
        assert_eq!(fs::read_to_string(&file).unwrap(), "new");
        keeper.keep("old").unwrap();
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
