//! One rule for a safe folder. The house leaves something in five places: the book, its second file, the socket `machine`
//! of the owner, the socket of the readers, and the note that the clock was set. The folder of each of them is plain,
//! belongs to our own user or to root as does everything above it, and nobody else can write in them, except that above
//! the folder a folder with the sticky bit is right, as `/tmp` has it. Everything goes through the open folder itself.

use std::ffi::OsStr;
use std::fs::{self, File, Metadata};
use std::io::{Error, ErrorKind};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

// Linux flags: the folder itself, never a link, never a pipe that waits. Other machines have other numbers for them.
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
compile_error!("the numbers of these flags are those of Linux on x86_64");
const O_DIRECTORY: i32 = 0o200_000;
pub const O_NOFOLLOW: i32 = 0o400_000;
pub const O_NONBLOCK: i32 = 0o4_000;
// What Linux says when the last part of a way is a link and O_NOFOLLOW is set.
const ELOOP: i32 = 40;

/// Why a folder is refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum No {
    NotThere,
    NotPlain,
    NotOurs,
    OpenToOthers,
    Disk,
}

impl No {
    /// What the sockets say when they refuse the folder: only a folder that is not there is said to be not there,
    /// everything else is a permission that is denied.
    pub fn denied(self) -> Error {
        match self {
            No::NotThere => Error::from(ErrorKind::NotFound),
            No::NotPlain | No::NotOurs | No::OpenToOthers | No::Disk => Error::from(ErrorKind::PermissionDenied),
        }
    }
}

/// An open folder. It stays the same one, wherever somebody moves it.
pub struct Folder(File);

impl Folder {
    /// Opens the folder of a plain way, and refuses a way that another folder could take the place of.
    pub fn open(way: &Path) -> Result<Self, No> {
        let flags = O_DIRECTORY | O_NOFOLLOW | O_NONBLOCK;
        let folder = Self(File::options().read(true).custom_flags(flags).open(way).map_err(refused)?);
        if folder.is_at(way) { Ok(folder) } else { Err(No::NotPlain) }
    }

    /// The way still leads to this folder.
    pub fn is_at(&self, way: &Path) -> bool {
        matches!((fs::symlink_metadata(way), self.0.metadata()), (Ok(there), Ok(held)) if same_file(&there, &held))
    }

    /// The rule for a safe folder of `way`. The `closed` bits must be zero in the folder itself: 0o022 when nobody
    /// else may write there, 0o077 when nobody else may enter it, 0o027 when only our user and the group of the
    /// folder may come in and the group may not write. When `only_ours`, the folder itself must belong to our user.
    pub fn is_safe(&self, way: &Path, ours: u32, closed: u32, only_ours: bool) -> Result<(), No> {
        let own = self.0.metadata().map_err(|_| No::Disk)?;
        let above: Result<Vec<Metadata>, Error> = way.ancestors().skip(1).map(fs::metadata).collect();
        let above = above.map_err(|_| No::Disk)?;
        let own_is_ours = own.uid() == ours || (!only_ours && own.uid() == 0);
        if !own_is_ours || above.iter().any(|one| one.uid() != ours && one.uid() != 0) {
            return Err(No::NotOurs);
        }
        let is_open = |one: &Metadata| one.mode() & 0o022 != 0;
        if own.mode() & closed != 0 || above.iter().any(|one| is_open(one) && one.mode() & 0o1000 == 0) {
            return Err(No::OpenToOthers);
        }
        Ok(())
    }

    /// The way to a file of this folder, through the open folder itself.
    pub fn file(&self, name: &OsStr, end: &str) -> PathBuf {
        let mut name = name.to_os_string();
        name.push(end);
        PathBuf::from(format!("/proc/self/fd/{}", self.0.as_raw_fd())).join(name)
    }

    /// Makes what is in the folder last on the disk.
    pub fn sync(&self) -> Result<(), Error> {
        self.0.sync_all()
    }
}

/// The way to a file in a plain folder: gives the folder and the name. The way begins at the top, and no part of it is
/// a link.
pub fn plain(path: &Path) -> Result<(&OsStr, &OsStr), No> {
    let bytes = path.as_os_str().as_bytes();
    let cut = bytes.iter().rposition(|b| *b == b'/').ok_or(No::NotPlain)?;
    let folder = OsStr::from_bytes(&bytes[..cut.max(1)]);
    let name = OsStr::from_bytes(&bytes[cut + 1..]);
    if name.is_empty() {
        return Err(No::NotPlain);
    }
    plain_folder(Path::new(folder))?;
    Ok((folder, name))
}

