//! Tests for the book of the house, written from the description of the card
//! alone. Every test has cases with a word for each one, and the word names
//! the case when the test fails. The chance in the last test follows a small
//! rule of its own and no other crate.

use decisions::answer::{self, Decision, Question, Right, Session};
use house::book::Book;

const MAX: u64 = 9_007_199_254_740_991;
const DAY: u64 = 24 * 60 * 60 * 1000;
const FORM: &str = "\"house-book-1\"";
const MARK_A: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const MARK_B: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
const MARK_C: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const MARK_D: &str = "1111111111111111111111111111111111111111111111111111111111111111";

fn num(n: u64) -> String {
    n.to_string()
}

fn root(form: &str, latest: &str, people: &str, sessions: &str) -> String {
    format!("{{\"form\":{form},\"latest\":{latest},\"people\":{people},\"sessions\":{sessions}}}")
}

fn person(id: &str, owner: &str, rooms: &str, key: &str) -> String {
    format!("{{\"id\":\"{id}\",\"owner\":{owner},\"rooms\":{rooms},\"key_taken_away\":{key}}}")
}

fn session(mark: &str, who: &str, began: &str, last_used: &str, closed: &str, last_yes: &str) -> String {
    format!(
        "{{\"mark\":\"{mark}\",\"person\":\"{who}\",\"began\":{began},\"last_used\":{last_used},\"closed\":{closed},\"last_yes\":{last_yes}}}"
    )
}

fn one_person(id: &str, owner: bool, rooms: &str, key: Option<u64>) -> String {
    let owner = if owner { "true" } else { "false" };
    let key = match key {
        Some(k) => num(k),
        None => "null".to_string(),
    };
    person(id, owner, rooms, &key)
}

fn one_session(mark: &str, who: &str, began: u64, last_used: u64, closed: bool, last_yes: Option<u64>) -> String {
    let closed = if closed { "true" } else { "false" };
    let yes = match last_yes {
        Some(y) => num(y),
        None => "null".to_string(),
    };
    session(mark, who, &num(began), &num(last_used), closed, &yes)
}

fn book_of(latest: u64, people: &[String], sessions: &[String]) -> String {
    root(FORM, &num(latest), &format!("[{}]", people.join(",")), &format!("[{}]", sessions.join(",")))
}

fn rooms_list(n: usize) -> String {
    let rooms: Vec<String> = (0..n).map(|i| format!("\"r{i}\"")).collect();
    format!("[{}]", rooms.join(","))
}

fn with_extra(one: &str) -> String {
    format!("{},\"extra\":1}}", &one[..one.len() - 1])
}

fn example_text() -> String {
    book_of(
        1_798_550_000_000,
        &[
            one_person("person-1", true, "null", None),
            one_person("person-2", false, "[\"room-1\"]", Some(1_798_540_000_000)),
        ],
        &[one_session(MARK_A, "person-1", 1_798_540_000_000, 1_798_549_000_000, false, None)],
    )
}

fn taken(text: &str) -> Book {
    Book::read(text).unwrap_or_else(|sentence| panic!("should be taken: {sentence}"))
}

fn refused(text: &str) -> String {
    Book::read(text).expect_err("should be refused")
}

fn state(book: &Book) -> Session {
    book.moment(Some(MARK_A), true).session.unwrap()
}

#[test]
fn the_example_is_taken_and_written() {
    let book = taken(&example_text());
    assert_eq!(format!("{book:?}"), "Book { .. }", "the Debug says only this");
    let written = book.write();
    assert!(written.contains("house-book-1"), "the form is in the text");
    let lines = written.matches('\n').count();
    assert!(lines >= 3, "two people and one session, one in a line: {lines} lines");
    let first = written.find("person-1").unwrap();
    let second = written.find("person-2").unwrap();
    assert!(first < second, "the people stand in the order they came");
    assert!(written.contains(MARK_A), "the session is in the text");
    assert_eq!(written, book.write(), "the same book gives the same text");
    assert_eq!(written, taken(&written).write(), "read of the writing writes the same");
}

