use crate::home::is_id;
use decisions::{answer, json};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_MOMENT: u64 = 9_007_199_254_740_991;
const LIMITS: json::Limits =
    json::Limits { bytes: 262_144, deep: 4, values: 8_192, in_a_list: 1_024, keys: 16, in_a_text: 256 };

/// One counter for the whole program, so a look of one book is never a look of another one.
static NEXT_LOOK: AtomicU64 = AtomicU64::new(1);

/// What the book has found for one question. Only the book can make one, and only the same book can decide with it. It is
/// worth nothing any more after the next look at the clock, and nobody can take out what stands in it. It cannot be copied
/// and not be written down, so it does not outlive the program either.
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
    latest: u64,
    /// Whether the last look at the clock gave a moment that counts. Before the first look it did not.
    is_sure: bool,
    /// The number of the last look at the clock. What was found before it does not count any more.
    look: u64,
    people: Vec<Person>,
    sessions: Vec<Session>,
}

struct Person {
    id: String,
    owner: bool,
    rooms: Option<Vec<String>>,
    key_taken_away: Option<u64>,
}

struct Session {
    mark: String,
    person: String,
    began: u64,
    last_used: u64,
    closed: bool,
    last_yes: Option<u64>,
}

impl fmt::Debug for Book {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Book { .. }")
    }
}

impl Book {
    pub fn read(text: &str) -> Result<Book, String> {
        let entries = json::read(text.as_bytes(), LIMITS).map_err(reader_refusal)?;
        let Some((root, _)) = json::first(&entries) else {
            return Err(wrong_form("the book"));
        };
        if !has_fields(root, &["form", "latest", "people", "sessions"]) {
            return Err(wrong_form("the book"));
        }
        let (Some("house-book-1"), Some(latest)) =
            (root.key("form").and_then(json::Value::text), root.key("latest").and_then(as_moment))
        else {
            return Err(wrong_form("the book"));
        };
        let (people_value, people_count) = list_field(root, "people")?;
        let (sessions_value, sessions_count) = list_field(root, "sessions")?;
        if people_count > 16 {
            return Err(String::from("people has more than 16 people"));
        }
        if sessions_count > 256 {
            return Err(String::from("sessions has more than 256 sessions"));
        }

        let mut people = Vec::with_capacity(people_count);
        for (index, value) in children(people_value).enumerate() {
            let person = read_person(value, index, latest)?;
            if people.iter().any(|old: &Person| old.id == person.id) {
                return Err(format!("people[{index}] has an id that stands twice"));
            }
            people.push(person);
        }

        let mut sessions = Vec::with_capacity(sessions_count);
        for (index, value) in children(sessions_value).enumerate() {
            let session = read_session(value, index, latest)?;
            if !people.iter().any(|person| person.id == session.person) {
                return Err(format!("sessions[{index}] names a person who is not there"));
            }
            if sessions.iter().any(|old: &Session| old.mark == session.mark) {
                return Err(format!("sessions[{index}] has a mark that stands twice"));
            }
            sessions.push(session);
        }
        Ok(Book { latest, is_sure: false, look: next_look(), people, sessions })
    }

    pub fn write(&self) -> String {
        let people = self.people.iter().map(person_line).collect::<Vec<_>>().join(",\n");
        let sessions = self.sessions.iter().map(session_line).collect::<Vec<_>>().join(",\n");
        format!(
            "{{\"form\":\"house-book-1\",\"latest\":{},\"people\":[\n{people}\n],\"sessions\":[\n{sessions}\n]}}",
            self.latest
        )
    }

    /// The last moment that the house believed. That much a text of the book knows about the time.
    pub fn latest(&self) -> u64 {
        self.latest
    }

    /// The moment that the house believes, or nothing. It never goes back.
    pub fn time(&mut self, machine: Option<u64>) -> Option<u64> {
        self.look = next_look();
        let right = machine.filter(|machine| *machine <= MAX_MOMENT && self.latest.saturating_sub(*machine) <= 300_000);
        self.is_sure = right.is_some();
        self.latest = self.latest.max(right?);
        Some(self.latest)
    }

    /// Everybody signs in again after this, and nothing is left that lies in the future.
    pub fn the_owner_says_it_is(&mut self, machine: u64) {
        self.look = next_look();
        if machine > MAX_MOMENT {
            return;
        }
        (self.latest, self.is_sure) = (machine, false);
        for person in &mut self.people {
            cap_optional(&mut person.key_taken_away, machine);
        }
        for session in &mut self.sessions {
            session.closed = true;
            session.began = session.began.min(machine);
            session.last_used = session.last_used.min(machine);
            cap_optional(&mut session.last_yes, machine);
        }
    }

