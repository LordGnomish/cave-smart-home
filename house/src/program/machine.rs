//! What is said to the running house at the machine itself. A command connects to a socket, says one line, and gets a yes or
//! a no. The house and the command each hear only their own user. The question whether the house is well is another one: root
//! may ask it too, one line about the house stands behind the yes or the no, and only the user who runs the house may say it.

use super::readers::{open_socket_folder, take_away_an_old_socket};
use super::{House, kernel};
use house::forms::is_mark;
use house::well::{self, Well};
use std::fs::{self, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const MOST: usize = 100;
const MOST_WELL: usize = 4_096; // For the line about the house.
const STRANGER: &str = "Somebody else has opened the socket of the owner, and his connection was closed.";
const NOBODY: &str = "machine: the house does not run, or not with these settings.";

pub struct Machine(UnixListener);

impl Machine {
    /// Nobody else may enter the folder of the socket. The look, the taking away, the new socket and its rights go
    /// through the open folder itself, so nobody can put another folder in its place.
    pub fn open(way: &Path) -> io::Result<Machine> {
        let (_folder, socket) = open_socket_folder(way, 0o077)?;
        take_away_an_old_socket(&socket)?;
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, Permissions::from_mode(0o600))?;
        Ok(Machine(listener))
    }
}

impl House {
    /// One thread for all commands. They come seldom, so one waits for the other. `settings` is the mark of our settings.
    pub fn listens_at_the_machine(&'static self, machine: Machine, settings: Option<String>) -> io::Result<()> {
        thread::Builder::new().spawn(move || {
            loop {
                match machine.0.accept() {
                    Ok((stream, _)) => self.hears_the_owner(stream, settings.as_deref()),
                    // The machine has no file left, for example. Then it has none in the next moment either.
                    Err(_) => thread::sleep(Duration::from_millis(100)),
                }
            }
        })?;
        Ok(())
    }

    fn hears_the_owner(&self, mut stream: UnixStream, settings: Option<&str>) {
        let is_ours = kernel::is_ours(&stream);
        // Whoever puts a new version there is root, and he only asks whether it is well.
        if !is_ours && kernel::user_behind(&stream) != Some(0) {
            return self.log.tell(STRANGER, kernel::stopwatch());
        }
        let Some(line) = a_line(&mut stream, Duration::from_secs(1), MOST) else { return };
        if line == "is-well" {
            let well = self.step(|inside, clocks| inside.well(clocks));
            let line = well.line(well::version(option_env!("HOUSE_VERSION")), settings);
            let _ = stream.write_all(format!("{} {line}\n", word(well.is_well())).as_bytes());
            return;
        }
        if !is_ours {
            return self.log.tell(STRANGER, kernel::stopwatch());
        }
        let Some((what, link)) = line.split_once(' ').filter(|(_, link)| is_mark(link)) else { return };
        let is_done = match what {
            "first" => self.step(|inside, clocks| inside.first(link, clocks)),
            "owner-again" => self.step(|inside, clocks| inside.owner_again(link, clocks)),
            _ => return,
        };
        let _ = stream.write_all(if is_done { b"yes\n" } else { b"no\n" });
    }
}

fn word(is_so: bool) -> &'static str {
    if is_so { "yes" } else { "no" }
}

/// Does this in five seconds in all. When something holds it up for longer, it is as if nobody had answered: a connect to a
/// socket whose queue is full never comes back, for example.
pub fn in_time<T: Send + 'static>(does: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let (tells, hears) = mpsc::channel();
    let spawned = thread::Builder::new().spawn(move || tells.send(does()));
    spawned.map_err(|error| format!("start: {}.", error.kind()))?;
    hears.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| Err(NOBODY.to_owned()))
}

/// Says one line to the running house, and comes back with its yes or its no.
pub fn asks(way: &Path, what: &str, link: &str) -> Result<bool, String> {
    let answer = UnixStream::connect(way).ok().filter(kernel::is_ours).and_then(|mut stream| {
        stream.write_all(format!("{what} {link}\n").as_bytes()).ok()?;
        a_line(&mut stream, Duration::from_secs(5), MOST)
    });
    match answer.as_deref() {
        Some("yes") => Ok(true),
        Some("no") => Ok(false),
        _ => Err(NOBODY.to_owned()),
    }
}

/// Asks the running house whether it is well, and comes back with its word and its line. Only `owner` runs the house, and
/// the word counts only when the line says the same. Everything else is as if nobody had answered.
pub fn asks_is_well(way: &Path, owner: u32) -> Result<(bool, String), String> {
    let is_the_house = |stream: &UnixStream| kernel::user_behind(stream) == Some(owner);
    let answer = UnixStream::connect(way).ok().filter(is_the_house).and_then(|mut stream| {
        stream.write_all(b"is-well\n").ok()?;
        a_line(&mut stream, Duration::from_secs(5), MOST_WELL)
    });
    let (said, line) = answer.as_deref().and_then(|answer| answer.split_once(' ')).ok_or(NOBODY)?;
    let is_well = Well::read(line).ok_or(NOBODY)?.is_well();
    if said == word(is_well) { Ok((is_well, line.to_owned())) } else { Err(NOBODY.to_owned()) }
}

/// One whole line with nothing behind it, or nothing when it is longer than `most` bytes or not there in time.
fn a_line(stream: &mut UnixStream, patience: Duration, most: usize) -> Option<String> {
    let (until, mut line, mut bytes) = (Instant::now() + patience, Vec::new(), [0; MOST]);
    while !line.contains(&b'\n') {
        // A time limit of zero is refused, and that is the end too.
        stream.set_read_timeout(Some(until.saturating_duration_since(Instant::now()))).ok()?;
        let count = stream.read(&mut bytes).ok().filter(|count| *count > 0)?;
        line.extend(bytes.get(..count)?);
        if line.len() > most {
            return None;
        }
    }
    let line = String::from_utf8(line).ok()?;
    line.strip_suffix('\n').filter(|line| !line.contains('\n')).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;
    use std::os::unix::fs::MetadataExt;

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
            a_line(&mut here, Duration::from_millis(300), MOST)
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
    fn the_line_about_the_house_may_have_4096_bytes_with_its_end() {
        for (signs, is_right) in [(4_095, true), (4_096, false)] {
            let (mut here, mut there) = UnixStream::pair().unwrap();
            let line = "a".repeat(signs);
            there.write_all(format!("{line}\n").as_bytes()).unwrap();
            assert_eq!(a_line(&mut here, Duration::from_millis(300), MOST_WELL), is_right.then_some(line));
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
