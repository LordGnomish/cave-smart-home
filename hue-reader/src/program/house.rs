//! The connection to the house. Whatever ends it is a sentence for the log.

use super::kernel::{connect as connect_socket, stopwatch, user_behind};
use hue_reader::things::HERE;
use std::io::{Error, ErrorKind::Interrupted, ErrorKind::WouldBlock, Read, Write};
use std::os::unix::{fs::MetadataExt, net::UnixStream};
use std::{fs::metadata, path::Path, thread, time::Duration};

/// The house gets a word at least this often, and a word has this long to get through.
const TEN_SECONDS: u64 = 10_000;
/// The number that the kernel gives to every user whom it does not know here, as in a unit of
/// systemd with `PrivateUsers=`. There, all strangers look the same.
const UNKNOWN: u32 = 65_534;

const CLOSED: &str = "The house has closed the connection.";
const HOUSE_SPOKE: &str = "The house says something, and nobody here listens to it.";

pub struct House {
    stream: UnixStream,
    /// When something was last said, or when the connection began.
    last_word: u64,
}

impl House {
    /// Connects, and looks who is there before anything is said.
    pub fn connect(socket: &Path, named: u32) -> Result<House, String> {
        let is_not_there = |error: Error| format!("The house does not listen: {}.", error.kind());
        let stream = connect_socket(socket).map_err(is_not_there)?;
        let owner = metadata(socket).map_err(is_not_there)?.uid();
        let is_ours = user_behind(&stream).is_some_and(|user| is_the_house(user, owner, named));
        if !is_ours {
            return Err("Somebody else listens in the place of the house.".to_owned());
        }
        Ok(House { stream, last_word: stopwatch() })
    }

    /// Says these lines in one write, if the house takes it. They have ten seconds to get through.
    pub fn say(&mut self, lines: &str) -> Result<(), String> {
        if lines.is_empty() {
            return Ok(());
        }
        let (start, mut rest) = (stopwatch(), lines.as_bytes());
        // The time limit of a write that waits would begin anew with every part that gets through.
        self.stream.set_nonblocking(true).or(Err(CLOSED))?;
        while !rest.is_empty() {
            match self.stream.write(rest) {
                Ok(count @ 1..) => rest = rest.get(count..).unwrap_or_default(),
                Err(error) if error.kind() == WouldBlock => {
                    if stopwatch() - start >= TEN_SECONDS {
                        return Err("The house does not take what it is told.".to_owned());
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                _ => return Err(CLOSED.to_owned()),
            }
        }
        self.stream.set_nonblocking(false).or(Err(CLOSED))?;
        self.last_word = stopwatch();
        Ok(())
    }

    /// Waits until this moment, or until something has to be done before. It always looks whether
    /// the house is still there, and says `here` when nothing was said for ten seconds.
    pub fn wait(&mut self, until: u64) -> Result<(), String> {
        let (now, silent_until) = (stopwatch(), self.last_word + TEN_SECONDS);
        if now >= silent_until {
            return self.say(HERE);
        }
        let pause = until.min(silent_until).saturating_sub(now).max(1);
        self.stream.set_read_timeout(Some(Duration::from_millis(pause))).or(Err(CLOSED))?;
        match self.stream.read(&mut [0; 64]) {
            // The house has nothing to say to the reader, so even one byte ends the connection.
            Ok(1..) => Err(HOUSE_SPOKE.to_owned()),
            Err(error) if matches!(error.kind(), WouldBlock | Interrupted) => Ok(()),
            _ => Err(CLOSED.to_owned()),
        }
    }
}

/// The user who listens has to be the one that was named, and the owner of the socket.
fn is_the_house(user: u32, owner: u32, named: u32) -> bool {
    user != UNKNOWN && user == owner && user == named
}

#[cfg(test)]
mod tests {
    use super::super::kernel::stopwatch;
    use super::{House, is_the_house};
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    #[test]
    fn a_byte_from_the_house_ends_the_connection() {
        let (stream, mut house_end) = UnixStream::pair().unwrap();
        house_end.write_all(b"no").unwrap();
        let mut house = House { stream, last_word: stopwatch() };
        assert_eq!(
            house.wait(0),
            Err("The house says something, and nobody here listens to it.".to_owned())
        );
    }

    #[test]
    fn the_house_is_the_owner_of_the_socket_and_the_one_that_was_named() {
        let is_ours = |(user, owner, named)| is_the_house(user, owner, named);
        assert_eq!([(990, 990, 990), (0, 0, 0)].map(is_ours), [true; 2]);
        // The last one is a user whom nobody knows.
        let others = [(0, 990, 990), (990, 0, 990), (990, 990, 991), (65_534, 65_534, 65_534)];
        assert_eq!(others.map(is_ours), [false; 4]);
    }
}