    /// What there is about this session, at the moment that the last look at the clock gave. When that look gave none,
    /// there is no session in it, so whoever forgets to look gets a no.
    pub fn finds(&self, mark: Option<&str>, from_us: bool) -> Found {
        let session = self.find_session(mark).filter(|_| self.is_sure);
        let person = session.and_then(|session| self.find_person(&session.person));
        let key_taken_away = match (session, person) {
            (Some(session), Some(person)) => person.key_taken_away.is_some_and(|taken| taken >= session.began),
            _ => false,
        };
        let moment = answer::Moment {
            time: self.latest,
            session: session.map(|session| answer::Session {
                began: session.began,
                last_used: session.last_used,
                closed: session.closed,
            }),
            key_taken_away,
            from_us,
            is_owner: person.is_some_and(|person| person.owner),
            last_yes: session.and_then(|session| session.last_yes),
        };
        Found { look: self.look, mark: session.map(|session| session.mark.clone()), moment }
    }

    pub fn may_answer(&self, found: &Found, question: Option<answer::Question>) -> answer::Decision {
        answer::may_answer(question, self.moment(found))
    }

    /// Whether this room is in the answer about the whole home.
    pub fn sees(&self, found: &Found, room: &str, is_there: bool) -> bool {
        answer::what_is_seen(self.right(found, room, is_there), self.moment(found))
    }

    /// What becomes of a word on the open line.
    pub fn may_say(&self, found: &Found, right: answer::Right) -> answer::OnTheLine {
        answer::may_say(right, self.moment(found))
    }

    /// Whether this person may see a room. That is never a yes for a session that would get no answer at this moment.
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

    /// What becomes of the session after its question. True means that it was closed just now, and that has to be on the
    /// disk before anybody gets an answer.
    pub fn writes_down(&mut self, found: &Found) -> bool {
        let Some(session) = answer::what_is_written_down(self.moment(found)) else {
            return false;
        };
        let Some(mark) = found.mark.as_deref() else {
            return false;
        };
        let latest = self.latest;
        let Some(stored) = self.sessions.iter_mut().find(|stored| stored.mark == mark) else {
            return false;
        };
        stored.last_used = session.last_used.max(stored.last_used).min(latest);
        let just_closed = !stored.closed && session.closed;
        stored.closed |= session.closed;
        just_closed
    }

    /// What the decision has to know. There is no session in it when the look is not the last one of this book. So whatever
    /// is asked with something old, the answer is a no.
    fn moment(&self, found: &Found) -> answer::Moment {
        let session = found.moment.session.filter(|_| found.look == self.look);
        answer::Moment { session, ..found.moment }
    }

    fn find_session(&self, mark: Option<&str>) -> Option<&Session> {
        let mark = mark?;
        self.sessions.iter().find(|session| session.mark == mark)
    }

    fn find_person(&self, id: &str) -> Option<&Person> {
        self.people.iter().find(|person| person.id == id)
    }
}

fn next_look() -> u64 {
    NEXT_LOOK.fetch_add(1, Ordering::Relaxed)
}

fn read_person(value: json::Value<'_>, index: usize, latest: u64) -> Result<Person, String> {
    let place = format!("people[{index}]");
    if !has_fields(value, &["id", "owner", "rooms", "key_taken_away"]) {
        return Err(wrong_form(&place));
    }
    let id = value.key("id").and_then(json::Value::text);
    let owner = value.key("owner").and_then(json::Value::truth);
    let taken = value.key("key_taken_away").and_then(optional_moment);
    let (Some(id), Some(owner), Some(taken)) = (id, owner, taken) else {
        return Err(wrong_form(&place));
    };
    if !is_id(id) {
        return Err(wrong_form(&place));
    }
    let rooms = read_rooms(value.key("rooms"), &place)?;
    if taken.is_some_and(|taken| taken > latest) {
        return Err(format!("{place} has a moment after latest"));
    }
    Ok(Person { id: id.to_owned(), owner, rooms, key_taken_away: taken })
}

