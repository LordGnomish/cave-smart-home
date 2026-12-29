//! One open line of the contract `cave-home-2`: which word goes out on it, and when.
//! Every moment is handed in, and [`decisions::answer`] is asked before every word.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use decisions::answer::OnTheLine;

use crate::heard::Moment;
use crate::home::is_id;

const HERE_EVERY: Moment = 15_000; // from one `here` that went out to the next
const CHANGED_EVERY: Moment = 500; // that must go by before the next `changed`
const OPEN_IN_HOUSE: usize = 16; // open lines of the whole house
const OPEN_FOR_SESSION: usize = 4; // open lines of one session
const ROOMS_IN_HOME: usize = 64; // more than that no home has

/// What comes on the open line now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Next {
    /// This word goes out now.
    Say(String),
    /// No word is due now; at this moment one is due if nothing else changes.
    WaitUntil(Moment),
    /// The line has ended.
    End,
}

/// One open line of the contract `cave-home-2`.
#[derive(Debug)]
pub struct Line {
    last: Moment,
    next_here: Moment,
    last_changed: Option<Moment>,
    changed: BTreeSet<String>,
    ended: bool,
}

impl Line {
    /// The line opens at this moment; the first `here` is due at once.
    pub fn opens(now: Moment) -> Line {
        Line { last: now, next_here: now, last_changed: None, changed: BTreeSet::new(), ended: false }
    }

    /// A screen would show something else in this room from now on. The house hands in rooms of its home, so never more
    /// than 64. What is no id does not get into a word.
    pub fn changes(&mut self, room: &str) {
        if !self.ended && is_id(room) && self.changed.len() < ROOMS_IN_HOME {
            self.changed.insert(room.to_string());
        }
    }

    /// What comes on the line now. `may(None)` asks about the line itself, `may(Some(room))`
    /// about one room.
    pub fn next(&mut self, now: Moment, may: &dyn Fn(Option<&str>) -> OnTheLine) -> Next {
        if self.ended {
            return Next::End;
        }
        let now = now.max(self.last);
        self.last = now;
        if may(None) != OnTheLine::Say {
            self.ended = true;
            return Next::End;
        }
        if now >= self.next_here {
            // After the largest number there is no next word, so the line ends there.
            let Some(next) = now.checked_add(HERE_EVERY) else {
                self.ended = true;
                return Next::End;
            };
            self.next_here = next;
            return Next::Say(here_word());
        }
        if let Some(coming) = self.take_changed(now, may) {
            return coming;
        }
        Next::WaitUntil(self.earliest_due())
    }

    /// Whether a `changed` is due now: a room has changed, and 500 have gone by since the
    /// last `changed` went out. The first one does not wait.
    fn changed_is_due(&self, now: Moment) -> bool {
        if self.changed.is_empty() {
            return false;
        }
        let Some(last) = self.last_changed else {
            return true;
        };
        now >= last.saturating_add(CHANGED_EVERY)
    }

    /// Ask about each changed room, then give out one `changed` word. `None` when no word
    /// comes out now: none is due, or no room is left for it.
    fn take_changed(&mut self, now: Moment, may: &dyn Fn(Option<&str>) -> OnTheLine) -> Option<Next> {
        if !self.changed_is_due(now) {
            return None;
        }
        let rooms: Vec<String> = self.changed.iter().cloned().collect();
        let mut said: Vec<String> = Vec::new();
        for room in rooms {
            match may(Some(room.as_str())) {
                OnTheLine::Say => said.push(room),
                OnTheLine::LeaveOut => {}
                OnTheLine::EndTheLine => {
                    self.ended = true;
                    self.changed.clear();
                    return Some(Next::End);
                }
            }
        }
        self.changed.clear();
        if said.is_empty() {
            return None;
        }
        self.last_changed = Some(now);
        Some(Next::Say(changed_word(&said)))
    }

    /// The earliest moment at which a word is due if nothing else changes.
    fn earliest_due(&self) -> Moment {
        match self.last_changed {
            Some(last) if !self.changed.is_empty() => self.next_here.min(last.saturating_add(CHANGED_EVERY)),
            _ => self.next_here,
        }
    }
}

/// The `here` word, byte for byte.
fn here_word() -> String {
    String::from("event: here\ndata: {}\n\n")
}

/// The `changed` word for these rooms, byte for byte: by id, each once, no escape needed.
fn changed_word(rooms: &[String]) -> String {
    let mut word = String::from("event: changed\ndata: {\"rooms\":[");
    for (i, room) in rooms.iter().enumerate() {
        if i > 0 {
            word.push(',');
        }
        word.push('"');
        word.push_str(room);
        word.push('"');
    }
    word.push_str("]}\n\n");
    word
}

