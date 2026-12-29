//! The log, for the journal of the machine. No session, no name, no id, no way and nothing from outside gets into it.

use super::unbroken;
use house::heard::Moment;
use house::inside::Trouble;
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::Mutex;
use std::sync::mpsc::{self, SyncSender};
use std::{process, thread};

/// Between two lines about the same kind of trouble.
const PAUSE: Moment = 60_000;

/// The one sentence of a program that ends. It goes past the queue and waits until somebody has taken it.
pub fn ends(sentence: &str) -> ! {
    let _ = io::stderr().write_all(format!("{sentence}\n").as_bytes());
    process::exit(1)
}

pub struct Log {
    /// To the one thread that writes. Whoever reads the log can hold up that thread and nobody else.
    lines: SyncSender<String>,
    /// When each kind of trouble has last got a line.
    told: Mutex<BTreeMap<Trouble, Moment>>,
}

impl Log {
    pub fn opens(mut to: impl Write + Send + 'static) -> io::Result<Log> {
        // 16 lines can wait. When nobody takes a line, the house goes on without a log.
        let (lines, waiting) = mpsc::sync_channel(16);
        let writes = move || waiting.iter().for_each(|line: String| drop(to.write_all(line.as_bytes())));
        thread::Builder::new().spawn(writes)?;
        Ok(Log { lines, told: Mutex::default() })
    }

    /// It never waits. A line that finds no room is lost.
    pub fn say(&self, line: &str) {
        let _ = self.lines.try_send(format!("{line}\n"));
    }

    pub fn tell(&self, troubles: Vec<Trouble>, now: Moment) {
        for trouble in troubles.into_iter().filter(|trouble| self.is_due(*trouble, now)) {
            self.say(match trouble {
                Trouble::NoClock => "The clock of this machine was not set, or it went back. Nobody gets an answer.",
                Trouble::NotKept => "The book could not be written. Nobody gets an answer until it can.",
                Trouble::NoPlace => "There was no place for one more open line.",
            });
        }
    }

    /// Two threads can come here in another order than their moments, so `now` can lie before the last line.
    fn is_due(&self, trouble: Trouble, now: Moment) -> bool {
        let mut told = unbroken(self.told.lock());
        let is_due = told.get(&trouble).is_none_or(|last| now.saturating_sub(*last) >= PAUSE);
        if is_due {
            told.insert(trouble, now);
        }
        is_due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Read, os::unix::net::UnixStream, time::Duration};

    #[test]
    fn a_line_that_finds_no_room_is_lost_and_nobody_waits() {
        // The journal gives such a socket to a program, too. It does not take a line of that length at once.
        let (mut reads, journal) = UnixStream::pair().unwrap();
        let (log, long) = (Log::opens(journal).unwrap(), "a".repeat(1_000_000));
        reads.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        log.say(&long);
        reads.read_exact(&mut [0]).expect("the thread writes the first line, and is held up there");
        let (tells, hears) = mpsc::channel::<()>();
        let reads_later = thread::spawn(move || {
            let _ = hears.recv_timeout(Duration::from_secs(5));
            io::read_to_string(reads).unwrap().lines().count()
        });
        (0..100).for_each(|_| log.say(&long));
        drop((log, tells));
        assert_eq!(reads_later.join().unwrap(), 1 + 16, "whoever waits loses no line");
    }

    #[test]
    fn each_kind_of_trouble_gets_one_line_in_a_minute() {
        let told = Log::opens(io::sink()).unwrap();
        for (now, is_due) in [(5, true), (5, false), (4, false), (60_004, false), (60_005, true), (60_006, false)] {
            assert_eq!(told.is_due(Trouble::NoClock, now), is_due, "at {now}");
        }
        assert!(told.is_due(Trouble::NotKept, 60_006), "each kind has a minute of its own");
    }
}
