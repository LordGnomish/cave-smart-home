//! One open line of the contract `cave-home-2`: which word goes out on it, and when.
//! Every moment is handed in, and [`decisions::answer`] is asked before every word.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use decisions::answer::OnTheLine;

use crate::heard::Moment;

const HERE_EVERY: Moment = 15_000; // from one `here` that went out to the next
const CHANGED_EVERY: Moment = 500; // that must go by before the next `changed`
const OPEN_IN_HOUSE: usize = 16; // open lines of the whole house
const OPEN_FOR_SESSION: usize = 4; // open lines of one session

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

    /// A screen would show something else in this room from now on.
    pub fn changes(&mut self, room: &str) {
        if self.ended {
            return;
        }
        self.changed.insert(room.to_string());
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
            self.next_here = now.saturating_add(HERE_EVERY);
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
#[derive(Default)]
pub struct Places {
    open: usize,
    per_session: BTreeMap<String, usize>,
}

impl Places {
    /// A house without open lines.
    pub fn new() -> Places {
        Places::default()
    }

    /// A place for one more line of this session, when fewer than 16 lines are open in the
    /// house and fewer than 4 for this session.
    pub fn take(&mut self, session: &str) -> Option<Place> {
        let mine = self.per_session.get(session).copied().unwrap_or(0);
        if self.open >= OPEN_IN_HOUSE || mine >= OPEN_FOR_SESSION {
            return None;
        }
        self.open += 1;
        self.per_session.insert(session.to_string(), mine + 1);
        Some(Place(session.to_string()))
    }

    /// Give this place back. That uses it up, so the same line never counts twice.
    pub fn give_back(&mut self, place: Place) {
        let Some(mine) = self.per_session.get_mut(&place.0) else {
            return;
        };
        *mine -= 1;
        self.open -= 1;
        if *mine == 0 {
            self.per_session.remove(&place.0);
        }
    }
}

/// The place of one open line. It has no `Clone`, so nobody gives it back twice.
#[must_use]
pub struct Place(String);

impl fmt::Debug for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Place")
    }
}

impl fmt::Debug for Places {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Places").field("open", &self.open).finish()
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
    fn a_place_given_back_is_there_for_the_same_session_and_changes_no_other() {
        let mut places = Places::new();
        let first = places.take("session-a").expect("the first line");
        let others: Vec<_> = (0..4).map(|_| places.take("session-b")).collect();
        places.give_back(first);
        assert!(others.iter().all(Option::is_some));
        assert!(places.take("session-b").is_none());
        let again: Vec<_> = (0..5).map(|_| places.take("session-a")).collect();
        assert_eq!(again.iter().flatten().count(), 4);
        let shown = format!("{places:?} {again:?}");
        assert!(shown.contains('8') && !shown.contains("session"), "{shown}");
    }

    #[test]
    fn a_stopwatch_near_its_largest_number_keeps_going() {
        let top = u64::MAX;
        let mut line = Line::opens(top);
        assert_eq!(line.next(top, &say), Next::Say(here_word()));
        line.changes("room-1");
        // 15000 past the largest number cannot be counted; nothing stops.
        assert_eq!(line.next(top, &say), Next::Say(here_word()));
        let end = |_: Option<&str>| OnTheLine::EndTheLine;
        assert_eq!(line.next(top, &end), Next::End);
        line.changes("room-2");
        assert_eq!(line.next(top, &say), Next::End);
    }
}
