//! The tests of the book. Every case has a word, and the word names the case when the test fails.

use decisions::answer::{Decision, OnTheLine, Question, Right};
use house::book::{Book, Found};

const MAX: u64 = 9_007_199_254_740_991;
const DAY: u64 = 24 * 60 * 60 * 1000;
// Far enough ahead that thirty days and a hundred eighty days can have passed.
const FAR: u64 = 100_000_000_000_000;
const MARK_A: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const MARK_B: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
const MARK_C: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const MARK_D: &str = "1111111111111111111111111111111111111111111111111111111111111111";

fn or_null(moment: Option<u64>) -> String {
    moment.map_or("null".to_string(), |moment| moment.to_string())
}

fn person(id: &str, owner: bool, rooms: &str, key: Option<u64>) -> String {
    let key = or_null(key);
    format!("{{\"id\":\"{id}\",\"owner\":{owner},\"rooms\":{rooms},\"key_taken_away\":{key}}}")
}

fn session(mark: &str, who: &str, began: u64, last_used: u64, closed: bool, last_yes: Option<u64>) -> String {
    let yes = or_null(last_yes);
    format!(
        "{{\"mark\":\"{mark}\",\"person\":\"{who}\",\"began\":{began},\"last_used\":{last_used},\"closed\":{closed},\"last_yes\":{yes}}}"
    )
}

fn book_of(latest: u64, people: &[String], sessions: &[String]) -> String {
    let (people, sessions) = (people.join(","), sessions.join(","));
    format!("{{\"form\":\"house-book-1\",\"latest\":{latest},\"people\":[{people}],\"sessions\":[{sessions}]}}")
}

/// A right book with one person and one session. Every field stands in it once.
fn small_book() -> String {
    let people = [person("person-1", true, "null", None)];
    book_of(1000, &people, &[session(MARK_A, "person-1", 1000, 1000, false, None)])
}

fn rooms_list(n: usize) -> String {
    let rooms: Vec<String> = (0..n).map(|i| format!("\"r{i}\"")).collect();
    format!("[{}]", rooms.join(","))
}

fn example_text() -> String {
    book_of(
        1_798_550_000_000,
        &[person("person-1", true, "null", None), person("person-2", false, "[\"room-1\"]", Some(1_798_540_000_000))],
        &[session(MARK_A, "person-1", 1_798_540_000_000, 1_798_549_000_000, false, None)],
    )
}

/// A book that is right, and whose house has looked at the clock once, as it does before every question.
fn taken(text: &str) -> Book {
    let mut book = Book::read(text).unwrap_or_else(|sentence| panic!("should be taken: {sentence}"));
    let latest: String = text.split("\"latest\":").nth(1).unwrap().chars().take_while(char::is_ascii_digit).collect();
    assert_eq!(book.time(latest.parse().ok()), latest.parse().ok(), "the clock shows the latest moment");
    book
}

/// The sentence of a refusal. It has to name this place, if there is one.
fn refused(word: &str, text: &str, place: &str) -> String {
    let Err(sentence) = Book::read(text) else { panic!("{word}: was taken") };
    assert!(sentence.contains(place), "{word}: the sentence names {place}: {sentence}");
    sentence
}

/// What the text of the book says about the session with this mark.
fn stored(book: &Book, mark: &str) -> serde_json::Value {
    let text: serde_json::Value = serde_json::from_str(&book.write()).unwrap();
    let sessions = text["sessions"].as_array().unwrap();
    sessions.iter().find(|session| session["mark"] == mark).expect("the session is there").clone()
}

/// What a question about the whole home gets now with this mark.
fn about_home(book: &Book, mark: &str) -> Decision {
    book.may_answer(&book.finds(Some(mark), true), Some(Question::Home))
}

