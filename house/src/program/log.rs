//! The log, for the journal of the machine. No session, no name, no id, no way and nothing from outside gets into it.

use super::unbroken;
use house::door::No;
use house::heard::Moment;
use house::inside::Trouble;
use house::passkey::Why;
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Mutex, Once};
use std::time::Duration;
use std::{process, thread};

/// Between two lines that say the same.
const PAUSE: Moment = 60_000;

/// The one sentence of a program that ends. It goes past the queue. Whoever reads the log has half a second for it, and
/// then the program ends, whatever has become of the sentence.
pub fn ends(sentence: &str) -> ! {
    // Many threads can come here at the same moment, and only the first one speaks.
    static FIRST: Once = Once::new();
    let line = format!("{sentence}\n");
    // Only a thread of its own waits for whoever reads the log. When the machine gives none, the sentence is lost.
    let writes = move || {
        let _ = io::stderr().write_all(line.as_bytes());
        process::exit(1)
    };
    FIRST.call_once(|| drop(thread::Builder::new().spawn(writes)));
    // This asks no clock, because a clock that has failed can be the reason for the end.
    thread::sleep(Duration::from_millis(500));
    process::exit(1)
}

pub struct Log {
    /// To the one thread that writes. Whoever reads the log can hold up that thread and nobody else.
    lines: SyncSender<String>,
    /// When each sentence has last got a line.
    told: Mutex<BTreeMap<&'static str, Moment>>,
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

    /// The same sentence gets one line in a minute at most.
    pub fn tell(&self, sentence: &'static str, now: Moment) {
        if self.is_due(sentence, now) {
            self.say(sentence);
        }
    }

    /// Two threads can come here in another order than their moments, so `now` can lie before the last line.
    fn is_due(&self, sentence: &'static str, now: Moment) -> bool {
        let mut told = unbroken(self.told.lock());
        let is_due = told.get(sentence).is_none_or(|last| now.saturating_sub(*last) >= PAUSE);
        if is_due {
            told.insert(sentence, now);
        }
        is_due
    }
}

/// Whoever has asked never hears why it was a no. That somebody has not signed in is nothing for the log.
pub fn about_a_no(no: No) -> Option<&'static str> {
    Some(match no {
        No::SignedOut => return None,
        No::Form => "A question at the door had another form.",
        No::NotFromUs => "A question at the door came from another page.",
        No::NotTheOwner => {
            "Somebody has asked for what only the owner may do, or the last yes of the owner is too old."
        }
        No::NoTicket => "A ticket at the door was not there any more.",
        No::NoLink => "A link was used that is dead, or that was used already.",
        No::NoPerson => "The owner has named somebody who is not there.",
        No::NoKey => "Somebody has signed with a key that does not count here.",
        No::TooMany => "The door is asked too much. Not everybody gets an answer.",
        No::LastKey => "The last key of the owner stays, because nobody could get in any more.",
        No::Passkey(Why::CountDoesNotGrow) => "The count of a key did not grow. Two devices may have the same key.",
        No::Passkey(Why::KnownAlready) => "A device has brought a key that is known already.",
        No::Passkey(_) => "What a device has signed was not right.",
    })
}

pub fn about(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::NoClock => "The clock of this machine was not set, or it went back. Nobody gets an answer.",
        Trouble::NotKept => "The book could not be written. Nobody gets an answer until it can.",
        Trouble::NoPlace => "There was no place for one more open line.",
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
    fn each_sentence_gets_one_line_in_a_minute() {
        let told = Log::opens(io::sink()).unwrap();
        for (now, is_due) in [(5, true), (5, false), (4, false), (60_004, false), (60_005, true), (60_006, false)] {
            assert_eq!(told.is_due("one", now), is_due, "at {now}");
        }
        assert!(told.is_due("another", 60_006), "each one has a minute of its own");
    }
}