/// The open lines of the whole house, and how many of them each session has.
#[derive(Clone, Default)]
pub struct Places(Arc<Mutex<BTreeMap<String, usize>>>);

impl Places {
    /// A house without open lines.
    pub fn new() -> Places {
        Places::default()
    }

    /// A place for one more line of this session, when fewer than 16 lines are open in the house and fewer than 4 for
    /// this session. The place is free again when its owner lets go of it, however the line has ended.
    pub fn take(&self, session: &str) -> Option<Place> {
        let mut open = self.open();
        let mine = open.get(session).copied().unwrap_or(0);
        if open.values().sum::<usize>() >= OPEN_IN_HOUSE || mine >= OPEN_FOR_SESSION {
            return None;
        }
        open.insert(session.to_string(), mine + 1);
        Some(Place { of: self.clone(), session: session.to_string() })
    }

    /// A thread that has stopped in the middle leaves the numbers right, because each change is one step.
    fn open(&self) -> MutexGuard<'_, BTreeMap<String, usize>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl fmt::Debug for Places {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Places").field("open", &self.open().values().sum::<usize>()).finish()
    }
}

/// The place of one open line in its house. It cannot be copied, and gives itself back exactly once.
#[must_use]
pub struct Place {
    of: Places,
    session: String,
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut open = self.of.open();
        match open.get(&self.session).copied() {
            Some(mine) if mine > 1 => open.insert(self.session.clone(), mine - 1),
            _ => open.remove(&self.session),
        };
    }
}

impl fmt::Debug for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Place")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(_: Option<&str>) -> OnTheLine {
        OnTheLine::Say
    }

    fn changed(rooms: &[&str]) -> String {
        let rooms: Vec<String> = rooms.iter().map(|room| (*room).to_string()).collect();
        changed_word(&rooms)
    }

    #[test]
    fn a_now_before_an_earlier_one_counts_as_the_earlier_one() {
        let mut line = Line::opens(1000);
        assert_eq!(line.next(2000, &say), Next::Say(here_word()));
        line.changes("room-1");
        // 1500 lies before 2000, so this call counts as 2000.
        assert_eq!(line.next(1500, &say), Next::Say(changed(&["room-1"])));
        line.changes("room-2");
        // The changed went out at 2000, so the next is not due before 2500.
        assert_eq!(line.next(2400, &say), Next::WaitUntil(2500));
    }

    #[test]
    fn a_place_is_free_again_for_the_same_session_and_changes_no_other() {
        let (places, other_house) = (Places::new(), Places::new());
        let first = places.take("session-a").expect("the first line");
        let others: Vec<_> = (0..4).map(|_| places.take("session-b")).collect();
        let elsewhere = other_house.take("session-b");
        drop((first, elsewhere));
        assert!(others.iter().all(Option::is_some));
        assert!(places.take("session-b").is_none());
        let again: Vec<_> = (0..5).map(|_| places.take("session-a")).collect();
        assert_eq!(again.iter().flatten().count(), 4);
        let shown = format!("{places:?} {again:?}");
        assert!(shown.contains('8') && !shown.contains("session"), "{shown}");
        // A thread that stops with a line in its hands gives the place back too.
        let theirs = places.clone();
        let stops = std::thread::spawn(move || {
            let _line = theirs.take("session-c").expect("a place");
            panic!("this thread stops, and that is meant so");
        });
        assert!(stops.join().is_err());
        assert!(format!("{places:?}").contains('8'));
    }

    #[test]
    fn a_stopwatch_at_its_largest_number_ends_the_line() {
        let mut line = Line::opens(u64::MAX - HERE_EVERY);
        assert_eq!(line.next(0, &say), Next::Say(here_word()));
        assert_eq!(line.next(u64::MAX, &say), Next::End);
        assert_eq!(line.next(u64::MAX, &say), Next::End);
    }

    #[test]
    fn what_is_no_room_of_a_home_does_not_get_into_a_word() {
        let mut line = Line::opens(0);
        assert_eq!(line.next(0, &say), Next::Say(here_word()));
        for odd in ["", "Room", "room 1", "a\"],\n\nevent: x", &"r".repeat(65)] {
            line.changes(odd);
        }
        assert_eq!(line.next(1, &say), Next::WaitUntil(HERE_EVERY));
        (0..70).for_each(|number| line.changes(&format!("room-{number:02}")));
        let Next::Say(word) = line.next(1, &say) else { panic!("a word is due") };
        assert_eq!(word.matches("room-").count(), 64);
    }
}