#[test]
fn plain_books_are_taken() {
    let many_people: Vec<String> = (0..16).map(|i| one_person(&format!("p{i}"), false, "[]", None)).collect();
    let many_sessions: Vec<String> =
        (0..256).map(|i| one_session(&format!("{i:064x}"), "p0", 0, 0, false, None)).collect();
    let cases: Vec<(&str, String)> = vec![
        ("the example of the card", example_text()),
        ("no people and no sessions", book_of(0, &[], &[])),
        (
            "zero everywhere",
            book_of(0, &[one_person("a", true, "null", Some(0))], &[one_session(MARK_A, "a", 0, 0, false, Some(0))]),
        ),
        ("sixteen people", book_of(1000, &many_people, &[])),
        ("two hundred fifty six sessions", book_of(1000, &[one_person("p0", true, "null", None)], &many_sessions)),
        ("sixty four rooms", book_of(1000, &[one_person("a", false, &rooms_list(64), None)], &[])),
        ("rooms may be empty", book_of(1000, &[one_person("a", false, "[]", None)], &[])),
    ];
    for (word, text) in &cases {
        let book = Book::read(text).unwrap_or_else(|sentence| panic!("{word}: {sentence}"));
        let written = book.write();
        assert_eq!(written, taken(&written).write(), "{word}: write, read, write");
    }
}

