//! The readers. Each of them is a program of its own with a user of its own. It asks one kind of device, and it says over a
//! socket what it has heard. The kernel says who it is, and the house hears it only about its own things.

use super::{House, kernel, unbroken};
use house::heard::Why;
use house::home::Home;
use house::settings::{self, Real};
use house::told::{Told, Word};
use std::fs::{self, Permissions};
use std::io::{self, ErrorKind, Read};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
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
    /// Everybody on the machine may open the socket, because the house looks at the user who does.
    pub fn open(real: &Real, home: &Home) -> io::Result<Readers> {
        take_away_an_old_socket(&real.socket)?;
        let listener = UnixListener::bind(&real.socket)?;
        fs::set_permissions(&real.socket, Permissions::from_mode(0o666))?;
        let all = real.readers.iter().map(|about| Reader {
            about: about.clone(),
            newest: Mutex::default(),
            somebody_waits: Condvar::new(),
        });
        let has_reader = |thing: &str| real.readers.iter().any(|reader| reader.things.iter().any(|one| one == thing));
        let things_without = home.things().iter().filter(|thing| !has_reader(&thing.id)).count();
        Ok(Readers { listener, all: all.collect(), things_without })
    }
}

/// A house that was killed has left it behind, and nobody answers there. Everything else stays where it is.
pub(super) fn take_away_an_old_socket(way: &Path) -> io::Result<()> {
    let is_socket = fs::symlink_metadata(way).is_ok_and(|about| about.file_type().is_socket());
    let is_old = is_socket && UnixStream::connect(way).is_err_and(|error| error.kind() == ErrorKind::ConnectionRefused);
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
                    self.takes(|_| words);
                }
                Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => break CLOSED,
            }
            // The house itself can have been held up since then, by a slow disk for example. Then words wait to be read.
            if told.is_quiet(before) {
                break QUIET;
            }
        };
        self.takes(|now| things.into_iter().map(|thing| Word::Doubt { thing, at: now, why: Why::Apart }).collect());
        self.log.tell(end, kernel::stopwatch());
    }
}
