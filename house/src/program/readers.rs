//! The readers. Each of them is a program of its own with a user of its own. It asks one kind of device, and it says over a
//! socket what it has heard. The kernel says who it is, and the house hears it only about its own things.

use super::{House, kernel, unbroken};
use house::folder::{self, Folder};
use house::heard::Why;
use house::home::Home;
use house::settings::{self, Real};
use house::told::{Told, Word};
use std::fs::{self, Permissions};
use std::io::{self, Read};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::Duration;

/// Before each read. A reader that says more than 4096 bytes in this time holds up itself and nobody else.
const PAUSE: Duration = Duration::from_millis(50);
/// While nothing comes, the house looks at least this often for a newer connection, and whether it is quiet for too long.
const LOOK_EVERY: Duration = Duration::from_millis(250);

// The ends of a connection, for the log.
const CLOSED: &str = "A reader has closed its connection.";
const BROKEN: &str = "A reader has said something wrong, and its connection was closed.";
const QUIET: &str = "A reader has said no whole word for 30 seconds, and its connection was closed.";
const NEWER: &str = "A reader has opened a newer connection, and its older one was closed.";
const NO_READER: &str = "Somebody who is no reader has opened the socket, and his connection was closed.";

pub struct Readers {
    listener: UnixListener,
    all: Vec<Reader>,
    /// So many things of the home belong to no reader.
    pub things_without: usize,
}

struct Reader {
    about: settings::Reader,
    /// Its newest connection waits here until the end of the older one is done.
    newest: Mutex<Option<UnixStream>>,
    somebody_waits: Condvar,
}

impl Readers {
    /// The folder of the socket is for the readers: whoever is neither our user nor in the group of the folder has no
    /// right in it, and the group cannot write there. The socket itself has the rights 0660. The look, the taking away,
    /// the new socket and its rights go through the open folder itself.
    pub fn open(real: &Real, home: &Home) -> io::Result<Readers> {
        let (_folder, socket) = open_socket_folder(&real.socket, 0o027)?;
        take_away_an_old_socket(&socket)?;
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, Permissions::from_mode(0o660))?;
        let all = real.readers.iter().map(|about| Reader {
            about: about.clone(),
            newest: Mutex::default(),
            somebody_waits: Condvar::new(),
        });
        let has_reader = |thing: &str| real.readers.iter().any(|reader| reader.things.iter().any(|one| one == thing));
        let things_without = home.things().iter().filter(|thing| !has_reader(&thing.id)).count();
        Ok(Readers { listener, all: all.collect(), things_without })
    }

    /// The number of each one, in the order of the settings.
    pub fn users(&self) -> Vec<u32> {
        self.all.iter().map(|reader| reader.about.user).collect()
    }
}

/// Opens the folder of a socket, and gives the way to the socket through the open folder itself, so nobody can put
/// another folder in its place. The `closed` bits must be zero in the folder itself.
pub(super) fn open_socket_folder(way: &Path, closed: u32) -> io::Result<(Folder, PathBuf)> {
    let ours = kernel::our_user()?;
    let (folder_way, name) = folder::plain(way).map_err(folder::No::denied)?;
    let open = Folder::open(Path::new(folder_way)).map_err(folder::No::denied)?;
    open.is_safe(Path::new(folder_way), ours, closed, false).map_err(folder::No::denied)?;
    let file = open.file(name, "");
    Ok((open, file))
}

/// A house that was killed has left it behind, and nobody answers there. Everything else stays where it is.
pub(super) fn take_away_an_old_socket(way: &Path) -> io::Result<()> {
    let is_socket = fs::symlink_metadata(way).is_ok_and(|about| about.file_type().is_socket());
    let is_old = is_socket && matches!(kernel::looks_at(way), Ok(kernel::Found::Refused));
    if is_old { fs::remove_file(way) } else { Ok(()) }
}

impl House {
    /// A thread for each reader, and one for all who come.
    pub(super) fn hears(&'static self, readers: Readers) -> io::Result<()> {
        let all: &'static [Reader] = readers.all.leak();
        for reader in all {
            thread::Builder::new().spawn(|| self.hears_one_after_the_other(reader))?;
        }
        thread::Builder::new().spawn(move || self.lets_in(&readers.listener, all))?;
        Ok(())
    }