#[test]
fn fields_missing_extra_wrong_null_or_twice() {
    let p = one_person("person-1", true, "null", None);
    let s = one_session(MARK_A, "person-1", 1000, 1000, false, None);
    let mut cases: Vec<(&str, String, Option<&str>)> = Vec::new();
    let mut add = |word: &'static str, text: String, place: Option<&'static str>| cases.push((word, text, place));
    let wrap_people = |one: String| root(FORM, "1000", &format!("[{one}]"), "[]");
    let wrap_sessions = |one: String| root(FORM, "1000", &format!("[{p}]"), &format!("[{one}]"));

    add("form missing", "{\"latest\":1000,\"people\":[],\"sessions\":[]}".to_string(), None);
    add("latest missing", "{\"form\":\"house-book-1\",\"people\":[],\"sessions\":[]}".to_string(), None);
    add("people missing", "{\"form\":\"house-book-1\",\"latest\":1000,\"sessions\":[]}".to_string(), None);
    add("sessions missing", "{\"form\":\"house-book-1\",\"latest\":1000,\"people\":[]}".to_string(), None);
    add(
        "one more at the root",
        format!("{{\"form\":{FORM},\"latest\":1000,\"people\":[],\"sessions\":[],\"extra\":1}}"),
        None,
    );
    add("form is a number", root("1", "1000", "[]", "[]"), None);
    add("form is null", root("null", "1000", "[]", "[]"), None);
    add("form is another word", root("\"house-book-2\"", "1000", "[]", "[]"), None);
    add(
        "form twice",
        format!("{{\"form\":{FORM},\"form\":{FORM},\"latest\":1000,\"people\":[],\"sessions\":[]}}"),
        None,
    );
    add("latest is a text", root(FORM, "\"1000\"", "[]", "[]"), None);
    add("latest is null", root(FORM, "null", "[]", "[]"), None);
    add("latest is true", root(FORM, "true", "[]", "[]"), None);
    add("people is a number", root(FORM, "1000", "1", "[]"), None);
    add("people is null", root(FORM, "1000", "null", "[]"), None);
    add("people holds no person", root(FORM, "1000", "[1]", "[]"), None);
    add("sessions is an object", root(FORM, "1000", "[]", "{}"), None);
    add("sessions is null", root(FORM, "1000", "[]", "null"), None);
    add("sessions holds no session", root(FORM, "1000", "[]", "[null]"), None);

    add(
        "person without id",
        wrap_people("{\"owner\":true,\"rooms\":null,\"key_taken_away\":null}".to_string()),
        Some("people[0]"),
    );
    add(
        "person without owner",
        wrap_people("{\"id\":\"person-1\",\"rooms\":null,\"key_taken_away\":null}".to_string()),
        Some("people[0]"),
    );
    add(
        "person without rooms",
        wrap_people("{\"id\":\"person-1\",\"owner\":true,\"key_taken_away\":null}".to_string()),
        Some("people[0]"),
    );
    add(
        "person without key",
        wrap_people("{\"id\":\"person-1\",\"owner\":true,\"rooms\":null}".to_string()),
        Some("people[0]"),
    );
    add("person with one more", wrap_people(with_extra(&p)), Some("people[0]"));
    add(
        "id is a number",
        wrap_people("{\"id\":1,\"owner\":true,\"rooms\":null,\"key_taken_away\":null}".to_string()),
        Some("people[0]"),
    );
    add(
        "id is null",
        wrap_people("{\"id\":null,\"owner\":true,\"rooms\":null,\"key_taken_away\":null}".to_string()),
        Some("people[0]"),
    );
    add(
        "id twice",
        wrap_people(
            "{\"id\":\"person-1\",\"id\":\"person-2\",\"owner\":true,\"rooms\":null,\"key_taken_away\":null}"
                .to_string(),
        ),
        None,
    );
    add(
        "owner is a text",
        wrap_people("{\"id\":\"person-1\",\"owner\":\"true\",\"rooms\":null,\"key_taken_away\":null}".to_string()),
        Some("people[0]"),
    );
    add(
        "owner is null",
        wrap_people("{\"id\":\"person-1\",\"owner\":null,\"rooms\":null,\"key_taken_away\":null}".to_string()),
        Some("people[0]"),
    );
    add(
        "rooms is a number",
        wrap_people("{\"id\":\"person-1\",\"owner\":true,\"rooms\":1,\"key_taken_away\":null}".to_string()),
        Some("people[0]"),
    );
    add(
        "rooms is a text",
        wrap_people("{\"id\":\"person-1\",\"owner\":true,\"rooms\":\"all\",\"key_taken_away\":null}".to_string()),
        Some("people[0]"),
    );
    add(
        "rooms holds a number",
        wrap_people("{\"id\":\"person-1\",\"owner\":true,\"rooms\":[1],\"key_taken_away\":null}".to_string()),
        Some("people[0]"),
    );
    add(
        "key is a text",
        wrap_people("{\"id\":\"person-1\",\"owner\":true,\"rooms\":null,\"key_taken_away\":\"1000\"}".to_string()),
        Some("people[0]"),
    );

    add(
        "session without mark",
        wrap_sessions(
            "{\"person\":\"person-1\",\"began\":1000,\"last_used\":1000,\"closed\":false,\"last_yes\":null}"
                .to_string(),
        ),
        Some("sessions[0]"),
    );
    add(
        "session without person",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"began\":1000,\"last_used\":1000,\"closed\":false,\"last_yes\":null}}"
        )),
        Some("sessions[0]"),
    );
    add(
        "session without began",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":\"person-1\",\"last_used\":1000,\"closed\":false,\"last_yes\":null}}"
        )),
        Some("sessions[0]"),
    );
    add(
        "session without last_used",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":\"person-1\",\"began\":1000,\"closed\":false,\"last_yes\":null}}"
        )),
        Some("sessions[0]"),
    );
    add(
        "session without closed",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":\"person-1\",\"began\":1000,\"last_used\":1000,\"last_yes\":null}}"
        )),
        Some("sessions[0]"),
    );
    add(
        "session without last_yes",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":\"person-1\",\"began\":1000,\"last_used\":1000,\"closed\":false}}"
        )),
        Some("sessions[0]"),
    );
    add("session with one more", wrap_sessions(with_extra(&s)), Some("sessions[0]"));
    add(
        "mark is a number",
        wrap_sessions(
            "{\"mark\":1,\"person\":\"person-1\",\"began\":1000,\"last_used\":1000,\"closed\":false,\"last_yes\":null}"
                .to_string(),
        ),
        Some("sessions[0]"),
    );
    add("mark is null", wrap_sessions("{\"mark\":null,\"person\":\"person-1\",\"began\":1000,\"last_used\":1000,\"closed\":false,\"last_yes\":null}".to_string()), Some("sessions[0]"));
    add(
        "session person is a number",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":1,\"began\":1000,\"last_used\":1000,\"closed\":false,\"last_yes\":null}}"
        )),
        Some("sessions[0]"),
    );
    add(
        "began is a text",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":\"person-1\",\"began\":\"1000\",\"last_used\":1000,\"closed\":false,\"last_yes\":null}}"
        )),
        Some("sessions[0]"),
    );
    add(
        "began is null",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":\"person-1\",\"began\":null,\"last_used\":1000,\"closed\":false,\"last_yes\":null}}"
        )),
        Some("sessions[0]"),
    );
    add(
        "last_used is null",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":\"person-1\",\"began\":1000,\"last_used\":null,\"closed\":false,\"last_yes\":null}}"
        )),
        Some("sessions[0]"),
    );
    add(
        "closed is a number",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":\"person-1\",\"began\":1000,\"last_used\":1000,\"closed\":1,\"last_yes\":null}}"
        )),
        Some("sessions[0]"),
    );
    add(
        "closed is null",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":\"person-1\",\"began\":1000,\"last_used\":1000,\"closed\":null,\"last_yes\":null}}"
        )),
        Some("sessions[0]"),
    );
    add(
        "last_yes is true",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":\"person-1\",\"began\":1000,\"last_used\":1000,\"closed\":false,\"last_yes\":true}}"
        )),
        Some("sessions[0]"),
    );
    add(
        "last_yes twice",
        wrap_sessions(format!(
            "{{\"mark\":\"{MARK_A}\",\"person\":\"person-1\",\"began\":1000,\"last_used\":1000,\"closed\":false,\"last_yes\":null,\"last_yes\":null}}"
        )),
        None,
    );

    for (word, text, place) in cases {
        let sentence = match Book::read(&text) {
            Ok(_) => panic!("{word}: was taken"),
            Err(sentence) => sentence,
        };
        if let Some(place) = place {
            assert!(sentence.contains(place), "{word}: the sentence names {place}: {sentence}");
        }
    }
}

