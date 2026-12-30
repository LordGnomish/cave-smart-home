//! Everything that the house knows, and one step for each question. The program around it has one [`Inside`] under one
//! lock, so nothing can change between the look at the session and the answer.

use crate::book::{Book, Found};
use crate::heard::{Heard, Moment, Report, Taken, Why};
use crate::home::Home;
use crate::line::{Line, Next, Place, Places};
use crate::question::{Address, Asked, Head};
use crate::wire::Kind;
use crate::{question, says};
use decisions::answer::{self, Decision, OnTheLine, Right};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::fmt;

/// By how much the time on the disk may differ from the one that the house believes, when it answers. The program keeps the
/// book once a minute, so this is only reached when the clock jumps or when the program was away for a while.
const MOST_APART: u64 = 120_000;

/// The stopwatch that nobody can set, and the time that the machine shows once it was set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Clocks {
    pub stopwatch: Moment,
    pub machine: Option<u64>,
}

/// What goes out after a question: all of it at once, or the number of a line that is open from now on.
#[derive(Clone, PartialEq, Eq)]
pub enum Said {
    Whole { status: u16, kind: Kind, body: Vec<u8> },
    Line(u64),
}

impl fmt::Debug for Said {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Whole { status, kind, body } => formatter
                .debug_struct("Whole")
                .field("status", status)
                .field("kind", kind)
                .field("bytes", &body.len())
                .finish(),
            Self::Line(number) => formatter.debug_tuple("Line").field(number).finish(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Trouble {
    NoClock,
    NotKept,
    NoPlace,
}

struct OpenLine {
    line: Line,
    _place: Place,
    mark: String,
    tied: Option<Box<dyn Send>>,
}

pub struct Inside {
    address: Address,
    home: Home,
    book: Book,
    keep: Box<dyn FnMut(&str) -> bool + Send>,
    heard: Heard,
    places: Places,
    lines: HashMap<u64, OpenLine>,
    next_line: u64,
    /// The last text of the book is not surely on the disk. Until it is, nothing is answered.
    behind: bool,
    /// The time in the last text that is surely on the disk.
    kept: u64,
    troubles: BTreeSet<Trouble>,
}

impl fmt::Debug for Inside {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Inside { .. }")
    }
}

impl Inside {
    /// The book is the one that stands on the disk.
    pub fn new(address: Address, home: Home, book: Book, keep: Box<dyn FnMut(&str) -> bool + Send>) -> Inside {
        let kept = book.latest();
        Self {
            address,
            home,
            book,
            keep,
            heard: Heard::new(),
            places: Places::new(),
            lines: HashMap::new(),
            next_line: 1,
            behind: false,
            kept,
            troubles: BTreeSet::new(),
        }
    }

    /// One question. When it finds a session that is over, that is on the disk before anybody hears of it. When a session
    /// was last used goes there once a minute. What gets lost of that after a crash only makes a session shorter. The time
    /// itself is there, too. Otherwise a session that is over could come back after a crash, with a clock that went back.
    pub fn asked(&mut self, head: &Head<'_>, clocks: Clocks) -> Said {
        if !self.read_clock(clocks) {
            return empty(503);
        }
        if self.behind && !self.keep_book() {
            return empty(503);
        }

        let parsed = question::read(head, &self.address);
        let mark = parsed.session.as_deref().map(mark_of);
        let found = self.book.finds(mark.as_deref(), parsed.from_us);
        let shape = self.shape(parsed.asked.as_ref(), &found);
        let decision = self.book.may_answer(&found, shape);
        if !self.write_down(&found) {
            return empty(503);
        }
        self.lets_go_of_lines();

        match (decision, parsed.asked.as_ref()) {
            (Decision::SignedOut, _) => empty(401),
            (Decision::NotAllowed, _) => empty(403),
            (Decision::WrongForm, _) => empty(400),
            (Decision::Answer, Some(Asked::Values { ask, room })) => {
                let may_see = |room: &str| self.sees(&found, room);
                let body = says::values(&self.home, &self.heard, clocks.stopwatch, room.as_deref(), ask, &may_see);
                json(body)
            }
            (Decision::Answer, Some(Asked::Names { ask })) => {
                let may_see = |room: &str| self.sees(&found, room);
                json(says::names(&self.home, ask, &may_see))
            }
            (Decision::Answer, Some(Asked::Line)) => self.open_line(mark.as_deref(), clocks.stopwatch),
            (Decision::Answer, None) => empty(400),
        }
    }

