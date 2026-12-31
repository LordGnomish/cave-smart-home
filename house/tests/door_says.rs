use std::{cell::RefCell, fmt::Write as _};

use house::{
    door_says as says,
    link::{Asked, Waits, Whom},
    written::{Key, Person, Session},
};
use serde_json::Value;
use sha2::{Digest, Sha256};

const DAY: u64 = 86_400_000;

fn person(id: &str, name: &str, owner: bool) -> Person {
    Person { id: id.into(), name: name.into(), handle: [0; 16], owner, rooms: None, keys: Vec::new() }
}

fn key(id: &str, made: u64, passkey: &str) -> Key {
    Key { id: id.into(), made, passkey: passkey.into() }
}

fn session(mark: &str, person: &str, key: &str, began: u64, used: u64, yes: u64) -> Session {
    Session { mark: mark.into(), person: person.into(), key: key.into(), began, last_used: used, last_yes: yes }
}

fn waiting(digits: Option<&str>, accepted: bool) -> Waits {
    Waits { digits: digits.map(str::to_owned), accepted }
}

fn request(whom: Whom, name: Option<&str>, waits: Option<Waits>) -> Asked {
    Asked { whom, name: name.map(str::to_owned), waits }
}

fn check_json(actual: &str, expected: &str, fields: &[&str]) {
    assert_eq!(actual, expected);
    let value: Value = serde_json::from_str(actual).expect("door text must be JSON");
    let expected_value: Value = serde_json::from_str(expected).unwrap();
    assert_eq!(value, expected_value);
    let object = value.as_object().expect("door text must be an object");
    assert_eq!(object.len(), fields.len(), "wrong top-level field count");
    for field in fields {
        assert!(object.contains_key(*field), "missing field {field}");
    }
}

fn slow_base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        let mut indexes = vec![a >> 2, ((a & 3) << 4) | (b >> 4)];
        if chunk.len() > 1 {
            indexes.push(((b & 15) << 2) | (c >> 6));
        }
        if chunk.len() > 2 {
            indexes.push(c & 63);
        }
        for index in indexes {
            out.push(char::from(ALPHABET[usize::from(index)]));
        }
    }
    out
}

fn reference_digits(link: &str, person: &str, session: &str, key: &str) -> String {
    let input = format!("cave-door-1 digits\n{link}\n{person}\n{session}\n{key}\n");
    let hash = Sha256::digest(input.as_bytes());
    let first_eight: [u8; 8] = hash[..8].try_into().unwrap();
    format!("{:06}", u64::from_be_bytes(first_eight) % 1_000_000)
}

struct PeopleCase<'a> {
    word: &'static str,
    people: &'a [Person],
    open: &'a [&'a Session],
    asked: &'a [Asked],
    here: &'a str,
    expected: String,
}