#[test]
fn moments_that_are_not_plain_whole_numbers() {
    let bads = ["-1", "-0", "1.5", "1e3", "01", "00", "9007199254740992"];
    let mut cases: Vec<(String, String, Option<&str>)> = Vec::new();
    for bad in bads {
        // A 0 in front is no number of JSON at all, so the reader refuses the whole text, and there is no place.
        let at = |place: &'static str| (bad != "01" && bad != "00").then_some(place);
        let people = format!("[{}]", person("person-1", "true", "null", "null"));
        cases.push((format!("latest is {bad}"), root(FORM, bad, &people, "[]"), None));
        let with = |began: &str, used: &str, yes: &str| {
            root(FORM, "1000", &people, &format!("[{}]", session(MARK_A, "person-1", began, used, "false", yes)))
        };
        cases.push((format!("began is {bad}"), with(bad, "1000", "null"), at("sessions[0]")));
        cases.push((format!("last_used is {bad}"), with("1000", bad, "null"), at("sessions[0]")));
        cases.push((format!("last_yes is {bad}"), with("1000", "1000", bad), at("sessions[0]")));
        cases.push((
            format!("key is {bad}"),
            root(FORM, "1000", &format!("[{}]", person("person-1", "true", "null", bad)), "[]"),
            at("people[0]"),
        ));
    }
    for (word, text, place) in cases {
        let sentence = match Book::read(&text) {
            Ok(_) => panic!("{word}: was taken"),
            Err(sentence) => sentence,
        };
        if let Some(place) = place {
            assert!(sentence.contains(place), "{word}: the sentence names {place}: {sentence}");
        }
    }
}

#[test]
fn what_stands_twice_or_has_the_wrong_shape() {
    let p1 = one_person("zqx", true, "null", None);
    let text = book_of(1000, &[p1.clone(), one_person("person-2", false, "null", None), p1.clone()], &[]);
    let sentence = refused(&text);
    assert!(sentence.contains("people[2]"), "the second one is named: {sentence}");
    assert!(!sentence.contains("zqx"), "no id in the sentence: {sentence}");

    let text = book_of(
        1000,
        &[one_person("person-1", true, "null", None)],
        &[one_session(MARK_A, "person-1", 0, 0, false, None), one_session(MARK_A, "person-1", 0, 0, false, None)],
    );
    let sentence = refused(&text);
    assert!(sentence.contains("sessions[1]"), "the second one is named: {sentence}");
    assert!(!sentence.contains(MARK_A), "no mark in the sentence: {sentence}");

    let text = book_of(1000, &[one_person("person-1", false, "[\"zq-room\",\"zq-room\"]", None)], &[]);
    let sentence = refused(&text);
    assert!(sentence.contains("people[0]"), "the person is named: {sentence}");
    assert!(!sentence.contains("zq-room"), "no room id in the sentence: {sentence}");

    let text =
        book_of(1000, &[one_person("person-1", true, "null", None)], &[one_session(MARK_A, "zq9", 0, 0, false, None)]);
    let sentence = refused(&text);
    assert!(sentence.contains("sessions[0]"), "the session is named: {sentence}");
    assert!(!sentence.contains("zq9"), "no id in the sentence: {sentence}");

    let marks: Vec<(&str, String)> = vec![
        ("63 signs", MARK_A[..63].to_string()),
        ("65 signs", format!("{MARK_A}a")),
        ("large letters", "0123456789ABCDEF".repeat(4)),
        ("the letter g", format!("g{}", &MARK_A[..63])),
    ];
    for (word, mark) in &marks {
        let text = book_of(
            1000,
            &[one_person("person-1", true, "null", None)],
            &[one_session(mark, "person-1", 0, 0, false, None)],
        );
        let sentence = refused(&text);
        assert!(sentence.contains("sessions[0]"), "{word}: the session is named: {sentence}");
        assert!(!sentence.contains(mark), "{word}: no mark in the sentence: {sentence}");
    }

    let ids: Vec<(&str, String)> = vec![
        ("empty", String::new()),
        ("65 signs", "z".repeat(65)),
        ("begins with a point", ".zq".to_string()),
        ("begins with a dash", "-zq".to_string()),
        ("a large letter", "Zq".to_string()),
        ("a space", "z q".to_string()),
    ];
    for (word, id) in &ids {
        let text = book_of(1000, &[one_person(id, true, "null", None)], &[]);
        let sentence = refused(&text);
        assert!(sentence.contains("people[0]"), "{word}: the person is named: {sentence}");
        if !id.is_empty() {
            assert!(!sentence.contains(id), "{word}: no id in the sentence: {sentence}");
        }
    }

    let text = book_of(1000, &[one_person("person-1", false, "[\"zq room\"]", None)], &[]);
    let sentence = refused(&text);
    assert!(sentence.contains("people[0]"), "the person is named: {sentence}");
    assert!(!sentence.contains("zq room"), "no room id in the sentence: {sentence}");
}