/// What an old Found, or one without a session, gets: a no to everything, also with a right from before, no write-down,
/// no change in the text.
fn gets_nothing(book: &mut Book, found: &Found, word: &str) {
    for right in [Right::MaySee, Right::OnlyForTheOwner, Right::MayNotSee, Right::NotThere] {
        assert!(book.may_say(found, right) == OnTheLine::EndTheLine, "{word}: the line ends");
        assert!(book.may_answer(found, Some(Question::Room(right))) == Decision::SignedOut, "{word}: 401 for a room");
    }
    for question in [None, Some(Question::Home), Some(Question::Names), Some(Question::Line)] {
        assert!(book.may_answer(found, question) == Decision::SignedOut, "{word}: 401");
    }
    assert!(!book.sees(found, "room-1", true), "{word}: no room is in an answer");
    assert!(book.right(found, "room-1", true) == Right::MayNotSee, "{word}: no right for a room that is there");
    let before = book.write();
    assert!(!book.writes_down(found), "{word}: writes_down says false");
    assert_eq!(before, book.write(), "{word}: the text stands still");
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
    let owner = || person("p0", true, "null", None);
    let people: Vec<String> = (0..16).map(|i| person(&format!("p{i}"), false, "[]", None)).collect();
    let sessions: Vec<String> = (0..256).map(|i| session(&format!("{i:064x}"), "p0", 0, 0, false, None)).collect();
    let zero = [session(MARK_A, "a", 0, 0, false, Some(0))];
    for (word, text) in [
        ("the example of the card", example_text()),
        ("the small one", small_book()),
        ("no people and no sessions", book_of(0, &[], &[])),
        ("zero everywhere", book_of(0, &[person("a", true, "null", Some(0))], &zero)),
        ("sixteen people", book_of(1000, &people, &[])),
        ("two hundred fifty six sessions", book_of(1000, &[owner()], &sessions)),
        ("sixty four rooms", book_of(1000, &[person("a", false, &rooms_list(64), None)], &[])),
        ("rooms may be empty", book_of(1000, &[person("a", false, "[]", None)], &[])),
        ("a yes at the beginning", small_book().replace("\"last_yes\":null", "\"last_yes\":1000")),
    ] {
        let book = Book::read(&text).unwrap_or_else(|sentence| panic!("{word}: {sentence}"));
        let written = book.write();
        assert_eq!(written, taken(&written).write(), "{word}: write, read, write");
    }
}

#[test]
fn fields_missing_extra_wrong_null_or_twice() {
    let book = small_book();
    let (people, sessions) = book.split_once("\"people\":").unwrap().1.split_once(",\"sessions\":").unwrap();
    let mark = format!("\"{MARK_A}\"");
    // Each field, what stands there in the small book, the place that the sentence names, and what is wrong there.
    let fields: [(&str, &str, &str, &[&str]); 14] = [
        ("form", "\"house-book-1\"", "", &["1", "null", "\"house-book-2\""]),
        ("latest", "1000", "", &["\"1000\"", "null", "true"]),
        ("people", people, "", &["1", "null", "[1]"]),
        ("sessions", sessions.strip_suffix('}').unwrap(), "", &["{}", "null", "[null]"]),
        ("id", "\"person-1\"", "people[0]", &["1", "null"]),
        ("owner", "true", "people[0]", &["\"true\"", "null"]),
        ("rooms", "null", "people[0]", &["1", "\"all\"", "[1]"]),
        ("key_taken_away", "null", "people[0]", &["\"1000\"", "true"]),
        ("mark", &mark, "sessions[0]", &["1", "null"]),
        ("person", "\"person-1\"", "sessions[0]", &["1", "null"]),
        ("began", "1000", "sessions[0]", &["\"1000\"", "null"]),
        ("last_used", "1000", "sessions[0]", &["\"1000\"", "null"]),
        ("closed", "false", "sessions[0]", &["1", "null"]),
        ("last_yes", "null", "sessions[0]", &["true", "\"1000\""]),
    ];
    for (name, value, place, wrong) in fields {
        let field = format!("\"{name}\":{value}");
        assert_eq!(book.matches(&field).count(), 1, "{name} stands in the small book once");
        let (before, behind) = (format!("{field},"), format!(",{field}"));
        let missing = if book.contains(&before) { book.replace(&before, "") } else { book.replace(&behind, "") };
        refused(&format!("{name} is missing"), &missing, place);
        refused(&format!("{name} stands twice"), &book.replace(&field, &format!("{field},{field}")), "");
        for other in wrong {
            refused(&format!("{name} is {other}"), &book.replace(&field, &format!("\"{name}\":{other}")), place);
        }
    }
    for (first, place) in [("\"form\"", ""), ("\"id\"", "people[0]"), ("\"mark\"", "sessions[0]")] {
        refused(&format!("one more beside {first}"), &book.replace(first, &format!("\"extra\":1,{first}")), place);
    }
}