    fn lets_in(&self, listener: &UnixListener, all: &[Reader]) {
        loop {
            let Ok((stream, _)) = listener.accept() else {
                // As at the other door: the machine has no file left in the next moment either.
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            let user = kernel::user_behind(&stream);
            if let Some(reader) = all.iter().find(|reader| Some(reader.about.user) == user) {
                // One that still waits there is closed for it.
                *unbroken(reader.newest.lock()) = Some(stream);
                reader.somebody_waits.notify_one();
            } else {
                self.log.tell(NO_READER, kernel::stopwatch());
            }
        }
    }

    /// The connections of one reader. A newer one is heard only when the end of the older one is done.
    fn hears_one_after_the_other(&self, reader: &Reader) {
        loop {
            let newest = reader.somebody_waits.wait_while(unbroken(reader.newest.lock()), |newest| newest.is_none());
            let Some(stream) = unbroken(newest).take() else { continue };
            self.hears_to_the_end(reader, stream);
        }
    }

    fn hears_to_the_end(&self, reader: &Reader, mut stream: UnixStream) {
        let user = reader.about.user;
        self.step(|inside, _| inside.watched().comes(user));
        let (mut told, mut things, mut bytes) = (Told::new(kernel::stopwatch()), Vec::new(), [0; 4_096]);
        let end = loop {
            thread::sleep(PAUSE);
            if unbroken(reader.newest.lock()).is_some() {
                break NEWER;
            }
            let before = kernel::stopwatch();
            match stream.set_read_timeout(Some(LOOK_EVERY)).and_then(|()| stream.read(&mut bytes)) {
                Ok(0) => break CLOSED,
                Ok(count) => {
                    let new = bytes.get(..count).unwrap_or_default();
                    let Ok(words) = told.takes(new, kernel::stopwatch()) else { break BROKEN };
                    // A thing of somebody else is like a wrong line. Then nothing of these bytes counts, and none of the
                    // things in them is known.
                    let all = told.things();
                    if !all.iter().all(|thing| reader.about.things.contains(thing)) {
                        break BROKEN;
                    }
                    things = all;
                    self.takes(|watched, now| {
                        // The word `here` is none about a thing, so it does not stand among them.
                        if !words.is_empty() {
                            watched.hears(user, now);
                        }
                        words
                    });
                }
                Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => {}
                Err(_) => break CLOSED,
            }
            // The house itself can have been held up since then, by a slow disk for example. Then words wait to be read.
            if told.is_quiet(before) {
                break QUIET;
            }
        };
        self.takes(|watched, now| {
            watched.goes(user);
            things.into_iter().map(|thing| Word::Doubt { thing, at: now, why: Why::Apart }).collect()
        });
        self.log.tell(end, kernel::stopwatch());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Instant;

    #[test]
    fn the_folder_of_the_socket_is_for_the_readers() {
        let dir = std::env::temp_dir().join(format!("house-socket-folder-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        let way = dir.join("socket");
        let cases = [(0o750, true), (0o700, true), (0o770, false), (0o755, false), (0o705, false), (0o777, false)];
        for (mode, is_right) in cases {
            fs::set_permissions(&dir, PermissionsExt::from_mode(mode)).unwrap();
            let opened = open_socket_folder(&way, 0o027);
            assert_eq!(opened.is_ok(), is_right, "{mode:o}: {:?}", opened.err());
        }
        let link = dir.join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        let through_a_link = open_socket_folder(&link.join("socket"), 0o027);
        assert_eq!(through_a_link.err().map(|error| error.kind()), Some(ErrorKind::PermissionDenied));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_socket_whose_queue_is_full_still_has_somebody_and_the_look_does_not_wait() {
        let dir = std::env::temp_dir().join(format!("house-socket-queue-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        let way = dir.join("socket");
        let listener = UnixListener::bind(&way).unwrap();
        // Each connect that is answered at once takes a place in the queue of the listener.
        let start = Instant::now();
        let mut found = None;
        for _ in 0..10_000 {
            match kernel::looks_at(&way).unwrap() {
                kernel::Found::Answered => {}
                other => {
                    found = Some(other);
                    break;
                }
            }
        }
        assert_eq!(found, Some(kernel::Found::Full), "the queue fills up");
        assert!(start.elapsed() < Duration::from_secs(10), "the look does not wait: {:?}", start.elapsed());
        take_away_an_old_socket(&way).unwrap();
        assert!(fs::symlink_metadata(&way).unwrap().file_type().is_socket(), "a full queue is somebody there");
        // When the listener is gone, nobody answers there, and the socket is taken away.
        drop(listener);
        take_away_an_old_socket(&way).unwrap();
        assert!(fs::symlink_metadata(&way).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