#[test]
fn last_used_before_began_and_moments_after_latest() {
    let p = one_person("person-1", true, "null", None);
    let cases: Vec<(&str, String, &str)> = vec![
        (
            "last_used before began",
            book_of(1000, std::slice::from_ref(&p), &[one_session(MARK_A, "person-1", 500, 499, false, None)]),
            "sessions[0]",
        ),
        (
            "began after latest",
            book_of(1000, std::slice::from_ref(&p), &[one_session(MARK_A, "person-1", 1001, 1001, false, None)]),
            "sessions[0]",
        ),
        (
            "last_used after latest",
            book_of(1000, std::slice::from_ref(&p), &[one_session(MARK_A, "person-1", 1000, 1001, false, None)]),
            "sessions[0]",
        ),
        (
            "last_yes after latest",
            book_of(1000, std::slice::from_ref(&p), &[one_session(MARK_A, "person-1", 1000, 1000, false, Some(1001))]),
            "sessions[0]",
        ),
        ("key after latest", book_of(1000, &[one_person("person-1", true, "null", Some(1001))], &[]), "people[0]"),
    ];
    for (word, text, place) in cases {
        let sentence = match Book::read(&text) {
            Ok(_) => panic!("{word}: was taken"),
            Err(sentence) => sentence,
        };
        assert!(sentence.contains(place), "{word}: the sentence names {place}: {sentence}");
    }
}

#[test]
fn the_limits_of_the_book_and_of_the_reader() {
    let people: Vec<String> = (0..17).map(|i| one_person(&format!("p{i}"), false, "null", None)).collect();
    let _ = refused(&book_of(1000, &people, &[]));
    let _ = taken(&book_of(1000, &people[..16], &[]));
    let sessions: Vec<String> = (0..257).map(|i| one_session(&format!("{i:064x}"), "p0", 0, 0, false, None)).collect();
    let _ = refused(&book_of(1000, &[one_person("p0", true, "null", None)], &sessions));
    let _ = taken(&book_of(1000, &[one_person("p0", true, "null", None)], &sessions[..256]));
    let _ = refused(&book_of(1000, &[one_person("a", false, &rooms_list(65), None)], &[]));
    let _ = taken(&book_of(1000, &[one_person("a", false, &rooms_list(64), None)], &[]));
}

#[test]
fn what_the_reader_itself_refuses() {
    let good = example_text();
    let cut = good[..good.len() - 5].to_string();
    let spaces = " ".repeat(300 * 1024);
    let big = format!("{good}{spaces}");
    let twice = format!("{{\"form\":{FORM},\"form\":{FORM},\"latest\":1000,\"people\":[],\"sessions\":[]}}");
    let too_deep = root(FORM, "1000", &format!("[{}]", person("a", "true", "[[]]", "null")), "[]");
    let messages = [refused(&cut), refused(&big), refused(&twice), refused(&too_deep)];
    for message in &messages {
        assert!(!message.contains("people["), "no place for the reader: {message}");
        assert!(!message.contains("sessions["), "no place for the reader: {message}");
    }
    assert!(
        messages[0] != messages[1] && messages[1] != messages[2] && messages[0] != messages[2],
        "each of the three reasons has its own sentence"
    );
}