#[test]
fn moments_that_are_not_plain_whole_numbers() {
    for bad in ["-1", "-0", "1.5", "1e3", "01", "00", "9007199254740992"] {
        for (name, good, place) in [
            ("latest", "1000", ""),
            ("key_taken_away", "null", "people[0]"),
            ("began", "1000", "sessions[0]"),
            ("last_used", "1000", "sessions[0]"),
            ("last_yes", "null", "sessions[0]"),
        ] {
            // A 0 in front is no number of JSON at all, so the reader refuses the whole text, and there is no place.
            let place = if bad == "01" || bad == "00" { "" } else { place };
            let text = small_book().replace(&format!("\"{name}\":{good}"), &format!("\"{name}\":{bad}"));
            refused(&format!("{name} is {bad}"), &text, place);
        }
    }
}

#[test]
fn what_stands_twice_or_has_the_wrong_shape() {
    let who = |id: &str| person(id, true, "null", None);
    let of = |mark: &str, who: &str| session(mark, who, 0, 0, false, None);
    let one = |people: &[String], sessions: &[String]| book_of(1000, people, sessions);
    let rooms = |rooms: &str| one(&[person("person-1", false, rooms, None)], &[]);
    // A word, the book, the place that the sentence names, and what may stand in no sentence.
    let mut cases = vec![
        ("a person twice".to_string(), one(&[who("zqx"), who("person-2"), who("zqx")], &[]), "people[2]", "zqx".into()),
        (
            "a mark twice".to_string(),
            one(&[who("person-1")], &[of(MARK_A, "person-1"), of(MARK_A, "person-1")]),
            "sessions[1]",
            MARK_A.to_string(),
        ),
        ("a room twice".to_string(), rooms("[\"zq-room\",\"zq-room\"]"), "people[0]", "zq-room".to_string()),
        ("a room with a space".to_string(), rooms("[\"zq room\"]"), "people[0]", "zq room".to_string()),
        ("nobody".to_string(), one(&[who("person-1")], &[of(MARK_A, "zq9")]), "sessions[0]", "zq9".to_string()),
    ];
    for mark in [&MARK_A[..63], &format!("{MARK_A}a"), &"0123456789ABCDEF".repeat(4), &format!("g{}", &MARK_A[..63])] {
        cases.push((format!("the mark {mark}"), one(&[who("p")], &[of(mark, "p")]), "sessions[0]", mark.to_string()));
    }
    for id in ["", &"z".repeat(65), ".zq", "-zq", "Zq", "z q"] {
        cases.push((format!("the id {id:?}"), one(&[who(id)], &[]), "people[0]", id.to_string()));
    }
    for (word, text, place, secret) in cases {
        let sentence = refused(&word, &text, place);
        assert!(secret.is_empty() || !sentence.contains(&secret), "{word}: it stands in the sentence: {sentence}");
    }
}

#[test]
fn last_used_before_began_and_moments_after_latest() {
    for (word, began, last_used, last_yes, key, place) in [
        ("last_used before began", 500, 499, None, None, "sessions[0]"),
        ("last_yes before began", 500, 600, Some(499), None, "sessions[0]"),
        ("began after latest", 1001, 1001, None, None, "sessions[0]"),
        ("last_used after latest", 1000, 1001, None, None, "sessions[0]"),
        ("last_yes after latest", 1000, 1000, Some(1001), None, "sessions[0]"),
        ("key after latest", 1000, 1000, None, Some(1001), "people[0]"),
    ] {
        let people = [person("person-1", true, "null", key)];
        let sessions = [session(MARK_A, "person-1", began, last_used, false, last_yes)];
        refused(word, &book_of(1000, &people, &sessions), place);
    }
}