#[test]
fn small_texts_are_exact_and_readable() {
    check_json(says::NOTHING, "{}", &[]);
    check_json(
        &says::ticket("TICKET", r#"{"sound":"bell","n":2}"#),
        r#"{"ticket":"TICKET","options":{"sound":"bell","n":2}}"#,
        &["ticket", "options"],
    );
    check_json(&says::look(Some("Robin")), r#"{"name":"Robin"}"#, &["name"]);
    check_json(&says::look(None), r#"{"name":null}"#, &["name"]);
    check_json(&says::brought(Some("042713")), r#"{"digits":"042713"}"#, &["digits"]);
    check_json(&says::brought(None), r#"{"digits":null}"#, &["digits"]);
    check_json(
        &says::waits(&waiting(Some("042713"), false)),
        r#"{"digits":"042713","accepted":false}"#,
        &["digits", "accepted"],
    );
    check_json(&says::waits(&waiting(None, true)), r#"{"digits":null,"accepted":true}"#, &["digits", "accepted"]);
    check_json(&says::invited("person-2", "LINK"), r#"{"person":"person-2","link":"LINK"}"#, &["person", "link"]);
}

#[test]
fn names_escape_quotes_backslashes_and_keep_unicode() {
    check_json(&says::look(Some("say \"hi\"")), r#"{"name":"say \"hi\""}"#, &["name"]);
    check_json(&says::look(Some("Robin\\")), r#"{"name":"Robin\\"}"#, &["name"]);
    let person = person("person-1", "Robin\\", true);
    let session = session("mark", "person-1", "key", 0, 7, 0);
    check_json(
        &says::me(&person, &session, None, 0),
        r#"{"person":"person-1","name":"Robin\\","owner":true,"yes":0,"new_owner_key":null}"#,
        &["person", "name", "owner", "yes", "new_owner_key"],
    );
    let asked = [request(Whom::New("person-2".into()), Some("Zoë \"李\""), None)];
    check_json(
        &says::people(&[], &[], &asked, "unknown", 0, &|_| false),
        r#"{"people":[{"person":"person-2","name":"Zoë \"李\"","owner":false,"waits":null,"keys":[],"sessions":[]}]}"#,
        &["people"],
    );
}

#[test]
fn every_me_time_is_rounded_up() {
    let now = 2 * DAY;
    let cases = [
        ("zero", now, 0),
        ("one", now - 1, 1),
        ("999", now - 999, 1),
        ("1000", now - 1000, 1),
        ("1001", now - 1001, 2),
        ("day", now - DAY, 86_400),
        ("future", now + 1, 0),
    ];
    for (word, last_yes, seconds) in cases {
        let person = person("person-1", "Alex", true);
        let session = session("mark", "person-1", "key", 0, 7, last_yes);
        let actual = says::me(&person, &session, None, now);
        let expected =
            format!(r#"{{"person":"person-1","name":"Alex","owner":true,"yes":{seconds},"new_owner_key":null}}"#);
        assert_eq!(actual, expected, "time case {word}");
        serde_json::from_str::<Value>(&actual).unwrap_or_else(|error| panic!("time case {word}: {error}"));
    }
}

#[test]
fn new_owner_key_expires_at_thirty_days() {
    let now = 40 * DAY;
    let person = person("person-1", "Alex", true);
    let session = session("mark", "person-1", "key", 0, 7, now);
    let cases = [
        ("recent", now - 1, "1"),
        ("before cutoff", now - (30 * DAY - 1), "2592000"),
        ("at cutoff", now - 30 * DAY, "null"),
        ("after cutoff", now - 30 * DAY - 1, "null"),
        ("future", now + 1, "0"),
    ];
    for (word, moment, field) in cases {
        let actual = says::me(&person, &session, Some(moment), now);
        let expected = format!(r#"{{"person":"person-1","name":"Alex","owner":true,"yes":0,"new_owner_key":{field}}}"#);
        assert_eq!(actual, expected, "new-owner-key case {word}");
        serde_json::from_str::<Value>(&actual).unwrap();
    }
}

#[test]
fn people_cases_include_nobody_one_and_a_crowd() {
    let now = 2 * DAY;
    let mut one = person("person-1", "Alex", true);
    one.keys = vec![key("key-1", now - DAY, "pass-1")];
    let one_session = session("mark-1", "person-1", "key-1", now - 1000, now, now);
    let one_open = [&one_session];
    let one_expected = concat!(
        r#"{"people":[{"person":"person-1","name":"Alex","owner":true,"waits":null,"#,
        r#""keys":[{"key":"key-1","made":86400,"syncs":true}],"sessions":["#,
        r#"{"session":"mark-1","key":"key-1","began":1,"used":0,"here":true}]}]}"#,
    )
    .to_owned();

    let mut crowd = Vec::new();
    let mut crowd_sessions = Vec::new();
    let mut crowd_expected = String::from("{\"people\":[");
    for p in 0..16_u64 {
        if p > 0 {
            crowd_expected.push(',');
        }
        let id = format!("person-{p}");
        let mut item = person(&id, &format!("Name {p}"), false);
        write!(crowd_expected, r#"{{"person":"person-{p}","name":"Name {p}","owner":false,"waits":null,"keys":["#)
            .unwrap();
        for k in 0..8_u64 {
            if k > 0 {
                crowd_expected.push(',');
            }
            item.keys.push(key(&format!("key-{p}-{k}"), now - (k + 1) * 1000, &format!("pass-{p}-{k}")));
            write!(crowd_expected, r#"{{"key":"key-{p}-{k}","made":{},"syncs":true}}"#, k + 1).unwrap();
        }
        crowd.push(item);
        crowd_expected.push_str("],\"sessions\":[");
        for s in 0..16_u64 {
            if s > 0 {
                crowd_expected.push(',');
            }
            crowd_sessions.push(session(
                &format!("mark-{p}-{s}"),
                &id,
                &format!("key-{p}-{}", s % 8),
                now - (s + 2) * 1000,
                now - s * 1000,
                now,
            ));
            write!(
                crowd_expected,
                r#"{{"session":"mark-{p}-{s}","key":"key-{p}-{}","began":{},"used":{s},"here":false}}"#,
                s % 8,
                s + 2
            )
            .unwrap();
        }
        crowd_expected.push_str("]}");
    }
    crowd_expected.push_str("]}");
    let crowd_open: Vec<&Session> = crowd_sessions.iter().collect();
    let cases = [
        PeopleCase {
            word: "nobody",
            people: &[],
            open: &[],
            asked: &[],
            here: "none",
            expected: "{\"people\":[]}".into(),
        },
        PeopleCase {
            word: "one",
            people: std::slice::from_ref(&one),
            open: &one_open,
            asked: &[],
            here: "mark-1",
            expected: one_expected,
        },
        PeopleCase {
            word: "sixteen",
            people: &crowd,
            open: &crowd_open,
            asked: &[],
            here: "unknown",
            expected: crowd_expected,
        },
    ];
    for case in cases {
        let actual = says::people(case.people, case.open, case.asked, case.here, now, &|_| true);
        assert_eq!(actual, case.expected, "people case {}", case.word);
        serde_json::from_str::<Value>(&actual).unwrap_or_else(|error| panic!("people case {}: {error}", case.word));
    }
}

#[test]
fn people_waits_use_first_match_for_book_owner_and_new() {
    let book =
        [person("person-1", "Alex", true), person("person-2", "Robin", false), person("person-4", "NoWait", false)];
    let asked = [
        request(Whom::Owner("person-1".into()), Some("Ignored"), Some(waiting(Some("111111"), true))),
        request(Whom::Person("person-2".into()), Some("Ignored"), Some(waiting(Some("222222"), false))),
        request(Whom::Person("person-2".into()), None, Some(waiting(Some("999999"), true))),
        request(Whom::Person("person-4".into()), None, None),
        request(Whom::Person("person-4".into()), None, Some(waiting(Some("888888"), true))),
        request(Whom::New("person-3".into()), Some("New"), Some(waiting(None, true))),
        request(Whom::Person("person-404".into()), None, Some(waiting(Some("404404"), false))),
        request(Whom::First, Some("First"), Some(waiting(Some("000000"), false))),
    ];
    let expected = concat!(
        r#"{"people":[{"person":"person-1","name":"Alex","owner":true,"waits":{"digits":"111111","accepted":true},"keys":[],"sessions":[]},"#,
        r#"{"person":"person-2","name":"Robin","owner":false,"waits":{"digits":"222222","accepted":false},"keys":[],"sessions":[]},"#,
        r#"{"person":"person-4","name":"NoWait","owner":false,"waits":null,"keys":[],"sessions":[]},"#,
        r#"{"person":"person-3","name":"New","owner":false,"waits":{"digits":null,"accepted":true},"keys":[],"sessions":[]}]}"#,
    );
    check_json(&says::people(&book, &[], &asked, "none", 0, &|_| true), expected, &["people"]);
}

#[test]
fn people_skip_unnamed_new_known_new_and_first() {
    let book = [person("person-1", "Alex", true)];
    let asked = [
        request(Whom::New("person-1".into()), Some("Duplicate"), Some(waiting(Some("111111"), true))),
        request(Whom::New("person-2".into()), None, Some(waiting(Some("222222"), false))),
        request(Whom::First, Some("First"), None),
        request(Whom::New("person-3".into()), Some("Third"), None),
    ];
    let expected = concat!(
        r#"{"people":[{"person":"person-1","name":"Alex","owner":true,"waits":null,"keys":[],"sessions":[]},"#,
        r#"{"person":"person-3","name":"Third","owner":false,"waits":null,"keys":[],"sessions":[]}]}"#,
    );
    check_json(&says::people(&book, &[], &asked, "none", 0, &|_| true), expected, &["people"]);
}

#[test]
fn people_exclude_other_and_closed_sessions() {
    let now = 2 * DAY;
    let book = [person("person-1", "Alex", false)];
    let own = session("own", "person-1", "key-a", now - DAY, now - 1001, now);
    let other = session("other", "person-2", "key-b", now, now, now);
    let closed = session("closed", "person-1", "key-c", now, now, now);
    let open = [&own, &other];
    let expected = concat!(
        r#"{"people":[{"person":"person-1","name":"Alex","owner":false,"waits":null,"keys":[],"sessions":["#,
        r#"{"session":"own","key":"key-a","began":86400,"used":2,"here":false}]}]}"#,
    );
    check_json(&says::people(&book, &open, &[], "none", now, &|_| true), expected, &["people"]);
    assert!(!says::people(&book, &open, &[], "none", now, &|_| true).contains(&closed.mark));
}

#[test]
fn people_mark_exactly_one_here_or_none_for_an_unknown_mark() {
    let now = 2 * DAY;
    let book = [person("person-1", "Alex", false)];
    let first = session("first", "person-1", "key-a", now, now - 1, now);
    let second = session("second", "person-1", "key-b", now - 999, now + 1, now);
    let open = [&first, &second];
    let expected = concat!(
        r#"{"people":[{"person":"person-1","name":"Alex","owner":false,"waits":null,"keys":[],"sessions":["#,
        r#"{"session":"first","key":"key-a","began":0,"used":1,"here":false},"#,
        r#"{"session":"second","key":"key-b","began":1,"used":0,"here":true}]}]}"#,
    );
    let marked = says::people(&book, &open, &[], "second", now, &|_| true);
    check_json(&marked, expected, &["people"]);
    assert_eq!(marked.matches("\"here\":true").count(), 1);
    let unknown = says::people(&book, &open, &[], "unknown", now, &|_| true);
    check_json(&unknown, &expected.replace("\"here\":true", "\"here\":false"), &["people"]);
}

#[test]
fn people_ask_syncs_with_each_passkey_and_nothing_else() {
    let now = 2 * DAY;
    let mut book_person = person("person-1", "Alex", false);
    book_person.keys = vec![key("a", now, "pass-a"), key("b", now - 1, "pass-b"), key("c", now - DAY, "pass-c")];
    let calls = RefCell::new(Vec::new());
    let syncs = |passkey: &str| {
        calls.borrow_mut().push(passkey.to_owned());
        passkey == "pass-b"
    };
    let actual = says::people(std::slice::from_ref(&book_person), &[], &[], "none", now, &syncs);
    let expected = concat!(
        r#"{"people":[{"person":"person-1","name":"Alex","owner":false,"waits":null,"keys":["#,
        r#"{"key":"a","made":0,"syncs":false},{"key":"b","made":1,"syncs":true},"#,
        r#"{"key":"c","made":86400,"syncs":false}],"sessions":[]}]}"#,
    );
    check_json(&actual, expected, &["people"]);
    assert_eq!(calls.borrow().as_slice(), &["pass-a".to_owned(), "pass-b".to_owned(), "pass-c".to_owned()]);
}

#[test]
fn word_matches_slow_base64url_for_one_hundred_rows() {
    assert_eq!(slow_base64url(b"foo"), "Zm9v");
    for row in 0..100_usize {
        let bytes: [u8; 32] = match row {
            0 => [0; 32],
            1 => [u8::MAX; 32],
            _ => std::array::from_fn(|i| ((row * 73 + i * 151 + i * i * 19) & 255) as u8),
        };
        let expected = slow_base64url(&bytes);
        let actual = says::word(bytes);
        assert_eq!(actual, expected, "word row {row}");
        assert_eq!(actual.len(), 43, "word row {row}");
    }
}

#[test]
fn mark_matches_sha256() {
    for text in ["", "a", "cave-door", "Zoë 李", "with\0byte"] {
        let hash = Sha256::digest(text.as_bytes());
        let mut expected = String::new();
        for byte in hash {
            write!(expected, "{byte:02x}").unwrap();
        }
        assert_eq!(says::mark(text), expected, "mark input {text:?}");
        assert_eq!(expected.len(), 64);
    }
}

#[test]
fn digits_match_the_rule_for_one_thousand_cases() {
    let mut attempt = 0;
    let zero_link = loop {
        let link = format!("zero-{attempt}");
        if reference_digits(&link, "person", "session", "key").starts_with('0') {
            break link;
        }
        attempt += 1;
    };
    let mut saw_leading_zero = false;
    for case in 0..1000 {
        let link = if case == 0 { zero_link.clone() } else { format!("link-{case}") };
        let person = format!("person-{case}");
        let session = format!("session-{}", 999 - case);
        let key = format!("key-{}", case * 31);
        let expected = reference_digits(&link, &person, &session, &key);
        let actual = says::digits(&link, &person, &session, &key);
        assert_eq!(actual, expected, "digits case {case}");
        assert_eq!(actual.len(), 6);
        assert!(actual.bytes().all(|byte| byte.is_ascii_digit()));
        saw_leading_zero |= actual.starts_with('0');
    }
    assert!(saw_leading_zero, "the cases need a result with a leading zero");
}

#[test]
fn digits_change_with_every_part_and_with_swapped_parts() {
    let base = says::digits("LINK", "PERSON", "SESSION", "KEY");
    assert_eq!(base, reference_digits("LINK", "PERSON", "SESSION", "KEY"));
    let cases = [
        ("link", ("OTHER", "PERSON", "SESSION", "KEY")),
        ("person", ("LINK", "OTHER", "SESSION", "KEY")),
        ("session", ("LINK", "PERSON", "OTHER", "KEY")),
        ("key", ("LINK", "PERSON", "SESSION", "OTHER")),
        ("swapped", ("LINK", "SESSION", "PERSON", "KEY")),
    ];
    for (word, (link, person, session, key)) in cases {
        let actual = says::digits(link, person, session, key);
        assert_eq!(actual, reference_digits(link, person, session, key), "digits case {word}");
        assert_ne!(actual, base, "digits did not change in case {word}");
    }
}

#[test]
fn person_id_is_hex_and_is_accepted_by_home_is_id() {
    let cases = [
        ([0; 8], "0000000000000000"),
        ([0, 1, 2, 3, 4, 5, 6, 7], "0001020304050607"),
        ([u8::MAX; 8], "ffffffffffffffff"),
    ];
    for (bytes, hex) in cases {
        let id = says::person_id(bytes);
        assert_eq!(id, format!("person-{hex}"));
        assert!(house::home::is_id(&id), "not an id: {id}");
    }
}
