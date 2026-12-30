//! What the owner says to the running house, at the machine itself. A command connects to a socket, says one line, and gets
//! a yes or a no. The house and the command each hear only their own user.

use super::readers::take_away_an_old_socket;
use super::{House, kernel};
use house::forms::is_mark;
use std::fs::{self, Permissions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const MOST: usize = 100;
const STRANGER: &str = "Somebody else has opened the socket of the owner, and his connection was closed.";
const NOBODY: &str = "machine: the house does not run, or not with these settings.";

pub struct Machine(UnixListener);

impl Machine {
    /// Nobody else may enter the folder of the socket.
    pub fn open(way: &Path) -> io::Result<Machine> {
        let folder = fs::symlink_metadata(way.parent().ok_or(ErrorKind::InvalidInput)?)?;
        let belongs_to_us = folder.uid() == 0 || folder.uid() == kernel::our_user()?;
        if !folder.is_dir() || !belongs_to_us || folder.mode() & 0o077 != 0 {
            return Err(ErrorKind::PermissionDenied.into());
        }
        take_away_an_old_socket(way)?;
        let listener = UnixListener::bind(way)?;
        fs::set_permissions(way, Permissions::from_mode(0o600))?;
        Ok(Machine(listener))
    }
}

impl House {
    /// One thread for all commands. They come seldom, so one waits for the other.
    pub fn listens_at_the_machine(&'static self, machine: Machine) -> io::Result<()> {
        thread::Builder::new().spawn(move || {
            loop {
                match machine.0.accept() {
                    Ok((stream, _)) => self.hears_the_owner(stream),
                    // The machine has no file left, for example. Then it has none in the next moment either.
                    Err(_) => thread::sleep(Duration::from_millis(100)),
                }
            }
        })?;
        Ok(())
    }

    fn hears_the_owner(&self, mut stream: UnixStream) {
        if !kernel::is_ours(&stream) {
            self.log.tell(STRANGER, kernel::stopwatch());
            return;
        }
        let Some(line) = a_line(&mut stream, Duration::from_secs(1)) else { return };
        let Some((what, link)) = line.split_once(' ').filter(|(_, link)| is_mark(link)) else { return };
        let is_done = match what {
            "first" => self.step(|inside, clocks| inside.first(link, clocks)),
            "owner-again" => self.step(|inside, clocks| inside.owner_again(link, clocks)),
            _ => return,
        };
        let _ = stream.write_all(if is_done { b"yes\n" } else { b"no\n" });
    }
}

/// Says one line to the running house, and comes back with its yes or its no.
pub fn asks(way: &Path, what: &str, link: &str) -> Result<bool, String> {
    let answer = UnixStream::connect(way).ok().filter(kernel::is_ours).and_then(|mut stream| {
        stream.write_all(format!("{what} {link}\n").as_bytes()).ok()?;
        a_line(&mut stream, Duration::from_secs(5))
    });
    match answer.as_deref() {
        Some("yes") => Ok(true),
        Some("no") => Ok(false),
        _ => Err(NOBODY.to_owned()),
    }
}

/// One whole line with nothing behind it, or nothing when it is too long or not there in time.
fn a_line(stream: &mut UnixStream, patience: Duration) -> Option<String> {
    let (until, mut line, mut bytes) = (Instant::now() + patience, Vec::new(), [0; MOST]);
    while !line.contains(&b'\n') {
        // A time limit of zero is refused, and that is the end too.
        stream.set_read_timeout(Some(until.saturating_duration_since(Instant::now()))).ok()?;
        let count = stream.read(&mut bytes).ok().filter(|count| *count > 0)?;
        line.extend(bytes.get(..count)?);
        if line.len() > MOST {
            return None;
        }
    }
    let line = String::from_utf8(line).ok()?;
    line.strip_suffix('\n').filter(|line| !line.contains('\n')).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What comes out when somebody writes these pieces with a pause in between, and then closes his end or not.
    fn hears(pieces: &[&str], closes: bool) -> (Option<String>, Duration) {
        let (mut here, mut there) = UnixStream::pair().unwrap();
        let start = Instant::now();
        let said = thread::scope(|scope| {
            scope.spawn(move || {
                for piece in pieces {
                    let _ = there.write_all(piece.as_bytes());
                    thread::sleep(Duration::from_millis(50));
                }
                if !closes {
                    thread::sleep(Duration::from_millis(600));
                }
            });
            a_line(&mut here, Duration::from_millis(300))
        });
        (said, start.elapsed())
    }

    #[test]
    fn a_line_is_whole_and_nothing_stands_behind_it() {
        let (longest, too_long) = ("a".repeat(99), "a".repeat(100));
        for (pieces, wanted) in [
            (&["yes\n"][..], Some("yes")),
            (&["y", "e", "s\n"], Some("yes")),
            (&["\n"], Some("")),
            (&[&longest, "\n"], Some(longest.as_str())),
            (&[&too_long, "\n"], None),
            (&["yes\nno\n"], None),
            (&["yes\n\n"], None),
            (&["yes"], None),
            (&[], None),
        ] {
            assert_eq!(hears(pieces, true).0.as_deref(), wanted, "{pieces:?}");
        }
    }

    #[test]
    fn whoever_is_slow_or_silent_is_given_up_in_time() {
        for pieces in [&[][..], &["a"], &["a", "b", "c", "d", "e", "f", "g", "h", "i"]] {
            let (said, took) = hears(pieces, false);
            assert!(said.is_none(), "{pieces:?}");
            assert!((300..1_500).contains(&took.as_millis()), "{pieces:?}: {took:?}");
        }
    }

    #[test]
    fn the_folder_of_the_socket_is_closed_for_everybody_else() {
        let folder = std::env::temp_dir().join(format!("house-machine-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let (way, link) = (folder.join("socket"), folder.with_extension("link"));
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        for (mode, is_right) in [(0o700, true), (0o750, false), (0o701, false), (0o777, false), (0o700, true)] {
            fs::set_permissions(&folder, Permissions::from_mode(mode)).unwrap();
            let opened = Machine::open(&way);
            assert_eq!(opened.is_ok(), is_right, "{mode:o}: {:?}", opened.err());
        }
        let through_a_link = Machine::open(&link.join("socket"));
        assert_eq!(through_a_link.err().map(|error| error.kind()), Some(ErrorKind::PermissionDenied));
        assert_eq!(fs::symlink_metadata(&way).unwrap().mode() & 0o777, 0o600);
        fs::remove_file(link).unwrap();
        fs::remove_dir_all(folder).unwrap();
    }
}