#[test]
fn the_limits_of_the_book_and_of_the_reader() {
    let owner = || [person("p0", true, "null", None)];
    let people: Vec<String> = (0..17).map(|i| person(&format!("p{i}"), false, "null", None)).collect();
    let sessions: Vec<String> = (0..257).map(|i| session(&format!("{i:064x}"), "p0", 0, 0, false, None)).collect();
    let with_rooms = |n: usize| book_of(1000, &[person("a", false, &rooms_list(n), None)], &[]);
    refused("17 people", &book_of(1000, &people, &[]), "people");
    refused("257 sessions", &book_of(1000, &owner(), &sessions), "sessions");
    refused("65 rooms", &with_rooms(65), "people[0]");
    let _ = (taken(&book_of(1000, &people[..16], &[])), taken(&book_of(1000, &owner(), &sessions[..256])));
    let _ = taken(&with_rooms(64));
}

#[test]
fn what_the_reader_itself_refuses() {
    let good = example_text();
    let sentences = [
        ("cut off", good[..good.len() - 5].to_string()),
        ("300 KB", format!("{good}{}", " ".repeat(300 * 1024))),
        ("a key twice", good.replace("\"form\":", "\"form\":\"house-book-1\",\"form\":")),
        ("too deep", good.replace("[\"room-1\"]", "[[[]]]")),
    ]
    .map(|(word, text)| refused(word, &text, ""));
    for sentence in &sentences {
        assert!(!sentence.contains("people[") && !sentence.contains("sessions["), "a place: {sentence}");
    }
    let [no_json, too_much, twice, _] = &sentences;
    assert!(no_json != too_much && too_much != twice && no_json != twice, "each of the three has its own sentence");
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
    let (found, before) = (book.finds(Some(MARK_A), true), book.write());
    book.writes_down(&found);
    assert!(before != book.write(), "an open session has something to write down");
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
fn no_session_while_the_book_believes_no_clock() {
    let mut book = Book::read(&small_book()).unwrap();
    let is_there = |book: &Book| about_home(book, MARK_A) == Decision::Answer;
    assert!(!is_there(&book), "nobody has looked at the clock yet");
    for (word, machine, there) in [
        ("a right clock", Some(1000), true),
        ("no clock", None, false),
        ("right again", Some(400_000), true),
        ("a clock that is too far back", Some(99_999), false),
        ("and right again", Some(400_000), true),
    ] {
        book.time(machine);
        assert_eq!(is_there(&book), there, "{word}");
    }
    book.the_owner_says_it_is(400_000);
    let found = book.finds(Some(MARK_A), true);
    gets_nothing(&mut book, &found, "the owner has spoken, and nobody has looked at the clock since");
}

#[test]
fn when_the_owner_says_it_is_right() {
    let people = vec![person("person-1", true, "null", None), person("person-2", false, "[\"room-1\"]", Some(1900))];
    let sessions = vec![
        session(MARK_A, "person-1", 1000, 1900, false, Some(1700)),
        session(MARK_B, "person-2", 1900, 1950, false, None),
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
    for (mark, began, last_yes) in [(MARK_A, 1000, Some(1600)), (MARK_B, 1600, None)] {
        let session = stored(&book, mark);
        assert_eq!(session["closed"], true, "every session is closed");
        assert_eq!((&session["began"], &session["last_used"]), (&began.into(), &1600.into()), "nothing in the future");
        assert_eq!(session["last_yes"], serde_json::json!(last_yes), "the yes is clamped to the moment of the owner");
        assert!(about_home(&book, mark) == Decision::SignedOut, "the next question gets 401");
    }

    let before = book.write();
    book.the_owner_says_it_is(MAX + 1);
    assert_eq!(before, book.write(), "a number above the roof changes nothing");
}

#[test]
fn when_the_key_was_taken_away() {
    for (word, key, want) in [
        ("one before the beginning", 999, Decision::Answer),
        ("at the beginning", 1000, Decision::SignedOut),
        ("one after the beginning", 1001, Decision::SignedOut),
    ] {
        let people = vec![person("person-1", false, "null", Some(key))];
        let sessions = vec![session(MARK_A, "person-1", 1000, 1000, false, None)];
        let book = taken(&book_of(2000, &people, &sessions));
        assert!(about_home(&book, MARK_A) == want, "{word}");
    }
}

#[test]
fn what_a_decision_puts_together() {
    let minutes = |count: u64| count * 60_000;
    let people = [person("person-1", true, "null", None), person("person-2", false, "[\"room-1\"]", None)];
    let sessions = [
        session(MARK_A, "person-1", 1000, 1500, false, Some(1200)),
        session(MARK_B, "person-2", 1000, 1000, false, Some(1200)),
        session(MARK_C, "person-1", 1000, 1500, false, None),
    ];
    let mut book = taken(&book_of(2000, &people, &sessions));
    // Something that is only for the owner needs a yes of the last five minutes, so the time and the yes count in it.
    for (word, time, mark, from_us, home, room, owner) in [
        ("the owner", 2000, Some(MARK_A), true, Decision::Answer, Decision::Answer, Decision::Answer),
        ("not from us", 2000, Some(MARK_A), false, Decision::NotAllowed, Decision::NotAllowed, Decision::NotAllowed),
        ("somebody else", 2000, Some(MARK_B), true, Decision::Answer, Decision::Answer, Decision::NotAllowed),
        ("the owner without a yes", 2000, Some(MARK_C), true, Decision::Answer, Decision::Answer, Decision::NotAllowed),
        ("no mark", 2000, None, true, Decision::SignedOut, Decision::SignedOut, Decision::SignedOut),
        (
            "a mark that is not there",
            2000,
            Some(MARK_D),
            true,
            Decision::SignedOut,
            Decision::SignedOut,
            Decision::SignedOut,
        ),
        (
            "a yes of five minutes",
            1200 + minutes(5),
            Some(MARK_A),
            true,
            Decision::Answer,
            Decision::Answer,
            Decision::Answer,
        ),
        (
            "an older yes",
            1201 + minutes(5),
            Some(MARK_A),
            true,
            Decision::Answer,
            Decision::Answer,
            Decision::NotAllowed,
        ),
    ] {
        assert_eq!(book.time(Some(time)), Some(time), "{word}");
        let found = book.finds(mark, from_us);
        assert!(book.may_answer(&found, Some(Question::Home)) == home, "{word}: the whole home");
        let right = book.right(&found, "room-1", true);
        assert!(book.may_answer(&found, Some(Question::Room(right))) == room, "{word}: his room");
        assert_eq!(book.sees(&found, "room-1", true), room == Decision::Answer, "{word}: his room among all rooms");
        assert!(!book.sees(&found, "room-1", false), "{word}: a room that is not there");
        assert!(book.may_answer(&found, Some(Question::Room(Right::OnlyForTheOwner))) == owner, "{word}: the owner's");
        let on_the_line = match room {
            Decision::Answer => OnTheLine::Say,
            Decision::SignedOut => OnTheLine::EndTheLine,
            _ => OnTheLine::LeaveOut,
        };
        assert!(book.may_say(&found, right) == on_the_line, "{word}: a word on the line");
        if home == Decision::Answer {
            assert!(book.may_answer(&found, None) == Decision::WrongForm, "{word}: a wrong form");
        }
    }
}

#[test]
fn what_writes_down_takes() {
    let people = vec![person("person-1", true, "null", None)];
    let sessions = vec![session(MARK_A, "person-1", 100, 500, false, None)];
    let mut book = taken(&book_of(1000, &people, &sessions));

    // A use from our own page: the moment of the look is written down, nothing is closed.
    let found = book.finds(Some(MARK_A), true);
    assert!(!book.writes_down(&found), "an open session is not closed by a use");
    assert_eq!(stored(&book, MARK_A)["last_used"], 1000, "the use is the moment of the look");

    // A question that is not from us writes nothing down.
    let found = book.finds(Some(MARK_A), false);
    assert!(!book.writes_down(&found), "a question that is not from us");
    assert_eq!(stored(&book, MARK_A)["last_used"], 1000, "the use stands");

    // The clock moves on, and the next use is the new moment. The same Found twice changes nothing.
    assert_eq!(book.time(Some(5000)), Some(5000), "the clock moved on");
    let found = book.finds(Some(MARK_A), true);
    assert!(!book.writes_down(&found), "an open session is not closed by a use");
    assert_eq!(stored(&book, MARK_A)["last_used"], 5000, "the use is the new moment");
    let text = book.write();
    assert!(!book.writes_down(&found), "the same Found again says false");
    assert_eq!(text, book.write(), "the same Found again changes nothing");

    // A session that is over after thirty days without a use is closed by its Found.
    let sessions = vec![session(MARK_A, "person-1", FAR - 30 * DAY - 2, FAR - 30 * DAY - 1, false, None)];
    let mut book = taken(&book_of(FAR, &people, &sessions));
    let found = book.finds(Some(MARK_A), true);
    assert!(book.writes_down(&found), "this closed it");
    assert_eq!(stored(&book, MARK_A)["closed"], true, "the text says it is closed");
    assert!(!book.writes_down(&found), "true comes back only once");

    // Without a session there is nothing to write down.
    for (word, mark) in [("no mark", None), ("a mark that is not there", Some(MARK_D))] {
        let before = book.write();
        let found = book.finds(mark, true);
        assert!(!book.writes_down(&found), "{word}: false comes back");
        assert_eq!(before, book.write(), "{word}: nothing changes");
    }
}

#[test]
fn what_each_session_may_see() {
    let people = vec![
        person("all", true, "null", None),
        person("one", false, "[\"room-1\"]", None),
        person("none", false, "[]", None),
    ];
    let sessions = vec![
        session(MARK_A, "all", 0, 0, false, None),
        session(MARK_B, "one", 0, 0, false, None),
        session(MARK_C, "none", 0, 0, false, None),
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
        let got = book.right(&book.finds(mark, true), room, is_there);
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
        person("person-1", true, "null", None),
        person("person-2", false, "[\"room-1\",\"room-2\"]", Some(latest - 1_000_000)),
        person("person-3", false, "[]", None),
    ];
    let sessions = vec![
        session(MARK_A, "person-1", latest - 10_000_000, latest - 1000, false, Some(latest - 5000)),
        session(MARK_B, "person-2", latest - 20_000_000, latest - 2000, false, None),
        session(MARK_C, "person-3", latest - 5000, latest - 500, false, Some(latest - 100)),
        session(MARK_D, "person-1", latest - 1000, latest - 900, true, None),
    ];
    let marks = [MARK_A, MARK_B, MARK_C, MARK_D];
    let rooms = ["room-1", "room-2", "room-3", "room-x"];
    let mut chance = Chance(0x9E37_79B9_7F4A_7C15);
    let (mut answers, mut signed_out) = (0, 0);
    // Now and then a Found is kept and used later, after the clock has been looked at again.
    let mut kept: Option<Found> = None;
    // A hundred books, because in one book sooner or later every session is closed for good.
    for round in 0..100 {
        let mut book = taken(&book_of(latest, &people, &sessions));
        let (mut machine, mut house_time) = (latest, latest);
        let mut dead = [false; 4];
        for (i, mark) in marks.iter().enumerate() {
            dead[i] = stored(&book, mark)["closed"] == true;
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
                house_time = t;
            }
            if r % 197 == 0 {
                book.the_owner_says_it_is(house_time);
            }

            let which = ((r >> 20) % 5) as usize;
            let mark: Option<&str> = if which == 4 { None } else { Some(marks[which]) };
            let from_us = ((r >> 25) & 1) == 0;
            let found = book.finds(mark, from_us);
            let question = match (r >> 30) % 5 {
                0 => None,
                1 => Some(Question::Home),
                2 => Some(Question::Names),
                3 => Some(Question::Line),
                _ => {
                    let room = rooms[((r >> 35) as usize) % rooms.len()];
                    Some(Question::Room(book.right(&found, room, room != "room-x")))
                }
            };
            let decision = book.may_answer(&found, question);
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
            if which < 4 {
                let was_closed = stored(&book, marks[which])["closed"] == true;
                let said_true = book.writes_down(&found);
                let is_closed = stored(&book, marks[which])["closed"] == true;
                assert!(
                    said_true == (!was_closed && is_closed),
                    "book {round}, step {step}: session {which} says true exactly when it closes"
                );
                if is_closed || decision == Decision::SignedOut {
                    dead[which] = true;
                }
            }
            if r % 53 == 0 {
                kept = Some(found);
            } else if let Some(old) = &kept {
                let room = rooms[((r >> 40) as usize) % rooms.len()];
                assert!(!book.sees(old, room, true), "book {round}, step {step}: an old Found sees no room");
                gets_nothing(&mut book, old, &format!("book {round}, step {step}: an old Found"));
            }
        }
    }
    assert!(answers > 100, "only {answers} questions were answered");
    assert!(signed_out > 100, "only {signed_out} questions met a closed session");
}

#[test]
fn a_found_from_before_the_last_look_gets_nothing() {
    let text = book_of(1_000_000, &[person("p", true, "null", None)], &[session(MARK_A, "p", 100, 500, false, None)]);
    type Look = fn(&mut Book) -> Option<u64>;
    let looks: [(&str, Look); 3] = [
        ("a time that gives a moment", |book| book.time(Some(2_000_000))),
        ("a time that gives none", |book| book.time(Some(699_999))),
        ("the owner says it is", |book| {
            book.the_owner_says_it_is(2_000_000);
            None
        }),
    ];
    for (word, look) in looks {
        let mut book = taken(&text);
        let found = book.finds(Some(MARK_A), true);
        look(&mut book);
        gets_nothing(&mut book, &found, word);
    }
}

#[test]
fn a_found_of_another_book_gets_nothing() {
    let text = book_of(1_000_000, &[person("p", true, "null", None)], &[session(MARK_A, "p", 100, 500, false, None)]);
    let one = taken(&text);
    let mut two = taken(&text);
    let found = one.finds(Some(MARK_A), true);
    gets_nothing(&mut two, &found, "another book, read from the same text and looked at the same clock");
}

#[test]
fn a_found_made_after_a_look_that_gave_none_gets_nothing() {
    let text = book_of(1_000_000, &[person("p", true, "null", None)], &[session(MARK_A, "p", 100, 500, false, None)]);
    let mut book = taken(&text);
    book.time(Some(699_999));
    let found = book.finds(Some(MARK_A), true);
    gets_nothing(&mut book, &found, "made after a look that gave none");
    book.time(Some(1_000_000));
    gets_nothing(&mut book, &found, "older still after the next look");
}

#[test]
fn a_room_the_home_does_not_have_is_not_there() {
    let people = vec![person("person-1", true, "null", None)];
    let sessions = vec![session(MARK_A, "person-1", 100, 500, false, None)];
    let mut book = taken(&book_of(1000, &people, &sessions));
    let found = book.finds(Some(MARK_A), true);
    assert!(book.right(&found, "room-x", false) == Right::NotThere, "a fresh Found");
    book.time(Some(2000));
    assert!(book.right(&found, "room-x", false) == Right::NotThere, "an old Found");
    let without = book.finds(None, true);
    assert!(book.right(&without, "room-x", false) == Right::NotThere, "a Found without a session");
}

#[test]
fn right_only_for_an_open_session_from_us() {
    let one = |began, last_used, closed| session(MARK_A, "person-1", began, last_used, closed, None);
    let open = one(FAR - 1000, FAR - 1000, false);
    let cases = [
        ("the same person with an open session", None, open.clone(), true, true),
        ("a closed session", None, one(FAR - 1000, FAR - 1000, true), true, false),
        ("over after 30 days without a use", None, one(FAR - 31 * DAY, FAR - 30 * DAY - 1, false), true, false),
        ("over after 180 days", None, one(FAR - 180 * DAY - 1, FAR - 1000, false), true, false),
        ("the key was taken away", Some(FAR - 500), open.clone(), true, false),
        ("a question that is not from us", None, open, false, false),
    ];
    for (word, key, session, from_us, may_see) in cases {
        let book = taken(&book_of(FAR, &[person("person-1", true, "null", key)], &[session]));
        let want = if may_see { Right::MaySee } else { Right::MayNotSee };
        assert!(book.right(&book.finds(Some(MARK_A), from_us), "room-1", true) == want, "{word}");
    }
}

#[test]
fn a_found_without_a_session_gets_nothing() {
    let people = vec![person("person-1", true, "null", None)];
    let sessions = vec![session(MARK_A, "person-1", 100, 500, false, None)];
    let mut book = taken(&book_of(1000, &people, &sessions));
    for (word, mark) in [("no mark", None), ("a mark that is not there", Some(MARK_D))] {
        let found = book.finds(mark, true);
        assert_eq!(format!("{found:?}"), "Found { .. }", "{word}: the Debug says only this");
        gets_nothing(&mut book, &found, word);
    }
}