    /// What comes on an open line now. Before each word the decision is asked anew. All lines end at the moment at which no
    /// clock counts or the disk says no, whoever has noticed it, and none of them comes back.
    pub fn word(&mut self, number: u64, clocks: Clocks) -> Next {
        if !self.read_clock(clocks) || (self.behind && !self.keep_book()) {
            return Next::End;
        }
        let Some(open) = self.lines.get_mut(&number).filter(|open| open.tied.is_some()) else {
            return Next::End;
        };
        let found = self.book.finds(Some(&open.mark), true);
        let book = &self.book;
        let home = &self.home;
        let may = |room: Option<&str>| {
            let right = match room {
                None => Right::MaySee,
                Some(room) => book.right(&found, room, home.has_room(room)),
            };
            book.may_say(&found, right)
        };
        let next = open.line.next(clocks.stopwatch, &may);
        if next == Next::End {
            self.end_line(number);
        }
        next
    }

    /// Ties something to an open line, and before that the line says nothing. It is dropped in the same step in which the
    /// line ends, whoever ends it. So its connection can end there, and a word that was taken before does not go out
    /// afterwards.
    pub fn ties(&mut self, number: u64, thing: Box<dyn Send>) {
        if let Some(open) = self.lines.get_mut(&number) {
            open.tied = Some(thing);
        }
    }

    /// The client of a line is gone.
    pub fn ends(&mut self, number: u64, clocks: Clocks) {
        self.read_clock(clocks);
        self.end_line(number);
    }

    /// A word of a device. After `true` the open lines have something to say.
    pub fn hears(&mut self, report: Report, now: Moment) -> bool {
        let thing = report.thing.clone();
        let taken = self.heard.hears(&self.home, report, now);
        self.tell_lines(taken, &thing)
    }

    pub fn doubts(&mut self, thing: &str, why: Why, at: Moment, now: Moment) -> bool {
        let taken = self.heard.doubts(&self.home, thing, why, at, now);
        self.tell_lines(taken, thing)
    }

    /// Once a minute, and at the end of the program.
    pub fn keeps(&mut self, clocks: Clocks) -> bool {
        self.read_clock(clocks);
        self.keep_book()
    }

    /// What has gone wrong since the last call, for the log.
    pub fn troubles(&mut self) -> Vec<Trouble> {
        std::mem::take(&mut self.troubles).into_iter().collect()
    }

    fn shape(&self, asked: Option<&Asked>, found: &Found) -> Option<answer::Question> {
        Some(match asked? {
            Asked::Values { room: Some(room), .. } => {
                let right = self.book.right(found, room, self.home.has_room(room));
                answer::Question::Room(right)
            }
            Asked::Values { room: None, .. } => answer::Question::Home,
            Asked::Names { .. } => answer::Question::Names,
            Asked::Line => answer::Question::Line,
        })
    }

    fn sees(&self, found: &Found, room: &str) -> bool {
        self.book.sees(found, room, self.home.has_room(room))
    }

    fn open_line(&mut self, mark: Option<&str>, now: Moment) -> Said {
        let Some(mark) = mark else {
            return empty(503);
        };
        let Some(place) = self.places.take(mark) else {
            self.troubles.insert(Trouble::NoPlace);
            return empty(503);
        };
        let Some(next) = self.next_line.checked_add(1) else {
            return empty(503);
        };
        let number = self.next_line;
        self.next_line = next;
        let open = OpenLine { line: Line::opens(now), _place: place, mark: mark.to_owned(), tied: None };
        self.lines.insert(number, open);
        Said::Line(number)
    }