/// The way to a folder is plain: it begins at the top, and no part of it is a link.
pub fn plain_folder(way: &Path) -> Result<(), No> {
    // This also refuses a way that does not begin at the top.
    if fs::canonicalize(way).map_err(refused)?.as_os_str() != way.as_os_str() {
        return Err(No::NotPlain);
    }
    Ok(())
}

/// One file seen by the path and by the open file: same device and number.
pub fn same_file(looked: &Metadata, held: &Metadata) -> bool {
    looked.dev() == held.dev() && looked.ino() == held.ino()
}

/// What the system refuses on a way that is walked here.
pub fn refused(e: Error) -> No {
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

    /// Opens the folder of a way to a file in it, and checks the rule for it, as the house does.
    fn safe_folder(way: &Path, ours: u32) -> Result<Folder, No> {
        let (folder, _name) = plain(way)?;
        let folder = Path::new(folder);
        let open = Folder::open(folder)?;
        open.is_safe(folder, ours, 0o022, false)?;
        Ok(open)
    }

    #[test]
    fn one_rule_for_a_safe_folder() {
        let ours = fs::metadata("/proc/self").unwrap().uid();
        let base = std::env::temp_dir().join(format!("house-folder-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir(&base).unwrap();
        fs::set_permissions(&base, PermissionsExt::from_mode(0o700)).unwrap();
        let inner = base.join("inner");
        fs::create_dir(&inner).unwrap();
        let link = base.join("link");
        std::os::unix::fs::symlink(&inner, &link).unwrap();
        let file = inner.join("file");

        // The way: plain, or refused.
        let ways = [
            (file.clone(), None),
            (base.join("absent/file"), Some(No::NotThere)),
            (PathBuf::from("file"), Some(No::NotPlain)),
            (link.join("file"), Some(No::NotPlain)),
        ];
        for (way, wanted) in ways {
            assert_eq!(safe_folder(&way, ours).err(), wanted, "{way:?}");
        }
        assert!(safe_folder(Path::new("no-such-folder-here/file"), ours).is_err(), "not from the top");

        // The folder itself: the closed bits must be zero, and the sticky bit does not help it.
        let modes = [(0o700, None), (0o755, None), (0o720, Some(No::OpenToOthers)), (0o702, Some(No::OpenToOthers))];
        for (mode, wanted) in modes {
            fs::set_permissions(&inner, PermissionsExt::from_mode(mode)).unwrap();
            assert_eq!(safe_folder(&file, ours).err(), wanted, "{mode:o}");
        }
        fs::set_permissions(&inner, PermissionsExt::from_mode(0o1722)).unwrap();
        assert_eq!(safe_folder(&file, ours).err(), Some(No::OpenToOthers), "sticky does not help it");
        fs::set_permissions(&inner, PermissionsExt::from_mode(0o700)).unwrap();

        // Above the folder a folder with the sticky bit is right, as `/tmp` has it.
        let above = [(0o720, Some(No::OpenToOthers)), (0o1777, None), (0o700, None)];
        for (mode, wanted) in above {
            fs::set_permissions(&base, PermissionsExt::from_mode(mode)).unwrap();
            assert_eq!(safe_folder(&file, ours).err(), wanted, "{mode:o}");
        }
        fs::set_permissions(&base, PermissionsExt::from_mode(0o700)).unwrap();
        fs::set_permissions(&inner, PermissionsExt::from_mode(0o700)).unwrap();

        // It belongs to our own user or to root, and when the rule is stricter, to our own user only.
        let open = Folder::open(&inner).unwrap();
        assert_eq!(open.is_safe(&inner, ours, 0o022, false).err(), None);
        assert_eq!(open.is_safe(&inner, ours + 1_000, 0o022, true).err(), Some(No::NotOurs));

        // The closed bits of one place: nobody else may enter, or only our user and the group without a write.
        let closed =
            [(0o750, 0o077, Some(No::OpenToOthers)), (0o750, 0o027, None), (0o770, 0o027, Some(No::OpenToOthers))];
        for (mode, bits, wanted) in closed {
            fs::set_permissions(&inner, PermissionsExt::from_mode(mode)).unwrap();
            assert_eq!(open.is_safe(&inner, ours, bits, false).err(), wanted, "{mode:o} {bits:o}");
        }
        fs::set_permissions(&inner, PermissionsExt::from_mode(0o700)).unwrap();

        // Everything goes through the open folder itself.
        let way = open.file(OsStr::new("file"), ".lock");
        assert!(way.starts_with("/proc/self/fd/") && way.ends_with("file.lock"));
        assert!(open.is_at(&inner));
        fs::remove_dir_all(&base).unwrap();
    }
}