#[test]
fn write_read_write_is_the_same_text() {
    let mut book = taken(&example_text());
    let check = |book: &mut Book| {
        let once = book.write();
        assert_eq!(once, book.write(), "the same book gives the same text");
        assert_eq!(once, taken(&once).write(), "read of the writing writes the same again");
    };
    check(&mut book);
    book.time(Some(1_798_560_000_000));
    check(&mut book);
    let now = book.moment(Some(MARK_A), true);
    let written = answer::what_is_written_down(now).unwrap();
    book.writes_down(MARK_A, written);
    check(&mut book);
    book.the_owner_says_it_is(1_798_555_000_000);
    check(&mut book);
}

#[test]
fn what_the_clock_is_worth() {
    let latest = 1_798_550_000_000;
    let mut book = taken(&example_text());
    assert_eq!(book.time(None), None, "the clock was not set yet");
    assert_eq!(book.time(Some(latest)), Some(latest), "the house time itself");
    assert_eq!(book.time(Some(latest - 1)), Some(latest), "back by one");
    assert_eq!(book.time(Some(latest - 300_000)), Some(latest), "back by 300000");
    assert_eq!(book.time(Some(latest - 300_001)), None, "back by 300001");
    assert_eq!(book.time(Some(latest)), Some(latest), "still the old latest after the None");
    assert_eq!(book.time(Some(latest + DAY)), Some(latest + DAY), "a day forward");
    assert_eq!(book.time(Some(latest)), None, "a day back again");
    assert_eq!(book.time(Some(latest)), None, "still None");
    book.the_owner_says_it_is(latest);
    assert_eq!(book.time(Some(latest)), Some(latest), "after the owner said it is right");

    let mut book = taken(&example_text());
    assert_eq!(book.time(Some(MAX + 1)), None, "above the roof");
    assert_eq!(book.time(Some(MAX)), Some(MAX), "at the roof");
}

#[test]
fn when_the_owner_says_it_is_right() {
    let people =
        vec![one_person("person-1", true, "null", None), one_person("person-2", false, "[\"room-1\"]", Some(1900))];
    let sessions = vec![
        one_session(MARK_A, "person-1", 1000, 1900, false, Some(1700)),
        one_session(MARK_B, "person-2", 1900, 1950, false, None),
    ];
    let mut book = taken(&book_of(2000, &people, &sessions));
    book.the_owner_says_it_is(1600);
    let text = book.write();
    assert!(!text.contains("1700"), "the yes is clamped: {text}");
    assert!(!text.contains("1900"), "the key and the uses are clamped: {text}");
    assert!(!text.contains("1950"), "the last use is clamped: {text}");
    assert!(text.contains("1600"), "the new latest is written: {text}");
    assert_eq!(text, taken(&text).write(), "write, read, write after the owner");
    assert_eq!(book.time(Some(1599)), Some(1600), "latest is the moment of the owner");
    for mark in [MARK_A, MARK_B] {
        let now = book.moment(Some(mark), true);
        let s = now.session.unwrap();
        assert!(s.closed, "every session is closed");
        assert!(s.began <= 1600 && s.last_used <= 1600, "nothing lies in the future");
        assert!(answer::may_answer(Some(Question::Home), now) == Decision::SignedOut, "the next question gets 401");
    }
    let now = book.moment(Some(MARK_A), true);
    assert!(now.last_yes == Some(1600) && now.session.unwrap().last_used == 1600, "clamped to the moment of the owner");
    let now = book.moment(Some(MARK_B), true);
    let s = now.session.unwrap();
    assert!(s.began == 1600 && s.last_used == 1600 && s.closed, "began was clamped too");

    let before = book.write();
    book.the_owner_says_it_is(MAX + 1);
    assert_eq!(before, book.write(), "a number above the roof changes nothing");
}

#[test]
fn when_the_key_was_taken_away() {
    for (word, key, want) in [
        ("one before the beginning", 999, false),
        ("at the beginning", 1000, true),
        ("one after the beginning", 1001, true),
    ] {
        let people = vec![one_person("person-1", false, "null", Some(key))];
        let sessions = vec![one_session(MARK_A, "person-1", 1000, 1000, false, None)];
        let book = taken(&book_of(2000, &people, &sessions));
        let now = book.moment(Some(MARK_A), true);
        assert!(now.key_taken_away == want, "{word}");
    }
    let people = vec![one_person("person-1", false, "null", Some(500))];
    let book = taken(&book_of(2000, &people, &[]));
    assert!(!book.moment(None, true).key_taken_away, "without a session there is no key moment");
}

