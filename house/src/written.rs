//! The book of a home as it stands on the disk: who belongs to the home, with which keys, and who has signed in. It has
//! the types and knows the text, and decides nothing. Every moment is a number of milliseconds on the clock of the house.

use crate::forms::{is_key_id, is_mark, is_passkey};
use crate::home::{is_id, is_name};
use decisions::json::{self, Kind, Reason, Value};
use std::collections::BTreeSet;
use std::{fmt, iter};

pub(crate) const MAX_MOMENT: u64 = 9_007_199_254_740_991;
/// The largest right book fits into them.
const LIMITS: json::Limits =
    json::Limits { bytes: 1_048_576, deep: 5, values: 8_192, in_a_list: 256, keys: 16, in_a_text: 2_048 };
/// The signs of base64url. Each one stands at the place that it is worth.
const SIGNS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

#[derive(Clone, PartialEq, Eq)]
pub struct Written {
    /// The last moment that the house believed.
    pub latest: u64,
    /// When an owner who had lost every key has got a new one at the machine.
    pub new_owner_key: Option<u64>,
    pub people: Vec<Person>,
    /// A session that is over does not stand here any more.
    pub sessions: Vec<Session>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Person {
    pub id: String,
    pub name: String,
    /// What a passkey knows about its person: 16 bytes of chance.
    pub handle: [u8; 16],
    pub owner: bool,
    /// The only rooms that this person may see. `None` means all of them.
    pub rooms: Option<Vec<String>>,
    pub keys: Vec<Key>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Key {
    /// The id of the passkey in base64url.
    pub id: String,
    /// When it began to count.
    pub made: u64,
    /// The text that the library for passkeys wants to have back. Nobody looks into it here.
    pub passkey: String,
}

/// `mark` is the SHA-256 of its word, `person` the id of its person, and `key` the id of the key with which it began.
#[derive(Clone, PartialEq, Eq)]
pub struct Session {
    pub mark: String,
    pub person: String,
    pub key: String,
    pub began: u64,
    pub last_used: u64,
    pub last_yes: u64,
}

/// Only the name, here and below. What stands in a book says something about people, or opens a door.
impl fmt::Debug for Written {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Written { .. }")
    }
}

impl fmt::Debug for Person {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Person { .. }")
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Key { .. }")
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Session { .. }")
    }
}

