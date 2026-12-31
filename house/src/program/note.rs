//! A note for the next start of this program: the clock was set. In it stands the number that the kernel gives to each start
//! of the machine. So an old note proves nothing, and neither does one that somebody else can have written.

use house::folder::{self, Folder};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// The name of the note in its folder.
const NAME: &str = "clock-was-set";
/// The groups of the signs of the number of a start of the machine.
const GROUPS: [usize; 5] = [8, 4, 4, 4, 12];

pub struct Note {
    /// The open folder. Everything goes through it, so nobody can put another one in its place.
    folder: Folder,
    us: u32,
    /// The number of this start of the machine.
    boot: String,
}

impl Note {
    /// A place for the note, in a safe folder. When systemd names several folders with a colon in between, or the folder
    /// breaks the rule, or the number of this start is no right one, there is no place: no note counts and none is left.
    pub fn place(folder: &Path) -> Option<Note> {
        let folder = one_folder(folder)?;
        let us = fs::metadata("/proc/self").ok()?.uid();
        let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok().and_then(|text| a_boot_id(&text))?;
        folder::plain_folder(folder).ok()?;
        let open = Folder::open(folder).ok()?;
        open.is_safe(folder, us, 0o022, false).ok()?;
        Some(Note { folder: open, us, boot })
    }

    /// Whether it lies there, was written by us, and since the machine has started.
    pub fn counts(&self) -> bool {
        self.read().is_ok_and(|text| text == self.boot)
    }

    /// It takes the place of whatever lies there.
    pub fn leaves(&self) {
        let _ = fs::remove_file(self.way());
        let file = File::options().write(true).create_new(true).mode(0o600).open(self.way());
        let _ = file.and_then(|mut file| file.write_all(self.boot.as_bytes()));
    }

    /// The text of an ordinary file that is ours, and that nobody else can read or write.
    fn read(&self) -> io::Result<String> {
        let file = File::options().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(self.way())?;
        let about = file.metadata()?;
        if !about.is_file() || about.uid() != self.us || about.mode() & 0o7177 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // One sign more than the right text is enough to see that it is another one.
        io::read_to_string(file.take(self.boot.len() as u64 + 1))
    }

    fn way(&self) -> PathBuf {
        self.folder.file(OsStr::new(NAME), "")
    }
}

/// systemd names several folders with a colon in between, and then no one of them counts.
fn one_folder(folder: &Path) -> Option<&Path> {
    (!folder.as_os_str().as_bytes().contains(&b':')).then_some(folder)
}

/// The number of a start of the machine: 36 small hexadecimal signs in groups of 8, 4, 4, 4 and 12 with a hyphen in
/// between, and at most one line end behind it. Another one is no number of a start of the machine. The whole text is
/// kept as it came, with its line end, so a note that an older version has left still counts.
fn a_boot_id(text: &str) -> Option<String> {
    let body = text.strip_suffix('\n').unwrap_or(text);
    let parts: Vec<&str> = body.split('-').collect();
    let is_right = parts.len() == GROUPS.len()
        && parts
            .iter()
            .zip(GROUPS)
            .all(|(part, len)| part.len() == len && part.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    is_right.then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_number_of_a_start_is_36_small_hexadecimal_signs_in_groups_and_at_most_one_line_end() {
        let right = "01234567-89ab-cdef-0123-456789abcdef";
        let cases = [
            (right.to_owned(), true),
            (format!("{right}\n"), true),
            (format!("{right}\n\n"), false),
            (format!("{right} "), false),
            (format!("{right}\r\n"), false),
            (right.to_uppercase(), false),
            ("0123456789ab-cdef-0123-456789abcdef".to_owned(), false),
            ("01234567-89ab-cdef-0123-456789abcde".to_owned(), false),
            ("0123456789abcdef0123456789abcdef0123".to_owned(), false),
            (String::new(), false),
        ];
        for (text, is_right) in &cases {
            assert_eq!(a_boot_id(text).is_some(), *is_right, "{text:?}");
        }
        assert_eq!(a_boot_id(right).as_deref(), Some(right));
        assert_eq!(a_boot_id(&format!("{right}\n")), Some(format!("{right}\n")));
    }

    #[test]
    fn several_folders_with_a_colon_and_a_folder_that_breaks_the_rule_have_no_note() {
        assert!(one_folder(Path::new("/run/user/1000")).is_some());
        assert!(one_folder(Path::new("/run/one:/run/two")).is_none());
        let dir = std::env::temp_dir().join(format!("house-note-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, PermissionsExt::from_mode(0o777)).unwrap();
        assert!(Note::place(&dir).is_none(), "others may write in the folder");
        fs::set_permissions(&dir, PermissionsExt::from_mode(0o700)).unwrap();
        assert!(Note::place(&dir).is_some(), "a safe folder has a note");
        fs::remove_dir_all(&dir).unwrap();
    }
}
