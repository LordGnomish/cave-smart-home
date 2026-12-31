//! The book of the home while the house runs: who belongs to it, with which keys, and who has signed in. The proved decision
//! `decisions::answer` says whether a question may be answered, and this module hands it what the book knows. What the door
//! changes in the book is one step each time: all of it happens, or nothing. Whoever asks for such a step has checked the
//! signature before. This is the second form of the book. `book` goes when the house uses this one.

use crate::forms::{is_key_id, is_mark, is_passkey};
use crate::home::{is_id, is_name};
use crate::written::{Key, MAX_MOMENT, Person, Session, Written};
use decisions::answer;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) const MOST_PEOPLE: usize = 16;
/// Of one person, as the next one.
pub(crate) const MOST_KEYS: usize = 8;
const MOST_SESSIONS: usize = 16;

/// One counter for the whole program, so a look of one book is never a look of another one.
static NEXT_LOOK: AtomicU64 = AtomicU64::new(1);

/// What the book found for one question. Only the same book can use it, and only at the same look at the clock.
pub struct Found {
    look: u64,
    mark: Option<String>,
    moment: answer::Moment,
}

impl fmt::Debug for Found {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Found { .. }")
    }
}

pub struct Book {
    written: Written,
    /// Whether the last look at the clock gave a moment that counts.
    is_sure: bool,
    look: u64,
}

impl fmt::Debug for Book {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Book { .. }")
    }
}

/// Somebody has signed in: the mark of his new session, who he is, with which key, and the passkey with its new count.
pub struct Signed<'a> {
    pub mark: &'a str,
    pub person: &'a str,
    pub key: &'a str,
    pub passkey: &'a str,
}

/// A key that comes into the book, and whose it is. A name takes the place of the one that he has.
pub struct New<'a> {
    pub person: &'a str,
    pub name: Option<&'a str>,
    pub handle: [u8; 16],
    pub key: &'a str,
    pub passkey: &'a str,
}

/// What has become of a key that somebody wanted to take away.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Took {
    Taken,
    NotThere,
    LastOfTheOwner,
}

impl Book {
    /// A book that was read and is right.
    pub fn new(written: Written) -> Book {
        Book { written, is_sure: false, look: next_look() }
    }

    /// What has to go to the disk.
    pub fn written(&self) -> &Written {
        &self.written
    }

    /// The last moment that the house believed.
    pub fn latest(&self) -> u64 {
        self.written.latest
    }

    /// The moment that the house believes, or nothing. It never goes back.
    pub fn time(&mut self, machine: Option<u64>) -> Option<u64> {
        self.look = next_look();
        let right =
            machine.filter(|machine| *machine <= MAX_MOMENT && self.written.latest.saturating_sub(*machine) <= 300_000);
        self.is_sure = right.is_some();
        self.written.latest = self.written.latest.max(right?);
        Some(self.written.latest)
    }

    /// Everybody signs in again after this, and nothing is left that lies in the future.
    pub fn the_owner_says_it_is(&mut self, machine: u64) {
        self.look = next_look();
        if machine > MAX_MOMENT {
            return;
        }
        (self.written.latest, self.is_sure) = (machine, false);
        self.written.sessions.clear();
        self.written.new_owner_key = self.written.new_owner_key.map(|moment| moment.min(machine));
        for key in self.written.people.iter_mut().flat_map(|person| &mut person.keys) {
            key.made = key.made.min(machine);
        }
    }

    /// What there is about this session at the moment of the last look. An unsure look contains no session.
    pub fn finds(&self, mark: Option<&str>, from_us: bool) -> Found {
        let session = self.find_session(mark).filter(|_| self.is_sure);
        let person = session.and_then(|session| self.find_person(&session.person));
        let key_taken_away = match (session, person) {
            (Some(session), Some(person)) => person.keys.iter().all(|key| key.id != session.key),
            _ => false,
        };
        let moment = answer::Moment {
            time: self.written.latest,
            session: session.map(|session| answer::Session {
                began: session.began,
                last_used: session.last_used,
                closed: false,
            }),
            key_taken_away,
            from_us,
            is_owner: person.is_some_and(|person| person.owner),
            last_yes: session.map(|session| session.last_yes),
        };
        Found { look: self.look, mark: session.map(|session| session.mark.clone()), moment }
    }