fn read_session(value: json::Value<'_>, index: usize, latest: u64) -> Result<Session, String> {
    let place = format!("sessions[{index}]");
    if !has_fields(value, &["mark", "person", "began", "last_used", "closed", "last_yes"]) {
        return Err(wrong_form(&place));
    }
    let mark = value.key("mark").and_then(json::Value::text);
    let person = value.key("person").and_then(json::Value::text);
    let began = value.key("began").and_then(as_moment);
    let last_used = value.key("last_used").and_then(as_moment);
    let closed = value.key("closed").and_then(json::Value::truth);
    let last_yes = value.key("last_yes").and_then(optional_moment);
    let (Some(mark), Some(person), Some(began), Some(last_used), Some(closed), Some(last_yes)) =
        (mark, person, began, last_used, closed, last_yes)
    else {
        return Err(wrong_form(&place));
    };
    if !valid_mark(mark) || !is_id(person) {
        return Err(wrong_form(&place));
    }
    if began > latest || last_used > latest || last_yes.is_some_and(|yes| yes > latest) {
        return Err(format!("{place} has a moment after latest"));
    }
    if last_used < began || last_yes.is_some_and(|yes| yes < began) {
        return Err(format!("{place} has a last_used or a last_yes before began"));
    }
    Ok(Session { mark: mark.to_owned(), person: person.to_owned(), began, last_used, closed, last_yes })
}

fn read_rooms(value: Option<json::Value<'_>>, place: &str) -> Result<Option<Vec<String>>, String> {
    let Some(value) = value else {
        return Err(wrong_form(place));
    };
    if matches!(value.entry.kind, json::Kind::Null) {
        return Ok(None);
    }
    let Some(length) = list_length(value) else {
        return Err(wrong_form(place));
    };
    if length > 64 {
        return Err(wrong_form(place));
    }
    let mut rooms = Vec::with_capacity(length);
    for child in children(value) {
        let Some(room) = child.text().filter(|room| is_id(room)) else {
            return Err(wrong_form(place));
        };
        if rooms.iter().any(|old: &String| old == room) {
            return Err(format!("{place} has a room that stands twice"));
        }
        rooms.push(room.to_owned());
    }
    Ok(Some(rooms))
}

fn list_field<'a>(root: json::Value<'a>, key: &str) -> Result<(json::Value<'a>, usize), String> {
    let Some(value) = root.key(key) else {
        return Err(wrong_form(key));
    };
    let Some(length) = list_length(value) else {
        return Err(wrong_form(key));
    };
    Ok((value, length))
}

fn has_fields(value: json::Value<'_>, fields: &[&str]) -> bool {
    if !matches!(value.entry.kind, json::Kind::Object) {
        return false;
    }
    let mut count = 0;
    for child in children(value) {
        if !fields.contains(&child.entry.key.as_str()) {
            return false;
        }
        count += 1;
    }
    count == fields.len() && fields.iter().all(|field| value.key(field).is_some())
}

fn list_length(value: json::Value<'_>) -> Option<usize> {
    if !matches!(value.entry.kind, json::Kind::List) {
        return None;
    }
    Some(children(value).count())
}

struct Children<'a>(&'a [json::Entry]);

impl<'a> Iterator for Children<'a> {
    type Item = json::Value<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let (value, rest) = json::first(self.0)?;
        self.0 = rest;
        Some(value)
    }
}

fn children<'a>(value: json::Value<'a>) -> Children<'a> {
    Children(value.inside)
}

fn as_moment(value: json::Value<'_>) -> Option<u64> {
    let number = value.number()?;
    if !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let moment = number.parse::<u64>().ok()?;
    (moment <= MAX_MOMENT).then_some(moment)
}

fn optional_moment(value: json::Value<'_>) -> Option<Option<u64>> {
    if matches!(value.entry.kind, json::Kind::Null) {
        return Some(None);
    }
    as_moment(value).map(Some)
}