    /// Whoever is not signed in any more has no open line either, from the step on that has found it out.
    fn lets_go_of_lines(&mut self) {
        let book = &self.book;
        self.lines.retain(|_, open| {
            let found = book.finds(Some(&open.mark), true);
            book.may_say(&found, Right::MaySee) == OnTheLine::Say
        });
    }

    /// The end of a line is a use of its session, too.
    fn end_line(&mut self, number: u64) {
        let Some(open) = self.lines.remove(&number) else {
            return;
        };
        let found = self.book.finds(Some(&open.mark), true);
        self.write_down(&found);
    }

    fn write_down(&mut self, found: &Found) -> bool {
        if self.book.writes_down(found) { self.keep_book() } else { true }
    }

    fn tell_lines(&mut self, taken: Taken, thing: &str) -> bool {
        if taken != Taken::New {
            return false;
        }
        let room = self.home.room_of(thing).map(str::to_owned);
        if let Some(room) = room {
            for open in self.lines.values_mut() {
                open.line.changes(&room);
            }
        }
        true
    }

    fn keep_book(&mut self) -> bool {
        let text = self.book.write();
        let kept = (self.keep)(&text);
        self.behind = !kept;
        if kept {
            self.kept = self.book.latest();
        } else {
            self.troubles.insert(Trouble::NotKept);
            self.lines.clear();
        }
        kept
    }