#[test]
fn what_a_moment_puts_together() {
    let people = vec![one_person("person-1", true, "null", None), one_person("person-2", false, "[\"room-1\"]", None)];
    let sessions = vec![one_session(MARK_A, "person-1", 1000, 1500, false, Some(1200))];
    let book = taken(&book_of(2000, &people, &sessions));
    let now = book.moment(Some(MARK_A), true);
    assert!(now.time == 2000 && now.from_us, "the time is the one that the book believes, and from_us is handed on");
    assert!(now.session == Some(Session { began: 1000, last_used: 1500, closed: false }), "the session of the mark");
    assert!(now.is_owner, "the person of the session is the owner");
    assert!(now.last_yes == Some(1200), "last_yes comes from the session");
    assert!(!now.key_taken_away, "no key was taken away");
    assert!(!book.moment(Some(MARK_A), false).from_us, "from_us is handed on");
    let none = book.moment(None, true);
    assert!(
        none.session.is_none() && !none.is_owner && none.last_yes.is_none() && !none.key_taken_away,
        "without a mark"
    );
    let unknown = book.moment(Some(MARK_B), true);
    assert!(unknown.session.is_none() && !unknown.is_owner && unknown.last_yes.is_none(), "a mark that is not there");
    let sessions2 = vec![one_session(MARK_B, "person-2", 1000, 1000, false, None)];
    let book = taken(&book_of(2000, &people, &sessions2));
    assert!(!book.moment(Some(MARK_B), true).is_owner, "person-2 is not the owner");
}

#[test]
fn what_writes_down_takes() {
    let people = vec![one_person("person-1", true, "null", None)];
    let sessions = vec![one_session(MARK_A, "person-1", 100, 500, false, None)];
    let mut book = taken(&book_of(1000, &people, &sessions));

    assert!(!book.writes_down(MARK_A, Session { began: 100, last_used: 400, closed: false }), "nothing was closed");
    assert!(state(&book).last_used == 500, "a younger use is not taken");

    assert!(!book.writes_down(MARK_A, Session { began: 900, last_used: 600, closed: false }), "nothing was closed");
    let s = state(&book);
    assert!(s.began == 100 && s.last_used == 600, "another beginning is not taken, a later use is");

    assert!(!book.writes_down(MARK_A, Session { began: 100, last_used: 99_999, closed: false }), "nothing was closed");
    assert!(state(&book).last_used == 1000, "a use in the future is not taken past latest");

    assert_eq!(book.time(Some(5000)), Some(5000), "the clock moved on");
    assert!(!book.writes_down(MARK_A, Session { began: 100, last_used: 99_999, closed: false }), "nothing was closed");
    assert!(state(&book).last_used == 5000, "now the clock allows it");

    assert!(book.writes_down(MARK_A, Session { began: 100, last_used: 600, closed: true }), "this closed it");
    assert!(state(&book).closed, "it is closed now");
    assert!(
        !book.writes_down(MARK_A, Session { began: 100, last_used: 600, closed: true }),
        "true comes back only once"
    );
    book.writes_down(MARK_A, Session { began: 999, last_used: 400, closed: false });
    let s = state(&book);
    assert!(s.closed && s.began == 100, "it does not come back open and began stays");

    assert!(
        !book.writes_down(MARK_B, Session { began: 1, last_used: 2, closed: true }),
        "a mark that is not there changes nothing"
    );
    let s = state(&book);
    assert!(s.began == 100 && s.last_used == 5000 && s.closed, "nothing changed");
}

#[test]
fn what_each_session_may_see() {
    let people = vec![
        one_person("all", true, "null", None),
        one_person("one", false, "[\"room-1\"]", None),
        one_person("none", false, "[]", None),
    ];
    let sessions = vec![
        one_session(MARK_A, "all", 0, 0, false, None),
        one_session(MARK_B, "one", 0, 0, false, None),
        one_session(MARK_C, "none", 0, 0, false, None),
    ];
    let book = taken(&book_of(1000, &people, &sessions));
    let cases: Vec<(&str, Option<&str>, &str, bool, Right)> = vec![
        ("all rooms and the room is there", Some(MARK_A), "room-9", true, Right::MaySee),
        ("one room and his room", Some(MARK_B), "room-1", true, Right::MaySee),
        ("one room and another room", Some(MARK_B), "room-2", true, Right::MayNotSee),
        ("no rooms and the room is there", Some(MARK_C), "room-1", true, Right::MayNotSee),
        ("the room is not there", Some(MARK_A), "room-9", false, Right::NotThere),
        ("the room is not there, his own", Some(MARK_B), "room-1", false, Right::NotThere),
        ("no mark", None, "room-1", true, Right::MayNotSee),
        ("a mark that is not there", Some(MARK_D), "room-1", true, Right::MayNotSee),
    ];
    for (word, mark, room, is_there, want) in cases {
        let got = book.right(mark, room, is_there);
        assert!(got == want, "{word}");
    }
}