    pub fn may_answer(&self, found: &Found, question: Option<answer::Question>) -> answer::Decision {
        answer::may_answer(question, self.moment(found))
    }

    pub fn sees(&self, found: &Found, room: &str, is_there: bool) -> bool {
        answer::what_is_seen(self.right(found, room, is_there), self.moment(found))
    }

    pub fn may_say(&self, found: &Found, right: answer::Right) -> answer::OnTheLine {
        answer::may_say(right, self.moment(found))
    }

    /// Whether this person may see a room, but never through a session that would get no answer about the home.
    pub fn right(&self, found: &Found, room: &str, is_there: bool) -> answer::Right {
        if !is_there {
            return answer::Right::NotThere;
        }
        if self.may_answer(found, Some(answer::Question::Home)) != answer::Decision::Answer {
            return answer::Right::MayNotSee;
        }
        let Some(session) = self.find_session(found.mark.as_deref()) else {
            return answer::Right::MayNotSee;
        };
        let Some(person) = self.find_person(&session.person) else {
            return answer::Right::MayNotSee;
        };
        let may_see = match &person.rooms {
            None => true,
            Some(rooms) => rooms.iter().any(|known| known.as_str() == room),
        };
        if may_see { answer::Right::MaySee } else { answer::Right::MayNotSee }
    }

    /// What becomes of the session after its question. True means that it is over and was taken out just now, and that has to
    /// be on the disk before anybody gets an answer.
    pub fn writes_down(&mut self, found: &Found) -> bool {
        let Some(session) = answer::what_is_written_down(self.moment(found)) else {
            return false;
        };
        let Some(mark) = found.mark.as_deref() else {
            return false;
        };
        let (sessions, latest) = (&mut self.written.sessions, self.written.latest);
        if session.closed {
            let before = sessions.len();
            sessions.retain(|stored| stored.mark != mark);
            return sessions.len() < before;
        }
        for stored in sessions.iter_mut().filter(|stored| stored.mark == mark) {
            stored.last_used = session.last_used.max(stored.last_used).min(latest);
        }
        false
    }

    /// This person has signed in with this key. The session that this browser had before goes, and so does the oldest one of
    /// this person when he has more than sixteen.
    pub fn begins(&mut self, signed: Signed<'_>, before: Option<&str>) -> bool {
        let is_right =
            is_mark(signed.mark) && is_passkey(signed.passkey) && self.find_session(Some(signed.mark)).is_none();
        let Some(now) = self.now().filter(|_| is_right) else { return false };
        let Some(key) = find_key(&mut self.written.people, signed.person, signed.key) else { return false };
        key.passkey = signed.passkey.to_owned();
        let sessions = &mut self.written.sessions;
        sessions.retain(|session| Some(session.mark.as_str()) != before);
        sessions.push(Session {
            mark: signed.mark.to_owned(),
            person: signed.person.to_owned(),
            key: signed.key.to_owned(),
            began: now,
            last_used: now,
            last_yes: now,
        });
        let his = sessions.iter().filter(|session| session.person == signed.person);
        if his.clone().count() > MOST_SESSIONS {
            // The first one of the oldest. The new one stands behind all others, so it is never this one.
            let oldest = his.min_by_key(|session| session.began).map(|session| session.mark.clone());
            sessions.retain(|session| Some(&session.mark) != oldest.as_ref());
        }
        self.has_changed()
    }

    /// The person of this session has said yes, with any one of his keys. That is a use of the session, too.
    pub fn said_yes(&mut self, found: &Found, key: &str, passkey: &str) -> bool {
        let Some(session) = self.session_of(found).filter(|_| is_passkey(passkey)) else { return false };
        let (mark, person) = (session.mark.clone(), session.person.clone());
        let Some(key) = find_key(&mut self.written.people, &person, key) else { return false };
        key.passkey = passkey.to_owned();
        for session in self.written.sessions.iter_mut().filter(|session| session.mark == mark) {
            (session.last_used, session.last_yes) = (self.written.latest, self.written.latest);
        }
        self.has_changed()
    }

