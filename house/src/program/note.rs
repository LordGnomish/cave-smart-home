//! A note for the next start of this program: the clock was set. In it stands the number that the kernel gives to each start
//! of the machine. So an old note proves nothing, and neither does one that somebody else can have written.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub struct Note {
    /// The open folder. Everything goes through it, so nobody can put another one in its place.
    folder: File,
    us: u32,
    /// The number of this start of the machine.
    boot: String,
}

impl Note {
    /// A place for the note, in an ordinary folder that belongs to us or to root, and where nobody else can write.
    pub fn place(folder: &Path) -> Option<Note> {
        let us = fs::metadata("/proc/self").ok()?.uid();
        // An empty one would fit to an empty note, whoever has left it.
        let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok().filter(|boot| !boot.is_empty())?;
        let folder = File::options().read(true).custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW).open(folder).ok()?;
        let about = folder.metadata().ok()?;
        ([us, 0].contains(&about.uid()) && about.mode() & 0o022 == 0).then_some(Note { folder, us, boot })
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
        PathBuf::from(format!("/proc/self/fd/{}/clock-was-set", self.folder.as_raw_fd()))
    }
}