#[test]
fn ten_thousand_questions_by_a_fixed_chance() {
    struct Chance(u64);
    impl Chance {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(2_685_821_657_736_338_717)
        }
    }

    let latest = 1_700_000_000_000;
    let people = vec![
        one_person("person-1", true, "null", None),
        one_person("person-2", false, "[\"room-1\",\"room-2\"]", Some(latest - 1_000_000)),
        one_person("person-3", false, "[]", None),
    ];
    let sessions = vec![
        one_session(MARK_A, "person-1", latest - 10_000_000, latest - 1000, false, Some(latest - 5000)),
        one_session(MARK_B, "person-2", latest - 20_000_000, latest - 2000, false, None),
        one_session(MARK_C, "person-3", latest - 5000, latest - 500, false, Some(latest - 100)),
        one_session(MARK_D, "person-1", latest - 1000, latest - 900, true, None),
    ];
    let marks = [MARK_A, MARK_B, MARK_C, MARK_D];
    let rooms = ["room-1", "room-2", "room-3", "room-x"];
    let mut chance = Chance(0x9E37_79B9_7F4A_7C15);
    let mut answers = 0;
    let mut signed_out = 0;
    // A hundred books, because in one book sooner or later every session is closed for good.
    for round in 0..100 {
        let mut book = taken(&book_of(latest, &people, &sessions));
        let mut machine = latest;
        let mut house = latest;
        let mut dead = [false; 4];
        for (i, mk) in marks.iter().enumerate() {
            dead[i] = book.moment(Some(*mk), true).session.map(|s| s.closed).unwrap_or(false);
        }

        for step in 0..100 {
            let r = chance.next();
            match r % 1000 {
                0..=4 => machine = machine.saturating_add(DAY * (1 + (r >> 8) % 3)),
                5..=7 => machine = machine.saturating_sub((r >> 8) % 300_001),
                8 => machine = machine.saturating_add(DAY * 200),
                _ => machine = machine.saturating_add((r >> 8) % 60_000),
            }
            if let Some(t) = book.time(Some(machine)) {
                house = t;
            }
            if r % 197 == 0 {
                book.the_owner_says_it_is(house);
            }

            let which = ((r >> 20) % 5) as usize;
            let mark: Option<&str> = if which == 4 { None } else { Some(marks[which]) };
            let from_us = ((r >> 25) & 1) == 0;
            let now = book.moment(mark, from_us);
            let question = match (r >> 30) % 5 {
                0 => None,
                1 => Some(Question::Home),
                2 => Some(Question::Names),
                3 => Some(Question::Line),
                _ => {
                    let room = rooms[((r >> 35) as usize) % rooms.len()];
                    Some(Question::Room(book.right(mark, room, room != "room-x")))
                }
            };
            let decision = answer::may_answer(question, now);
            if which < 4 && dead[which] {
                assert!(
                    decision == Decision::SignedOut,
                    "book {round}, step {step}: session {which} was closed or over and got an answer"
                );
            }
            if decision == Decision::Answer {
                answers += 1;
            }
            if decision == Decision::SignedOut {
                signed_out += 1;
            }
            if which < 4
                && let Some(written) = answer::what_is_written_down(now)
            {
                let was_closed = now.session.map(|s| s.closed).unwrap_or(false);
                let said_true = book.writes_down(marks[which], written);
                let is_closed = book.moment(Some(marks[which]), from_us).session.map(|s| s.closed).unwrap_or(false);
                assert!(
                    said_true == (!was_closed && is_closed),
                    "book {round}, step {step}: session {which} says true exactly when it closes"
                );
                if is_closed || decision == Decision::SignedOut {
                    dead[which] = true;
                }
            }
        }
    }
    assert!(answers > 100, "only {answers} questions were answered");
    assert!(signed_out > 100, "only {signed_out} questions met a closed session");
}