    /// A new key has signed for the first time, and counts from now on. Whoever is not there yet is new, and the very first
    /// one is the owner.
    pub fn adds(&mut self, new: New<'_>) -> bool {
        let Some(now) = self.now().filter(|_| self.may_come(&new)) else { return false };
        let people = &mut self.written.people;
        let (is_first, is_full) = (people.is_empty(), people.len() >= MOST_PEOPLE);
        match (people.iter_mut().find(|person| person.id == new.person), new.name) {
            (Some(person), name) if person.keys.len() < MOST_KEYS => {
                person.keys.push(as_key(&new, now));
                person.name = name.unwrap_or(&person.name).to_owned();
            }
            (None, Some(name)) if !is_full => people.push(Person {
                id: new.person.to_owned(),
                name: name.to_owned(),
                handle: new.handle,
                owner: is_first,
                rooms: None,
                keys: vec![as_key(&new, now)],
            }),
            _ => return false,
        }
        self.has_changed()
    }

    /// An owner who had lost every key has signed with a new one that he got at the machine. It is his only one from now on,
    /// and everybody signs in again.
    pub fn owner_again(&mut self, new: New<'_>) -> bool {
        let Some(now) = self.now().filter(|_| self.may_come(&new)) else { return false };
        let owner = self.written.people.iter_mut().find(|person| person.owner && person.id == new.person);
        let Some(owner) = owner else { return false };
        owner.keys = vec![as_key(&new, now)];
        owner.name = new.name.unwrap_or(&owner.name).to_owned();
        self.written.sessions.clear();
        self.written.new_owner_key = Some(now);
        self.has_changed()
    }

    /// True says that this session was there.
    pub fn ends(&mut self, mark: &str) -> bool {
        let before = self.written.sessions.len();
        if self.now().is_some() {
            self.written.sessions.retain(|session| session.mark != mark);
        }
        self.written.sessions.len() < before && self.has_changed()
    }

    /// With the key goes every session that began with it. The owner keeps his last key. Nothing while no moment counts.
    pub fn takes_key(&mut self, person: &str, key: &str) -> Option<Took> {
        self.now()?;
        let has_it = |one: &&mut Person| one.id == person && one.keys.iter().any(|one| one.id == key);
        let Some(person) = self.written.people.iter_mut().find(has_it) else { return Some(Took::NotThere) };
        if person.owner && person.keys.len() == 1 {
            return Some(Took::LastOfTheOwner);
        }
        person.keys.retain(|one| one.id != key);
        // No key stands twice in a book, so all of these sessions are his.
        self.written.sessions.retain(|session| session.key != key);
        self.has_changed();
        Some(Took::Taken)
    }

    /// Nothing of what somebody says about himself is checked here.
    pub fn who(&self, handle: &[u8; 16], key: &str) -> Option<(&Person, &Key)> {
        let person = self.written.people.iter().find(|person| person.handle == *handle)?;
        Some((person, person.keys.iter().find(|one| one.id == key)?))
    }

    pub fn person_of(&self, found: &Found) -> Option<&Person> {
        self.find_person(&self.session_of(found)?.person)
    }

    /// Only while a question about the home would get its answer with it.
    pub fn session_of(&self, found: &Found) -> Option<&Session> {
        let is_open = self.may_answer(found, Some(answer::Question::Home)) == answer::Decision::Answer;
        self.find_session(found.mark.as_deref()).filter(|_| is_open)
    }

    /// All sessions that are open now, in the order in which they began.
    pub fn open_sessions(&self) -> Vec<&Session> {
        let is_open = |session: &&Session| self.session_of(&self.finds(Some(&session.mark), true)).is_some();
        self.written.sessions.iter().filter(is_open).collect()
    }

    /// What the decision has to know. There is no session in it when the look is not the last one of this book. So whatever
    /// is asked with something old, the answer is a no.
    fn moment(&self, found: &Found) -> answer::Moment {
        let session = found.moment.session.filter(|_| found.look == self.look);
        answer::Moment { session, ..found.moment }
    }

    fn now(&self) -> Option<u64> {
        self.is_sure.then_some(self.written.latest)
    }

    /// Whatever was found before is worth nothing from now on.
    fn has_changed(&mut self) -> bool {
        self.look = next_look();
        true
    }

    /// Whether this key can come into the book for this person. How many there are already is asked by somebody else.
    fn may_come(&self, new: &New<'_>) -> bool {
        let has_right_form =
            is_id(new.person) && new.name.is_none_or(is_name) && is_key_id(new.key) && is_passkey(new.passkey);
        let mut people = self.written.people.iter();
        // A person has his handle, and nobody else has it.
        let is_his_handle = people.clone().all(|one| (one.id == new.person) == (one.handle == new.handle));
        has_right_form && is_his_handle && people.all(|one| one.keys.iter().all(|key| key.id != new.key))
    }