fn valid_mark(mark: &str) -> bool {
    mark.len() == 64 && mark.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn wrong_form(place: &str) -> String {
    format!("{place} has another form")
}

fn reader_refusal(reason: json::Reason) -> String {
    let reason = match reason {
        json::Reason::NoJson => "NoJson: it is not JSON",
        json::Reason::TooMuch => "TooMuch: it is too much",
        json::Reason::KeyTwice => "KeyTwice: a key stands twice",
    };
    format!("the reader refused: {reason}")
}

fn cap_optional(moment: &mut Option<u64>, latest: u64) {
    if let Some(moment) = moment.as_mut() {
        *moment = (*moment).min(latest);
    }
}

fn optional_number(number: Option<u64>) -> String {
    number.map_or_else(|| String::from("null"), |number| number.to_string())
}

fn person_line(person: &Person) -> String {
    let rooms = match &person.rooms {
        None => String::from("null"),
        Some(rooms) if rooms.is_empty() => String::from("[]"),
        Some(rooms) => format!("[\"{}\"]", rooms.join("\",\"")),
    };
    format!(
        "{{\"id\":\"{}\",\"owner\":{},\"rooms\":{},\"key_taken_away\":{}}}",
        person.id,
        person.owner,
        rooms,
        optional_number(person.key_taken_away)
    )
}

fn session_line(session: &Session) -> String {
    format!(
        "{{\"mark\":\"{}\",\"person\":\"{}\",\"began\":{},\"last_used\":{},\"closed\":{},\"last_yes\":{}}}",
        session.mark,
        session.person,
        session.began,
        session.last_used,
        session.closed,
        optional_number(session.last_yes)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: String) -> Person {
        Person { id, owner: true, rooms: None, key_taken_away: None }
    }

    fn stored_session(mark: String, person: String) -> Session {
        Session { mark, person, began: 10, last_used: 20, closed: false, last_yes: None }
    }

    fn sample() -> Book {
        Book {
            latest: 100,
            is_sure: false,
            look: next_look(),
            people: vec![person(String::from("person-1"))],
            sessions: vec![stored_session("a".repeat(64), String::from("person-1"))],
        }
    }

    fn read_ok(text: &str) -> Book {
        match Book::read(text) {
            Ok(book) => book,
            Err(error) => panic!("unexpected refusal: {error}"),
        }
    }

    fn changed(change: impl FnOnce(&mut Book)) -> String {
        let mut book = sample();
        change(&mut book);
        book.write()
    }

    fn refusal(text: &str) -> String {
        let error = match Book::read(text) {
            Ok(_) => panic!("a wrong book was accepted"),
            Err(error) => error,
        };
        for id in ["person-1", "person-2", "room-1"] {
            assert!(!error.contains(id), "{error}");
        }
        assert!(!error.contains(&"a".repeat(64)), "{error}");
        error
    }

    #[test]
    fn debug_and_refusals_do_not_contain_ids_or_marks() {
        let book = sample();
        assert_eq!(format!("{book:?}"), "Book { .. }");
        refusal(&book.write().replace("\"owner\":true", "\"owner\":1"));
        refusal(&changed(|book| {
            book.people[0].rooms = Some(vec![String::from("room-1"), String::from("room-1")]);
        }));
        refusal(&changed(|book| book.sessions[0].person = String::from("person-2")));
        refusal(&changed(|book| book.sessions[0].began = 30));
        refusal(&changed(|book| book.people[0].key_taken_away = Some(101)));
        refusal(&changed(|book| book.people.push(person(String::from("person-1")))));
        refusal(&changed(|book| {
            book.sessions.push(stored_session("a".repeat(64), String::from("person-1")));
        }));
        refusal(&changed(|book| {
            book.people = (0..17).map(|index| person(format!("person-{index}"))).collect();
            book.sessions.clear();
        }));
        refusal(&changed(|book| {
            book.sessions =
                (0..257).map(|index| stored_session(format!("{index:064x}"), String::from("person-1"))).collect();
        }));
        assert!(refusal("{").contains("NoJson"));
        assert!(refusal(&" ".repeat(LIMITS.bytes + 1)).contains("TooMuch"));
        assert!(refusal(r#"{"form":"house-book-1","form":0}"#).contains("KeyTwice"));
    }

    #[test]
    fn largest_book_stays_within_the_reader_limits() {
        let people = (0..16)
            .map(|index| Person {
                rooms: Some((0..64).map(|room| format!("r{room:063}")).collect()),
                key_taken_away: Some(MAX_MOMENT),
                ..person(format!("p{index:063}"))
            })
            .collect::<Vec<_>>();
        let sessions = (0..256)
            .map(|index| Session {
                began: 0,
                last_used: MAX_MOMENT,
                last_yes: Some(MAX_MOMENT),
                ..stored_session(format!("{index:064x}"), format!("p{:063}", index % 16))
            })
            .collect::<Vec<_>>();
        let text = Book { latest: MAX_MOMENT, is_sure: false, look: next_look(), people, sessions }.write();
        assert!(text.len() < LIMITS.bytes);
        let written = read_ok(&text).write();
        assert_eq!(written, text);
        assert_eq!(read_ok(&written).write(), written);
    }

    #[test]
    fn twenty_digits_are_refused_and_the_largest_moment_survives() {
        let too_big = r#"{"form":"house-book-1","latest":99999999999999999999,"people":[],"sessions":[]}"#;
        assert!(Book::read(too_big).is_err());
        let largest = format!("{{\"form\":\"house-book-1\",\"latest\":{MAX_MOMENT},\"people\":[],\"sessions\":[]}}");
        let written = read_ok(&largest).write();
        assert!(written.contains("9007199254740991"));
        assert_eq!(read_ok(&written).write(), written);
    }

    const ONE_SESSION: &str = r#"{"form":"house-book-1","latest":5000,
        "people":[{"id":"person-1","owner":true,"rooms":null,"key_taken_away":null}],
        "sessions":[{"mark":"MARK","person":"person-1","began":1000,"last_used":2000,"closed":false,"last_yes":1000}]}"#;

    #[test]
    fn nobody_is_signed_in_while_the_clock_is_not_sure() {
        let mark = "a".repeat(64);
        let mut book = read_ok(&ONE_SESSION.replace("MARK", &mark));
        let is_there = |book: &Book| book.finds(Some(&mark), true).moment.session.is_some();
        assert!(!is_there(&book), "nobody has looked at the clock yet");
        for (machine, sure) in [(Some(6000), true), (None, false), (Some(6000), true), (Some(MAX_MOMENT + 1), false)] {
            assert_eq!((book.time(machine).is_some(), is_there(&book)), (sure, sure), "{machine:?}");
        }
        book.time(Some(1_000_000));
        assert_eq!((book.time(Some(6000)), is_there(&book)), (None, false), "the clock went back too far");
        assert_eq!((book.time(Some(1_000_000)), is_there(&book)), (Some(1_000_000), true), "and is right again");
        book.the_owner_says_it_is(7000);
        assert!(!is_there(&book), "the owner has said it, and nobody has looked yet");
    }

    #[test]
    fn a_yes_from_before_the_session_is_refused() {
        let text = ONE_SESSION.replace("MARK", &"a".repeat(64));
        assert!(Book::read(&text).is_ok(), "a yes at the beginning");
        let sentence = Book::read(&text.replace("\"last_yes\":1000", "\"last_yes\":999")).expect_err("one before it");
        assert!(sentence.starts_with("sessions[0] "), "{sentence}");
    }

    #[test]
    fn debug_of_found_does_not_contain_the_mark() {
        let mark = "a".repeat(64);
        let mut book = sample();
        let _ = book.time(Some(100));
        let found = book.finds(Some(&mark), true);
        let printed = format!("{found:?}");
        assert_eq!(printed, "Found { .. }");
        assert!(!printed.contains(mark.as_str()));
    }

    #[test]
    fn old_and_foreign_founds_write_nothing_down() {
        let mark = "a".repeat(64);
        let mut book = sample();
        let _ = book.time(Some(100));
        let mut other = read_ok(&book.write());
        let _ = other.time(Some(100));
        let foreign = other.finds(Some(&mark), true);
        let before = book.write();
        assert!(book.right(&foreign, "room-1", true) == answer::Right::MayNotSee);
        assert!(!book.writes_down(&foreign));
        assert_eq!(book.write(), before);

        let old = book.finds(Some(&mark), true);
        let _ = book.time(None);
        let before = book.write();
        assert!(book.right(&old, "room-1", true) == answer::Right::MayNotSee);
        assert!(!book.writes_down(&old));
        assert_eq!(book.write(), before);
    }

    #[test]
    fn a_found_without_a_session_has_no_rights_and_writes_nothing() {
        let mut book = sample();
        let _ = book.time(Some(100));
        let found = book.finds(None, true);
        let before = book.write();
        assert!(book.right(&found, "room-1", true) == answer::Right::MayNotSee);
        assert!(!book.writes_down(&found));
        assert_eq!(book.write(), before);
    }

    #[test]
    fn right_requires_an_answer_about_the_home() {
        let mark = "a".repeat(64);
        let mut book = sample();
        let _ = book.time(Some(100));
        let found = book.finds(Some(&mark), true);
        let _ = book.write();
        assert!(book.right(&found, "room-1", true) == answer::Right::MaySee);

        let not_from_us = book.finds(Some(&mark), false);
        assert!(book.right(&not_from_us, "room-1", true) == answer::Right::MayNotSee);

        book.sessions[0].closed = true;
        let closed = book.finds(Some(&mark), true);
        assert!(book.right(&closed, "room-1", true) == answer::Right::MayNotSee);
        assert!(book.right(&closed, "room-1", false) == answer::Right::NotThere);
    }
}
