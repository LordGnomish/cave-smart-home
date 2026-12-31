//! What the door of the home says: the text of each answer, and the four small things in them, which are words, marks, digits
//! and ids. It decides nothing. Every time that goes out is a number of whole seconds ago, rounded up, so nobody needs a
//! right clock to read it.

pub use crate::forms::mark;
use crate::link::{Asked, Waits, Whom};
use crate::written::{Key, Person, Session};
use sha2::{Digest, Sha256};

pub const NOTHING: &str = "{}";
/// For so long the home shows that an owner who had lost every key has got a new one.
const THIRTY_DAYS: u64 = 30 * 24 * 60 * 60 * 1000;

/// `options` is an object as a text already.
pub fn ticket(ticket: &str, options: &str) -> String {
    format!(r#"{{"ticket":{},"options":{options}}}"#, quoted(ticket))
}

/// The name that a link has. The very first person has none yet.
pub fn look(name: Option<&str>) -> String {
    format!(r#"{{"name":{}}}"#, quoted_or_null(name))
}

pub fn brought(digits: Option<&str>) -> String {
    format!(r#"{{"digits":{}}}"#, quoted_or_null(digits))
}

pub fn waits(waits: &Waits) -> String {
    format!(r#"{{"digits":{},"accepted":{}}}"#, quoted_or_null(waits.digits.as_deref()), waits.accepted)
}

pub fn invited(person: &str, link: &str) -> String {
    format!(r#"{{"person":{},"link":{}}}"#, quoted(person), quoted(link))
}

pub fn me(person: &Person, session: &Session, new_owner_key: Option<u64>, now: u64) -> String {
    let still_shown = new_owner_key.filter(|moment| now.saturating_sub(*moment) < THIRTY_DAYS);
    format!(
        r#"{{"person":{},"name":{},"owner":{},"yes":{},"new_owner_key":{}}}"#,
        quoted(&person.id),
        quoted(&person.name),
        person.owner,
        seconds_ago(now, session.last_yes),
        still_shown.map_or("null".to_owned(), |moment| seconds_ago(now, moment).to_string())
    )
}

/// Everybody in the book, and behind them whoever is new and has a link. `open` are the sessions that are open now, `asked`
/// the links of the session that asks, and `here` its mark. `syncs` says it for the passkey text of a key.
pub fn people(
    people: &[Person],
    open: &[&Session],
    asked: &[Asked],
    here: &str,
    now: u64,
    syncs: &dyn Fn(&str) -> bool,
) -> String {
    let known = people.iter().map(|person| {
        let is_for = |asked: &&Asked| matches!(&asked.whom, Whom::Person(id) | Whom::Owner(id) if *id == person.id);
        let waiting = asked.iter().find(is_for).and_then(|asked| asked.waits.as_ref());
        let keys = person.keys.iter().map(|one| key(one, now, syncs));
        let sessions = open.iter().filter(|one| one.person == person.id).map(|one| session(one, here, now));
        one_person(&person.id, &person.name, person.owner, waiting, &list(keys), &list(sessions))
    });
    let new = asked.iter().filter_map(|asked| match (&asked.whom, &asked.name) {
        (Whom::New(id), Some(name)) if people.iter().all(|person| person.id != *id) => {
            Some(one_person(id, name, false, asked.waits.as_ref(), "[]", "[]"))
        }
        _ => None,
    });
    format!(r#"{{"people":{}}}"#, list(known.chain(new)))
}

/// 32 bytes of chance in base64url without `=`.
pub fn word(chance: [u8; 32]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    // 256 bits are 42 signs with six bits each, and one sign with the last four and two zeros.
    let bit = |place: usize| usize::from(chance.get(place / 8).is_some_and(|byte| byte >> (7 - place % 8) & 1 == 1));
    let sign = |number: usize| (number * 6..number * 6 + 6).fold(0, |bits, place| bits << 1 | bit(place));
    (0..43).map(|number| char::from(SIGNS[sign(number)])).collect()
}

/// What stands on both screens. Whoever stands in between has another link or another key, and so other digits.
pub fn digits(link: &str, person: &str, session: &str, key: &str) -> String {
    let sum = Sha256::digest(format!("cave-door-1 digits\n{link}\n{person}\n{session}\n{key}\n"));
    let number = sum.iter().take(8).fold(0, |number, byte| number << 8 | u64::from(*byte));
    format!("{:06}", number % 1_000_000)
}

pub fn person_id(chance: [u8; 8]) -> String {
    format!("person-{:016x}", u64::from_be_bytes(chance))
}

fn one_person(id: &str, name: &str, owner: bool, waiting: Option<&Waits>, keys: &str, sessions: &str) -> String {
    let waiting = waiting.map_or("null".to_owned(), waits);
    let (id, name) = (quoted(id), quoted(name));
    format!(r#"{{"person":{id},"name":{name},"owner":{owner},"waits":{waiting},"keys":{keys},"sessions":{sessions}}}"#)
}

fn key(key: &Key, now: u64, syncs: &dyn Fn(&str) -> bool) -> String {
    let (id, made, syncs) = (quoted(&key.id), seconds_ago(now, key.made), syncs(&key.passkey));
    format!(r#"{{"key":{id},"made":{made},"syncs":{syncs}}}"#)
}

fn session(session: &Session, here: &str, now: u64) -> String {
    format!(
        r#"{{"session":{},"key":{},"began":{},"used":{},"here":{}}}"#,
        quoted(&session.mark),
        quoted(&session.key),
        seconds_ago(now, session.began),
        seconds_ago(now, session.last_used),
        session.mark == here
    )
}

fn list(texts: impl Iterator<Item = String>) -> String {
    format!("[{}]", texts.collect::<Vec<_>>().join(","))
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', r"\\").replace('"', "\\\""))
}

fn quoted_or_null(text: Option<&str>) -> String {
    text.map_or("null".to_owned(), quoted)
}

/// A moment after now is 0 seconds ago.
fn seconds_ago(now: u64, moment: u64) -> u64 {
    now.saturating_sub(moment).div_ceil(1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{Asked, Waits, Whom};
    use crate::written::Key;

    fn key_of(id: &str, made: u64, passkey: &str) -> Key {
        Key { id: id.into(), made, passkey: passkey.into() }
    }
    fn person_of(id: &str, name: &str, owner: bool, keys: Vec<Key>) -> Person {
        Person { id: id.into(), name: name.into(), handle: [0; 16], owner, rooms: None, keys }
    }
    fn session_of(mark: &str, person: &str) -> Session {
        Session { mark: mark.into(), person: person.into(), key: "k".into(), began: 0, last_used: 0, last_yes: 0 }
    }
    fn waits_of(digits: Option<&str>, accepted: bool) -> Waits {
        Waits { digits: digits.map(str::to_owned), accepted }
    }
    fn asked_of(whom: Whom, name: Option<&str>, waits: Option<Waits>) -> Asked {
        Asked { whom, name: name.map(str::to_owned), waits }
    }

    #[test]
    fn the_small_texts_are_exact() {
        assert_eq!(NOTHING, "{}");
        assert_eq!(ticket("t-1", "{\"a\":1}"), "{\"ticket\":\"t-1\",\"options\":{\"a\":1}}");
        assert_eq!(look(Some("Robin")), "{\"name\":\"Robin\"}");
        assert_eq!(brought(Some("042713")), "{\"digits\":\"042713\"}");
        assert_eq!(waits(&waits_of(Some("042713"), false)), "{\"digits\":\"042713\",\"accepted\":false}");
        assert_eq!(waits(&waits_of(None, true)), "{\"digits\":null,\"accepted\":true}");
        assert_eq!(invited("person-2", "L1"), "{\"person\":\"person-2\",\"link\":\"L1\"}");
    }
    #[test]
    fn times_round_up_and_survive_the_edges() {
        assert_eq!(seconds_ago(1_000, 1_000), 0);
        assert_eq!(seconds_ago(1_001, 1_000), 1);
        assert_eq!(seconds_ago(2_000, 1_000), 1);
        assert_eq!(seconds_ago(2_001, 1_000), 2);
        assert_eq!(seconds_ago(999, 1_000), 0);
        assert_eq!(seconds_ago(u64::MAX, 0), 18_446_744_073_709_552);
        let p = person_of("p1", "Alex", true, vec![]);
        let mut s = session_of("M", "p1");
        s.last_yes = 60_000;
        let got = me(&p, &s, None, 100_000);
        assert_eq!(got, "{\"person\":\"p1\",\"name\":\"Alex\",\"owner\":true,\"yes\":40,\"new_owner_key\":null}");
        let now = 3_000_000_000;
        let got = me(&p, &s, Some(now - THIRTY_DAYS), now);
        assert!(got.ends_with("\"new_owner_key\":null}"));
        let got = me(&p, &s, Some(now - THIRTY_DAYS + 1), now);
        assert!(got.ends_with("\"new_owner_key\":2592000}"));
        let got = me(&p, &s, Some(now + 5_000), now);
        assert!(got.ends_with("\"new_owner_key\":0}"));
    }
    #[test]
    fn names_keep_quotation_backslash_and_letters_of_other_languages() {
        let name = "\"\\é🚪";
        assert_eq!(look(Some(name)), "{\"name\":\"\\\"\\\\é🚪\"}");
        let p = person_of("p1", name, false, vec![]);
        let s = session_of("M", "p1");
        let got = me(&p, &s, None, 0);
        assert!(got.starts_with("{\"person\":\"p1\",\"name\":\"\\\"\\\\é🚪\""));
        assert!(got.ends_with("\"owner\":false,\"yes\":0,\"new_owner_key\":null}"));
        let got = people(&[p], &[], &[], "M", 0, &|_| false);
        let mut wanted = String::from("{\"people\":[{\"person\":\"p1\",");
        wanted.push_str("\"name\":\"\\\"\\\\é🚪\",\"owner\":false,");
        wanted.push_str("\"waits\":null,\"keys\":[],\"sessions\":[]}]}");
        assert_eq!(got, wanted);
    }
    #[test]
    fn people_lists_the_book_the_open_sessions_and_the_new_asks() {
        let book = vec![
            person_of("p1", "Alex", true, vec![key_of("k1", 1_000, "pk-1")]),
            person_of("p2", "Robin", false, vec![key_of("k9", 0, "pk-2")]),
        ];
        let mut s1 = session_of("M1", "p1");
        s1.began = 5_000;
        s1.last_used = 100;
        let open: [&Session; 3] = [&s1, &session_of("M2", "p9"), &session_of("M3", "p2")];
        let asked = vec![
            asked_of(Whom::Owner("p1".into()), Some("Al"), Some(waits_of(Some("111111"), true))),
            asked_of(Whom::Person("p2".into()), Some("Bobby"), Some(waits_of(Some("042713"), false))),
            asked_of(Whom::Person("p2".into()), None, Some(waits_of(Some("999999"), true))),
            asked_of(Whom::New("p4".into()), Some("New"), Some(waits_of(None, false))),
            asked_of(Whom::New("p2".into()), Some("Dup"), None),
            asked_of(Whom::New("p5".into()), None, None),
            asked_of(Whom::First, Some("First"), None),
        ];
        let got = people(&book, &open, &asked, "M1", 10_000, &|p| p == "pk-1");
        let mut wanted = String::from("{\"people\":[");
        wanted.push_str("{\"person\":\"p1\",\"name\":\"Alex\",\"owner\":true,");
        wanted.push_str("\"waits\":{\"digits\":\"111111\",\"accepted\":true},");
        wanted.push_str("\"keys\":[{\"key\":\"k1\",\"made\":9,\"syncs\":true}],");
        wanted.push_str("\"sessions\":[{\"session\":\"M1\",\"key\":\"k\",");
        wanted.push_str("\"began\":5,\"used\":10,\"here\":true}]},");
        wanted.push_str("{\"person\":\"p2\",\"name\":\"Robin\",\"owner\":false,");
        wanted.push_str("\"waits\":{\"digits\":\"042713\",\"accepted\":false},");
        wanted.push_str("\"keys\":[{\"key\":\"k9\",\"made\":10,\"syncs\":false}],");
        wanted.push_str("\"sessions\":[{\"session\":\"M3\",\"key\":\"k\",");
        wanted.push_str("\"began\":10,\"used\":10,\"here\":false}]},");
        wanted.push_str("{\"person\":\"p4\",\"name\":\"New\",\"owner\":false,");
        wanted.push_str("\"waits\":{\"digits\":null,\"accepted\":false},");
        wanted.push_str("\"keys\":[],\"sessions\":[]}");
        wanted.push_str("]}");
        assert_eq!(got, wanted);
    }
    #[test]
    fn word_is_base64url_without_padding() {
        assert_eq!(word([0; 32]).len(), 43);
        assert_eq!(word([0; 32]), "A".repeat(43));
        assert_eq!(word([255; 32]), format!("{}8", "_".repeat(42)));
        let mixed = word([0xfb; 32]);
        assert_eq!(mixed.len(), 43);
        for sign in mixed.chars() {
            assert!(sign.is_ascii_alphanumeric() || sign == '-' || sign == '_');
        }
    }
    #[test]
    fn mark_digits_and_person_id_are_exact() {
        assert_eq!(mark(""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(mark("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let got = digits("L", "P", "S", "K");
        assert_eq!(got.len(), 6);
        assert!(got.bytes().all(|b| b.is_ascii_digit()));
        assert_eq!(person_id([0xde, 0xad, 0xbe, 0xef, 0, 0x11, 0x22, 0xff]), "person-deadbeef001122ff");
    }
}
