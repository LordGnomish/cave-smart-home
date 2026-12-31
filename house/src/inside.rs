//! Everything that the house knows, and one step for each question. The program around it has one [`Inside`] under one
//! lock, so nothing can change between the look at the session and the answer.

use crate::book_2::{Book, Found};
use crate::door::{Cookie, Door, Knock, No, Reply};
use crate::forms::mark as mark_of;
use crate::heard::{Heard, Moment, Report, Taken, Why};
use crate::home::Home;
use crate::line::{Line, Next, Place, Places};
use crate::question::{Address, Asked, Head};
use crate::well::{Watched, Well};
use crate::wire::Kind;
use crate::{question, says};
use decisions::answer::{self, Decision, OnTheLine, Right};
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
    door: Door,
    keep: Box<dyn FnMut(&str) -> bool + Send>,
    heard: Heard,
    watched: Watched,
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
    pub fn new(
        address: Address,
        home: Home,
        book: Book,
        door: Door,
        keep: Box<dyn FnMut(&str) -> bool + Send>,
    ) -> Inside {
        let kept = book.latest();
        Self {
            address,
            home,
            book,
            door,
            keep,
            heard: Heard::new(),
            watched: Watched::new(&[]),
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

    /// One question at the door. Whoever has not signed in is measured first. What the door has changed is on the disk
    /// before anybody hears of it, and whoever is not signed in any more after it has no open line either.
    pub fn knocks(&mut self, knock: Knock<'_>, clocks: Clocks) -> Reply {
        if !self.read_clock(clocks) || (self.behind && !self.keep_book()) {
            return not_now(None);
        }
        let mark = knock.session.map(mark_of);
        let found = self.book.finds(mark.as_deref(), knock.from_us);
        if self.book.session_of(&found).is_none() && !self.door.lets(knock.address, clocks.stopwatch) {
            return not_now(Some(No::TooMany));
        }
        let reply = self.door.knocks(&mut self.book, knock, clocks.stopwatch);
        if reply.keeps && !self.keep_book() {
            return not_now(None);
        }
        self.lets_go_of_lines();
        reply
    }

    /// The link for the very first person, made at the machine itself. `link` is its mark.
    pub fn first(&mut self, link: &str, clocks: Clocks) -> bool {
        self.read_clock(clocks) && self.door.first(&self.book, link, clocks.stopwatch)
    }

    /// The same for the owner, when he has lost every key.
    pub fn owner_again(&mut self, link: &str, clocks: Clocks) -> bool {
        self.read_clock(clocks) && self.door.owner_again(&self.book, link, clocks.stopwatch)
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

    /// The readers of the settings, before anybody can ask: a house that knows of no reader is well without one.
    pub fn watches(&mut self, users: &[u32]) {
        self.watched = Watched::new(users);
    }

    pub fn watched(&mut self) -> &mut Watched {
        &mut self.watched
    }

    /// Whether the house is well. A disk that has said no gets one more try, as before each answer.
    pub fn well(&mut self, clocks: Clocks) -> Well {
        let clock = self.read_clock(clocks);
        if clock && self.behind {
            self.keep_book();
        }
        Well { clock, disk: !self.behind, readers: self.watched.readers(clocks.stopwatch) }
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

    /// The program also calls this once when it starts, before anybody can ask. So whoever hears that the disk is there
    /// knows that this start has written on it.
    pub fn keep_book(&mut self) -> bool {
        let text = self.book.written().write();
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

fn not_now(why: Option<No>) -> Reply {
    Reply { status: 503, body: String::new(), cookie: Cookie::Stays, keeps: false, why }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::written::{Key, Person, Session, Written};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    const WORD: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    const ROOM_NAME: &str = "private-room-name";

    fn house() -> Inside {
        let home =
            Home::read(r#"{"site":"site","rooms":[{"id":"room","name":"private-room-name"}],"things":[]}"#).unwrap();
        let address = Address::new("https://house.test").unwrap();
        let door = Door::new(&address, Box::new(|| [7; 32])).unwrap();
        Inside::new(address, home, book(1_000_000, &[(WORD, "person", 0)]), door, Box::new(|_| true))
    }

    /// The first person is the owner. Each session has its word, its person, and the moment of its last use.
    fn book(latest: u64, all: &[(&str, &str, u64)]) -> Book {
        let mut people: Vec<Person> = Vec::new();
        for (_, id, _) in all {
            let (id, number, owner) = ((*id).to_owned(), people.len() as u8, people.is_empty());
            let keys = vec![Key { id: format!("key{number}"), made: 0, passkey: "{}".to_owned() }];
            people.push(Person { name: id.clone(), id, handle: [number; 16], owner, rooms: None, keys });
        }
        let sessions = all.iter().enumerate().map(|(number, (word, person, last_used))| {
            let (mark, person, key) = (mark_of(word), (*person).to_owned(), format!("key{number}"));
            Session { mark, person, key, began: 0, last_used: *last_used, last_yes: 0 }
        });
        let written = Written { latest, new_owner_key: None, people, sessions: sessions.collect() };
        Book::new(Written::read(&written.write()).unwrap())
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
        // The first one was here last at the beginning, and the second one a day later.
        let book = book(MONTH / 30, &[(WORD, "one", 0), (&other, "two", MONTH / 30)]);
        let mut inside = Inside { book, ..house() };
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

    #[test]
    fn a_disk_that_has_said_no_gets_one_more_try_with_a_clock_and_none_without() {
        // What the disk says each time. Nobody tries it once more than that.
        let mut answers = [false, false, true].into_iter();
        let keep = Box::new(move |_: &str| answers.next().unwrap());
        let mut inside = Inside { keep, ..house() };
        inside.watches(&[7]);
        inside.watched().hears(7, 2_000);
        let is_set = Clocks { stopwatch: 5_000, machine: Some(1_000_000) };
        let not_set = Clocks { machine: None, ..is_set };
        let mut says = |clocks: Clocks, clock: bool, disk: bool, case: &str| {
            let readers = vec![crate::well::Reader { user: 7, here: false, heard: Some(3) }];
            assert_eq!(inside.well(clocks), Well { clock, disk, readers }, "{case}");
        };
        says(is_set, true, true, "the last text is on the disk, so nothing is tried");
        // Four minutes later the time on the disk is too old. Now something has to be written.
        let later = Clocks { machine: Some(1_240_000), ..is_set };
        says(later, true, false, "the first no");
        says(not_set, false, false, "without a clock it is what it was before");
        says(later, true, false, "the second no");
        says(later, true, true, "and now it gets there by itself");
        says(not_set, false, true, "without a clock it is what it was before");
    }
}
