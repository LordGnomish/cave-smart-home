//! The log, for the journal of the machine. No session, no name, no id, no way and nothing from outside gets into it.

use super::unbroken;
use house::heard::Moment;
use house::inside::Trouble;
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::Mutex;

/// Between two lines about the same kind of trouble.
const PAUSE: Moment = 60_000;

/// One line. When nobody takes it, the house goes on without a log.
pub fn say(line: &str) {
    let _ = io::stderr().write_all(format!("{line}\n").as_bytes());
}

/// When each kind of trouble has last got a line.
#[derive(Default)]
pub struct Told(Mutex<BTreeMap<Trouble, Moment>>);

impl Told {
    pub fn tell(&self, troubles: Vec<Trouble>, now: Moment) {
        for trouble in troubles.into_iter().filter(|trouble| self.is_due(*trouble, now)) {
            say(match trouble {
                Trouble::NoClock => "The clock of this machine was not set, or it went back. Nobody gets an answer.",
                Trouble::NotKept => "The book could not be written. Nobody gets an answer until it can.",
                Trouble::NoPlace => "There was no place for one more open line.",
            });
        }
    }

    /// Two threads can come here in another order than their moments, so `now` can lie before the last line.
    fn is_due(&self, trouble: Trouble, now: Moment) -> bool {
        let mut told = unbroken(self.0.lock());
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

    #[test]
    fn each_kind_of_trouble_gets_one_line_in_a_minute() {
        let told = Told::default();
        for (now, is_due) in [(5, true), (5, false), (4, false), (60_004, false), (60_005, true), (60_006, false)] {
            assert_eq!(told.is_due(Trouble::NoClock, now), is_due, "at {now}");
        }
        assert!(told.is_due(Trouble::NotKept, 60_006), "each kind has a minute of its own");
    }
}