    fn find_session(&self, mark: Option<&str>) -> Option<&Session> {
        self.written.sessions.iter().find(|session| Some(session.mark.as_str()) == mark)
    }

    pub(crate) fn find_person(&self, id: &str) -> Option<&Person> {
        self.written.people.iter().find(|person| person.id == id)
    }
}

fn next_look() -> u64 {
    NEXT_LOOK.fetch_add(1, Ordering::Relaxed)
}

fn find_key<'a>(people: &'a mut [Person], person: &str, key: &str) -> Option<&'a mut Key> {
    people.iter_mut().find(|one| one.id == person)?.keys.iter_mut().find(|one| one.id == key)
}

fn as_key(new: &New<'_>, now: u64) -> Key {
    Key { id: new.key.to_owned(), made: now, passkey: new.passkey.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Book {
        let key = Key { id: String::from("AQ"), made: 0, passkey: String::from("original") };
        let person = Person {
            id: String::from("person-1"),
            name: String::from("Person"),
            handle: [1; 16],
            owner: true,
            rooms: None,
            keys: vec![key],
        };
        let session = Session {
            mark: "a".repeat(64),
            person: String::from("person-1"),
            key: String::from("AQ"),
            began: 0,
            last_used: 0,
            last_yes: 0,
        };
        Book::new(Written { latest: 100, new_owner_key: None, people: vec![person], sessions: vec![session] })
    }

    fn addition<'a>(person: &'a str, handle: [u8; 16], key: &'a str) -> New<'a> {
        New { person, name: Some("Person"), handle, key, passkey: "replacement" }
    }

    fn door_is_closed(book: &mut Book, found: &Found, mark: &str) {
        let before = book.written().clone();
        let new_mark = "b".repeat(64);
        let signed = Signed { mark: &new_mark, person: "person-1", key: "AQ", passkey: "replacement" };
        assert!(!book.begins(signed, None));
        assert!(!book.said_yes(found, "AQ", "replacement"));
        assert!(!book.adds(addition("person-2", [2; 16], "Ag")));
        assert!(!book.owner_again(addition("person-1", [1; 16], "Aw")));
        assert!(!book.ends(mark));
        assert_eq!(book.takes_key("person-1", "AQ"), None);
        let _ = book.who(&[1; 16], "AQ");
        assert!(book.person_of(found).is_none());
        assert!(book.session_of(found).is_none());
        assert!(book.open_sessions().is_empty());
        assert!(book.written() == &before);
    }

    #[test]
    fn debug_of_book_and_found_hides_everything() {
        let mut book = sample();
        assert_eq!(format!("{book:?}"), "Book { .. }");
        assert_eq!(book.time(Some(100)), Some(100));
        let found = book.finds(Some(&"a".repeat(64)), true);
        assert_eq!(format!("{found:?}"), "Found { .. }");
    }

    #[test]
    fn door_changes_nothing_without_a_moment() {
        let mut book = sample();
        let mark = "a".repeat(64);
        let found = book.finds(Some(&mark), true);
        door_is_closed(&mut book, &found, &mark);
        assert_eq!(book.time(Some(100)), Some(100));
        let found = book.finds(Some(&mark), true);
        assert_eq!(book.time(None), None);
        door_is_closed(&mut book, &found, &mark);
    }

    #[test]
    fn old_and_foreign_founds_neither_read_nor_change() {
        let mut book = sample();
        let mark = "a".repeat(64);
        assert_eq!(book.time(Some(100)), Some(100));
        let old = book.finds(Some(&mark), true);
        assert_eq!(book.time(Some(100)), Some(100));
        let mut other = Book::new(book.written().clone());
        assert_eq!(other.time(Some(100)), Some(100));
        let foreign = other.finds(Some(&mark), true);
        let before = book.written().clone();
        for found in [&old, &foreign] {
            assert!(!book.said_yes(found, "AQ", "replacement"));
            assert!(book.person_of(found).is_none());
            assert!(book.session_of(found).is_none());
        }
        assert!(book.written() == &before);
    }
}