    fn read_clock(&mut self, clocks: Clocks) -> bool {
        let Some(time) = self.book.time(clocks.machine) else {
            self.troubles.insert(Trouble::NoClock);
            self.lines.clear();
            return false;
        };
        self.behind |= time.abs_diff(self.kept) > MOST_APART;
        true
    }
}

fn json(body: Vec<u8>) -> Said {
    Said::Whole { status: 200, kind: Kind::Json, body }
}

fn empty(status: u16) -> Said {
    Said::Whole { status, kind: Kind::Nothing, body: Vec::new() }
}

fn mark_of(word: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut mark = String::with_capacity(64);
    for byte in Sha256::digest(word.as_bytes()) {
        mark.push(char::from(HEX[usize::from(byte >> 4)]));
        mark.push(char::from(HEX[usize::from(byte & 15)]));
    }
    mark
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    const WORD: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    const ROOM_NAME: &str = "private-room-name";

    fn house() -> Inside {
        let home =
            Home::read(r#"{"site":"site","rooms":[{"id":"room","name":"private-room-name"}],"things":[]}"#).unwrap();
        let text = format!(
            "{{\"form\":\"house-book-1\",\"latest\":1000000,\"people\":[{{\"id\":\"person\",\"owner\":true,\"rooms\":null,\"key_taken_away\":null}}],\"sessions\":[{{\"mark\":\"{}\",\"person\":\"person\",\"began\":0,\"last_used\":0,\"closed\":false,\"last_yes\":null}}]}}",
            mark_of(WORD)
        );
        let book = Book::read(&text).unwrap();
        let address = Address::new("https://house.test").unwrap();
        Inside::new(address, home, book, Box::new(|_| true))
    }

    #[test]
    fn debug_never_contains_a_room_name() {
        let inside = house();
        assert_eq!(format!("{inside:?}"), "Inside { .. }");
        let said = Said::Whole { status: 200, kind: Kind::Json, body: ROOM_NAME.as_bytes().to_vec() };
        let printed = format!("{said:?}");
        assert!(!printed.contains(ROOM_NAME));
        assert!(printed.contains("200") && printed.contains("Json") && printed.contains("17"));
    }

    #[test]
    fn session_word_marks() {
        assert_eq!(mark_of(WORD), "0f007385b6f9d4b7eeb2748605afe1a984a0a3bfa3f014d09e2a784ce9e5cd1a");
        assert_eq!(
            mark_of("abcdefghijklmnopqrstuvwxyz-ABCDEFGHIJ_01234"),
            "df70eb7107a2cd214361b2e5a6fd1ddda3ce756c76c803952ecbd7215e2f0f6b"
        );
    }

    #[test]
    fn ended_line_releases_place_mark_and_number() {
        let mut inside = house();
        let cookie = format!("__Host-cave={WORD}");
        let headers: [(&str, &[u8]); 3] =
            [("host", b"house.test"), ("origin", b"https://house.test"), ("cookie", cookie.as_bytes())];
        let head = Head { method: "GET", target: "/api/home/v2/changes", headers: &headers };
        let clocks = Clocks { stopwatch: 1, machine: Some(1_000_000) };
        let number = match inside.asked(&head, clocks) {
            Said::Line(number) => number,
            other => panic!("unexpected answer: {other:?}"),
        };
        let session_mark = mark_of(WORD);
        assert!(inside.lines.values().any(|open| open.mark.as_str() == session_mark));

        inside.ends(number, clocks);

        assert!(!inside.lines.contains_key(&number));
        assert!(inside.lines.values().all(|open| open.mark != session_mark));
        assert_eq!(format!("{:?}", inside.places), "Places { open: 0 }");
        assert_eq!(inside.word(number, clocks), Next::End);
        assert_eq!(inside.asked(&head, clocks), Said::Line(2));
    }

    #[test]
    fn what_is_tied_to_a_line_goes_in_the_step_that_ends_it() {
        struct Tied(Arc<AtomicBool>);
        impl Drop for Tied {
            fn drop(&mut self) {
                self.0.store(true, Relaxed);
            }
        }
        const MONTH: u64 = 30 * 24 * 60 * 60 * 1_000;
        let other = "B".repeat(43);
        let people = ["one", "two"]
            .map(|id| format!(r#"{{"id":"{id}","owner":{},"rooms":null,"key_taken_away":null}}"#, id == "one"));
        // The first one was here last at the beginning, and the second one a day later.
        let sessions = [(WORD, "one", 0), (&other, "two", MONTH / 30)].map(|(word, person, used)| {
            format!(
                r#"{{"mark":"{}","person":"{person}","began":0,"last_used":{used},"closed":false,"last_yes":null}}"#,
                mark_of(word)
            )
        });
        let book = format!(
            r#"{{"form":"house-book-1","latest":{},"people":[{}],"sessions":[{}]}}"#,
            MONTH / 30,
            people.join(","),
            sessions.join(",")
        );
        let mut inside = Inside { book: Book::read(&book).unwrap(), ..house() };
        let asks = |inside: &mut Inside, word: &str, at: u64| {
            let cookie = format!("__Host-cave={word}");
            let headers: [(&str, &[u8]); 3] =
                [("host", b"house.test"), ("origin", b"https://house.test"), ("cookie", cookie.as_bytes())];
            let head = Head { method: "GET", target: "/api/home/v2/changes", headers: &headers };
            inside.asked(&head, Clocks { stopwatch: 1, machine: Some(at) })
        };
        let gone = [WORD, &other].map(|word| {
            // This opens the line without a use of the session: the place in the house is made by hand.
            let gone = Arc::new(AtomicBool::new(false));
            let Said::Line(number) = inside.open_line(Some(&mark_of(word)), 1) else { panic!("there is a place") };
            assert_eq!(
                inside.word(number, Clocks { stopwatch: 1, machine: Some(MONTH - 1) }),
                Next::End,
                "nothing is tied yet"
            );
            inside.ties(number, Box::new(Tied(gone.clone())));
            gone
        });
        let is_gone = || [gone[0].load(Relaxed), gone[1].load(Relaxed)];
        assert_eq!((asks(&mut inside, &other, MONTH - 1), is_gone()), (Said::Line(3), [false, false]));
        // Somebody else asks one millisecond later, and the first session is over by then.
        assert_eq!((asks(&mut inside, &other, MONTH), is_gone()), (Said::Line(4), [true, false]));
        assert_eq!((asks(&mut inside, WORD, MONTH), is_gone()), (empty(401), [true, false]));
        inside.keep = Box::new(|_| false);
        assert!(!inside.keeps(Clocks { stopwatch: 1, machine: Some(MONTH) }));
        assert_eq!(is_gone(), [true, true], "the disk says no, so all lines end");
        let late = Arc::new(AtomicBool::new(false));
        inside.ties(1, Box::new(Tied(late.clone())));
        assert!(late.load(Relaxed), "it comes too late for a line that has ended already");
    }
}