impl Written {
    /// The text for the disk, with one line for each person and each session. It looks at nothing and refuses nothing.
    pub fn write(&self) -> String {
        let latest = self.latest;
        let new_owner_key = self.new_owner_key.map_or("null".to_owned(), |moment| moment.to_string());
        let start = format!(r#"{{"form":"house-book-2","latest":{latest},"new_owner_key":{new_owner_key}"#);
        let people = joined(self.people.iter().map(person_text), ",\n");
        let sessions = joined(self.sessions.iter().map(session_text), ",\n");
        format!("{start},\"people\":[\n{people}\n],\"sessions\":[\n{sessions}\n]}}")
    }

    /// The way back. A wrong text is refused with one sentence, which begins with the place and says what is wrong there.
    pub fn read(text: &str) -> Result<Written, String> {
        let document = json::read(text.as_bytes(), LIMITS).map_err(reader_refusal)?;
        let is_ours = |root: &Value<'_>| root.key("form").and_then(Value::text) == Some("house-book-2");
        let root = json::first(&document).map(|(root, _)| root).filter(is_ours);
        let root = root.ok_or_else(|| wrong("the book", "is written in a form that is not known here"))?;
        has_fields(root, "the book", &["form", "latest", "new_owner_key", "people", "sessions"])?;
        let latest = moment(root, "latest").ok_or_else(|| wrong("latest", "is no moment"))?;
        let new_owner_key = or_null(root, "new_owner_key", moment(root, "new_owner_key"));
        let new_owner_key = new_owner_key.ok_or_else(|| wrong("new_owner_key", "is neither a moment nor null"))?;
        if new_owner_key.is_some_and(|moment| moment > latest) {
            return Err(wrong("new_owner_key", "is after latest"));
        }
        let people = list(root, "people").ok_or_else(|| wrong("people", "is no list"))?;
        let people = read_each(people, "people", read_person)?;
        check_people(&people)?;
        check_keys(&people, latest)?;
        let sessions = list(root, "sessions").ok_or_else(|| wrong("sessions", "is no list"))?;
        let sessions = read_each(sessions, "sessions", read_session)?;
        check_sessions(&sessions, &people, latest)?;
        Ok(Written { latest, new_owner_key, people, sessions })
    }

    /// For a book that comes out of a backup: everybody stays, but nobody has a key any more, and nobody is signed in.
    pub fn only_people(self) -> Written {
        let people = self.people.into_iter().map(|person| Person { keys: Vec::new(), ..person }).collect();
        Written { latest: self.latest, new_owner_key: None, people, sessions: Vec::new() }
    }
}

fn person_text(person: &Person) -> String {
    let rooms = match &person.rooms {
        None => "null".to_owned(),
        Some(rooms) => format!("[{}]", joined(rooms.iter().map(|room| format!("\"{room}\"")), ",")),
    };
    let keys = joined(person.keys.iter().map(key_text), ",");
    let (id, name, handle, owner) = (&person.id, escaped(&person.name), handle_text(person.handle), person.owner);
    format!(r#"{{"id":"{id}","name":"{name}","handle":"{handle}","owner":{owner},"rooms":{rooms},"keys":[{keys}]}}"#)
}

fn key_text(key: &Key) -> String {
    let (id, made, passkey) = (&key.id, key.made, escaped(&key.passkey));
    format!(r#"{{"id":"{id}","made":{made},"passkey":"{passkey}"}}"#)
}

fn session_text(session: &Session) -> String {
    let Session { mark, person, key, began, last_used, last_yes } = session;
    let start = format!(r#"{{"mark":"{mark}","person":"{person}","key":"{key}""#);
    format!(r#"{start},"began":{began},"last_used":{last_used},"last_yes":{last_yes}}}"#)
}

fn joined(parts: impl Iterator<Item = String>, between: &str) -> String {
    parts.collect::<Vec<_>>().join(between)
}

fn escaped(text: &str) -> String {
    text.replace('\\', r"\\").replace('"', r#"\""#)
}

/// Each sign has 6 of the 128 bits, from the left. The last one has only 2 of them, and 0 for the others.
fn handle_text(handle: [u8; 16]) -> String {
    let bits = u128::from_be_bytes(handle);
    (0..22).filter_map(|place| SIGNS.chars().nth((bits << (6 * place) >> 122) as usize)).collect()
}

/// The same way back. There is one text for a handle, the one that is written for it, and every other one is wrong.
fn handle_of(text: &str) -> Option<[u8; 16]> {
    let mut bits = 0;
    for (place, sign) in text.chars().take(22).enumerate() {
        bits |= (SIGNS.find(sign)? as u128) << 122 >> (6 * place);
    }
    let handle = bits.to_be_bytes();
    (handle_text(handle) == text).then_some(handle)
}

/// Reads one after the other, and tells each one its place.
fn read_each<T>(
    values: Vec<Value<'_>>,
    list: &str,
    read_one: fn(Value<'_>, &str) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    values.into_iter().enumerate().map(|(index, value)| read_one(value, &format!("{list}[{index}]"))).collect()
}

fn read_person(value: Value<'_>, place: &str) -> Result<Person, String> {
    has_fields(value, place, &["id", "name", "handle", "owner", "rooms", "keys"])?;
    let id = text(value, "id", is_id).ok_or_else(|| wrong(place, "has an id of another form"))?;
    let name = text(value, "name", is_name).ok_or_else(|| wrong(place, "has a name of another form"))?;
    let handle = value.key("handle").and_then(Value::text).and_then(handle_of);
    let handle = handle.ok_or_else(|| wrong(place, "has a handle of another form"))?;
    let owner = value.key("owner").and_then(Value::truth);
    let owner = owner.ok_or_else(|| wrong(place, "has an owner that is neither true nor false"))?;
    let rooms = read_rooms(value, place)?;
    let keys = list(value, "keys").ok_or_else(|| wrong(place, "has keys that are no list"))?;
    if keys.len() > 8 {
        return Err(wrong(place, "has more than 8 keys"));
    }
    let keys = read_each(keys, &format!("{place}.keys"), read_key)?;
    Ok(Person { id, name, handle, owner, rooms, keys })
}

fn read_rooms(person: Value<'_>, place: &str) -> Result<Option<Vec<String>>, String> {
    let rooms = or_null(person, "rooms", list(person, "rooms"));
    let rooms = rooms.ok_or_else(|| wrong(place, "has rooms that are neither a list nor null"))?;
    let Some(rooms) = rooms else { return Ok(None) };
    if rooms.len() > 64 {
        return Err(wrong(place, "has more than 64 rooms"));
    }
    let ids: Option<Vec<&str>> = rooms.into_iter().map(|room| room.text().filter(|room| is_id(room))).collect();
    let ids = ids.ok_or_else(|| wrong(place, "has a room of another form"))?;
    if ids.iter().collect::<BTreeSet<_>>().len() < ids.len() {
        return Err(wrong(place, "has a room that stands twice"));
    }
    Ok(Some(ids.into_iter().map(str::to_owned).collect()))
}

fn read_key(value: Value<'_>, place: &str) -> Result<Key, String> {
    has_fields(value, place, &["id", "made", "passkey"])?;
    let id = text(value, "id", is_key_id).ok_or_else(|| wrong(place, "has an id of another form"))?;
    let made = moment(value, "made").ok_or_else(|| wrong(place, "has a made that is no moment"))?;
    let passkey = text(value, "passkey", is_passkey).ok_or_else(|| wrong(place, "has a passkey of another form"))?;
    Ok(Key { id, made, passkey })
}

fn read_session(value: Value<'_>, place: &str) -> Result<Session, String> {
    has_fields(value, place, &["mark", "person", "key", "began", "last_used", "last_yes"])?;
    let mark = text(value, "mark", is_mark).ok_or_else(|| wrong(place, "has a mark of another form"))?;
    let person = text(value, "person", is_id).ok_or_else(|| wrong(place, "has a person of another form"))?;
    let key = text(value, "key", is_key_id).ok_or_else(|| wrong(place, "has a key of another form"))?;
    let no_moment = || wrong(place, "has a began, a last_used or a last_yes that is no moment");
    let when = |field| moment(value, field).ok_or_else(no_moment);
    let (began, last_used, last_yes) = (when("began")?, when("last_used")?, when("last_yes")?);
    Ok(Session { mark, person, key, began, last_used, last_yes })
}

/// What has to be right between them. Each one by itself has the right form already.
fn check_people(people: &[Person]) -> Result<(), String> {
    if people.len() > 16 {
        return Err(wrong("people", "has more than 16 entries"));
    }
    each_once(people.iter().map(|person| &person.id), "people", "has an id that stands twice")?;
    each_once(people.iter().map(|person| &person.handle), "people", "has a handle that stands twice")?;
    let owners = people.iter().filter(|person| person.owner).count();
    if !people.is_empty() && owners != 1 {
        return Err(wrong("people", "does not have exactly one owner"));
    }
    Ok(())
}

fn check_keys(people: &[Person], latest: u64) -> Result<(), String> {
    let mut known = BTreeSet::new();
    for (person_index, person) in people.iter().enumerate() {
        for (index, key) in person.keys.iter().enumerate() {
            let place = format!("people[{person_index}].keys[{index}]");
            if !known.insert(&key.id) {
                return Err(wrong(&place, "has an id that stands twice"));
            }
            if key.made > latest {
                return Err(wrong(&place, "has a made after latest"));
            }
        }
    }
    Ok(())
}

fn check_sessions(sessions: &[Session], people: &[Person], latest: u64) -> Result<(), String> {
    let how_many = |person: &Person| sessions.iter().filter(|session| session.person == person.id).count();
    if people.iter().any(|person| how_many(person) > 16) {
        return Err(wrong("sessions", "has more than 16 for one person"));
    }
    each_once(sessions.iter().map(|session| &session.mark), "sessions", "has a mark that stands twice")?;
    for (index, session) in sessions.iter().enumerate() {
        check_session(session, &format!("sessions[{index}]"), people, latest)?;
    }
    Ok(())
}

fn check_session(session: &Session, place: &str, people: &[Person], latest: u64) -> Result<(), String> {
    let person = people.iter().find(|person| person.id == session.person);
    let person = person.ok_or_else(|| wrong(place, "has a person who is not there"))?;
    if !person.keys.iter().any(|key| key.id == session.key) {
        return Err(wrong(place, "has a key that this person does not have"));
    }
    if [session.began, session.last_used, session.last_yes].iter().any(|moment| *moment > latest) {
        return Err(wrong(place, "has a began, a last_used or a last_yes after latest"));
    }
    if session.last_used < session.began || session.last_yes < session.began {
        return Err(wrong(place, "has a last_used or a last_yes before began"));
    }
    Ok(())
}

/// Refuses the first one in a list that has stood there before.
fn each_once<T: Ord>(mut all: impl Iterator<Item = T>, list: &str, words: &'static str) -> Result<(), String> {
    let mut known = BTreeSet::new();
    match all.position(|one| !known.insert(one)) {
        Some(index) => Err(wrong(&format!("{list}[{index}]"), words)),
        None => Ok(()),
    }
}

/// Exactly these fields stand there. Our reader has refused one that stands twice.
fn has_fields(value: Value<'_>, place: &str, fields: &[&'static str]) -> Result<(), String> {
    if let Some(field) = fields.iter().find(|field| value.key(field).is_none()) {
        return Err(format!("{place} does not have the field {field}."));
    }
    if children(value).count() > fields.len() {
        return Err(wrong(place, "has a field that nobody knows"));
    }
    Ok(())
}

/// What stands in a list or an object, without what is inside of that again.
fn children(value: Value<'_>) -> impl Iterator<Item = Value<'_>> {
    iter::successors(json::first(value.inside), |(_, rest)| json::first(rest)).map(|(child, _)| child)
}

fn list<'a>(object: Value<'a>, field: &str) -> Option<Vec<Value<'a>>> {
    let value = object.key(field)?;
    matches!(value.entry.kind, Kind::List).then(|| children(value).collect())
}

/// The text of a field, when it has the right form.
fn text(object: Value<'_>, field: &str, is_right: fn(&str) -> bool) -> Option<String> {
    object.key(field)?.text().filter(|text| is_right(text)).map(str::to_owned)
}

/// 5000.0 and 5e3 are whole numbers too, but they are no u64 as they stand there.
fn moment(object: Value<'_>, field: &str) -> Option<u64> {
    object.key(field)?.number()?.parse().ok().filter(|moment| *moment <= MAX_MOMENT)
}

/// A field that may be null, which is `Some(None)`. Otherwise it is what was found there.
fn or_null<T>(object: Value<'_>, field: &str, found: Option<T>) -> Option<Option<T>> {
    if matches!(object.key(field)?.entry.kind, Kind::Null) { Some(None) } else { found.map(Some) }
}

/// One sentence: the place, and what is wrong there. All words stand in this file, so nothing of the text gets into them.
fn wrong(place: &str, words: &'static str) -> String {
    format!("{place} {words}.")
}

fn reader_refusal(reason: Reason) -> String {
    let words = match reason {
        Reason::NoJson => "is no right JSON: NoJson",
        Reason::TooMuch => "is more than the house reads: TooMuch",
        Reason::KeyTwice => "has a field that stands twice: KeyTwice",
    };
    wrong("the book", words)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each text is as long as it may be, and each moment is the last one that there is.
    fn largest_book() -> Written {
        let (id, key_id) = (|number: usize| format!("{number:064}"), |number: usize| format!("{number:0170}A"));
        let key = |number| Key { id: key_id(number), made: MAX_MOMENT, passkey: "\"".repeat(2048) };
        let person = |number: usize| Person {
            id: id(number),
            name: "\u{1f511}".repeat(60),
            handle: [number as u8; 16],
            owner: number == 0,
            rooms: Some((0..64).map(id).collect()),
            keys: (0..8).map(|index| key(number * 8 + index)).collect(),
        };
        let session = |number: usize| Session {
            mark: id(number),
            person: id(number / 16),
            key: key_id(number / 16 * 8),
            began: MAX_MOMENT,
            last_used: MAX_MOMENT,
            last_yes: MAX_MOMENT,
        };
        let (people, sessions) = ((0..16).map(person).collect(), (0..256).map(session).collect());
        Written { latest: MAX_MOMENT, new_owner_key: Some(MAX_MOMENT), people, sessions }
    }

    #[test]
    fn debug_says_only_the_name_of_the_type() {
        let book = largest_book();
        let (person, session) = (&book.people[0], &book.sessions[0]);
        let said = format!("{book:?} {person:?} {:?} {session:?}", person.keys[0]);
        assert_eq!(said, "Written { .. } Person { .. } Key { .. } Session { .. }");
    }

    #[test]
    fn the_largest_right_book_is_written_and_read_and_written_again() {
        let book = largest_book();
        let text = book.write();
        assert!(text.len() < LIMITS.bytes, "{}", text.len());
        let again = Written::read(&text).expect("it is right");
        assert!(again == book);
        assert!(again.write() == text);
    }

    /// Each value in these has 7777 in it, and no sentence has.
    const KEY: &str = r#"{"id":"7777","made":7777,"passkey":"7777"}"#;
    const PERSON: &str = r#"{"id":"p7777","name":"N7777","handle":"777777777777777777777w","owner":true,
        "rooms":["r7777"],"keys":[{"id":"7777","made":7777,"passkey":"7777"}]}"#;
    const SESSION: &str = r#"{"mark":"7777777777777777777777777777777777777777777777777777777777777777",
        "person":"p7777","key":"7777","began":7777,"last_used":7777,"last_yes":7777}"#;

    #[test]
    fn no_sentence_has_anything_in_it_that_stands_in_the_text() {
        let start = r#"{"form":"house-book-2","latest":77777,"new_owner_key":7777"#;
        let right = format!(r#"{start},"people":[{PERSON}],"sessions":[{SESSION}]}}"#);
        assert!(Written::read(&right).is_ok());
        let with = |old: &str, new: &str| right.replacen(old, new, 1);
        let times = |part: &str, count: usize| with(part, &vec![part; count].join(","));
        let mut said = BTreeSet::new();
        for (place, text) in [
            ("the book", with("{", "7777")),
            ("the book", with("77777", "[[[[[7777]]]]]")),
            ("the book", with("{", r#"{"latest":7777,"#)),
            ("the book", with("house-book-2", "house-book-7777")),
            ("the book", with(r#""latest":77777,"#, "")),
            ("the book", with("{", r#"{"7777":7777,"#)),
            ("latest", with(r#""latest":77777"#, r#""latest":"77777""#)),
            ("new_owner_key", with(r#""new_owner_key":7777"#, r#""new_owner_key":"7777""#)),
            ("new_owner_key", with(r#""new_owner_key":7777"#, r#""new_owner_key":777777"#)),
            ("people", with(&format!("[{PERSON}]"), "7777")),
            ("people", times(PERSON, 17)),
            ("people", with("true", "false")),
            ("people[0]", with("p7777", "P7777")),
            ("people[0]", with("N7777", "N7777 ")),
            ("people[0]", with("77w", "777")),
            ("people[0]", with("true", "7777")),
            ("people[0]", with(r#"["r7777"]"#, "7777")),
            ("people[0]", times(r#""r7777""#, 65)),
            ("people[0]", with("r7777", "R7777")),
            ("people[0]", times(r#""r7777""#, 2)),
            ("people[0]", with(&format!("[{KEY}]"), "7777")),
            ("people[0]", times(KEY, 9)),
            ("people[1]", times(PERSON, 2)),
            ("people[1]", with(PERSON, &format!("{PERSON},{}", PERSON.replace("p7777", "q7777")))),
            ("people[0].keys[0]", with(r#""7777""#, r#""77777""#)),
            ("people[0].keys[0]", with(r#""made":7777"#, r#""made":"7777""#)),
            ("people[0].keys[0]", with(r#""made":7777"#, r#""made":777777"#)),
            ("people[0].keys[0]", with(r#""passkey":"7777"#, "\"passkey\":\"7777\u{e4}")),
            ("people[0].keys[1]", times(KEY, 2)),
            ("sessions", with(&format!("[{SESSION}]"), "7777")),
            ("sessions", times(SESSION, 17)),
            ("sessions[0]", with(r#""mark":"7"#, r#""mark":"77"#)),
            ("sessions[0]", with(r#""person":"p7777""#, r#""person":"P7777""#)),
            ("sessions[0]", with(r#""person":"p7777""#, r#""person":"q7777""#)),
            ("sessions[0]", with(r#""key":"7777""#, r#""key":"77777""#)),
            ("sessions[0]", with(r#""key":"7777""#, r#""key":"77777777""#)),
            ("sessions[0]", with(r#""last_used":7777"#, r#""last_used":"7777""#)),
            ("sessions[0]", with(r#""last_used":7777"#, r#""last_used":777777"#)),
            ("sessions[0]", with(r#""began":7777"#, r#""began":17777"#)),
            ("sessions[1]", times(SESSION, 2)),
        ] {
            let sentence = Written::read(&text).expect_err(&text);
            assert!(sentence.starts_with(&format!("{place} ")) && !sentence.contains("7777"), "{sentence}");
            assert!(said.insert(sentence), "it has no sentence of its own: {text}");
        }
    }
}
