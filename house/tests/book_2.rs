//! Tests for `house::book_2`, the book of a home while the house runs, written from its description alone. Every case has a
//! word, and the word is in the message when the case fails.

mod books;

use books::{T0, a_bad, a_key, a_person, a_session, a_written, base_written, key_id, mark};
use decisions::answer::{Decision, Question, Right};
use house::book_2::{Book, New, Signed, Took};
use house::home::{is_id, is_name};
use house::written::{Key, Person, Session};

const MINUTE: u64 = 60_000;
const DAY: u64 = 86_400_000;
fn new<'a>(person: &'a str, name: Option<&'a str>, handle: u8, key: &'a str, passkey: &'a str) -> New<'a> {
    New { person, name, handle: [handle; 16], key, passkey }
}

fn signed<'a>(mark: &'a str, person: &'a str, key: &'a str, passkey: &'a str) -> Signed<'a> {
    Signed { mark, person, key, passkey }
}

// A right book with a sure look at the clock.
fn base() -> Book {
    let mut book = Book::new(base_written());
    assert!(book.time(Some(T0)) == Some(T0));
    book
}

// One case that must be refused: false, the whole book the same as before, and the found still good.
fn refused<F: FnOnce(&mut Book) -> bool>(name: &str, change: F) {
    let mut book = base();
    let found = book.finds(Some(&mark(1)), true);
    let before = book.written().clone();
    assert!(!change(&mut book), "case {name}: the step was not refused");
    assert!(book.written() == &before, "case {name}: the book changed anyway");
    assert!(
        book.may_answer(&found, Some(Question::Home)) == Decision::Answer,
        "case {name}: the found is not good any more"
    );
}

// One case that changes the book: every found from before is worth nothing.
fn changed<F: FnOnce(&mut Book)>(change: F) {
    let mut book = base();
    let found = book.finds(Some(&mark(1)), true);
    assert!(book.may_answer(&found, Some(Question::Home)) == Decision::Answer);
    change(&mut book);
    assert!(
        book.may_answer(&found, Some(Question::Home)) == Decision::SignedOut,
        "the found from before answers no more"
    );
    assert!(book.person_of(&found).is_none(), "person_of gives none");
    assert!(book.session_of(&found).is_none(), "session_of gives none");
    assert!(!book.writes_down(&found), "writes_down writes nothing for it");
}

#[test]
fn debug_says_only_the_name() {
    let book = base();
    assert_eq!(format!("{book:?}"), "Book { .. }");
    let found = book.finds(Some(&mark(1)), true);
    let printed = format!("{found:?}");
    assert_eq!(printed, "Found { .. }");
    assert!(!printed.contains(&mark(1)));
}

#[test]
fn begins_writes_the_new_session_and_takes_out_before() {
    let mut book = base();
    assert!(book.begins(signed(&mark(2), "bert", &key_id(2), "bert-2"), None));
    assert!(book.begins(signed(&mark(3), "ada", &key_id(1), "ada-3"), Some(&mark(1))));
    assert!(book.begins(signed(&mark(4), "ada", &key_id(1), "ada-4"), Some(&mark(2))));
    let w = book.written();
    let marks: Vec<&str> = w.sessions.iter().map(|s| s.mark.as_str()).collect();
    assert!(marks == [&mark(3), &mark(4)], "before went out, the others stay: {marks:?}");
    let last = &w.sessions[1];
    assert!(
        last.person == "ada"
            && last.key == key_id(1)
            && last.began == T0
            && last.last_used == T0
            && last.last_yes == T0,
        "all fields of the new session are now"
    );
    assert!(w.people[0].keys[0].passkey == "ada-4", "the text of the key was replaced");
    assert!(w.people[1].keys[0].passkey == "bert-2");
}

#[test]
fn begins_drops_the_oldest_of_17_sessions() {
    let ada = a_person("ada", "ada", 1, true, vec![a_key(&key_id(1), 0, "a")]);
    let bert = a_person("bert", "bert", 2, false, vec![a_key(&key_id(2), 0, "b")]);
    let sessions: Vec<Session> = (0..16u8)
        .map(|i| {
            // The one that began first is the one that was used last.
            let began = T0 - 100 + u64::from(i);
            a_session(&mark(i), "ada", &key_id(1), began, T0 - u64::from(i), began)
        })
        .chain(std::iter::once(a_session(&mark(90), "bert", &key_id(2), T0 - 10_000, T0 - 10_000, T0 - 10_000)))
        .collect();
    let mut book = Book::new(a_written(T0, vec![ada, bert], sessions));
    assert!(book.time(Some(T0)) == Some(T0));
    assert!(book.begins(signed(&mark(20), "ada", &key_id(1), "p"), None));
    let w = book.written();
    let ada_marks: Vec<&str> = w.sessions.iter().filter(|s| s.person == "ada").map(|s| s.mark.as_str()).collect();
    assert!(
        ada_marks.len() == 16 && !ada_marks.contains(&mark(0).as_str()) && ada_marks.last() == Some(&mark(20).as_str()),
        "the oldest went, the new one is last: {ada_marks:?}"
    );
    assert!(w.sessions.iter().any(|s| s.mark == mark(90)), "the session of another person stays");
    let ada = a_person("ada", "ada", 1, true, vec![a_key(&key_id(1), 0, "a")]);
    let sessions: Vec<Session> =
        (0..16u8).map(|i| a_session(&mark(i), "ada", &key_id(1), T0 - 10, T0 - 10, T0 - 10)).collect();
    let mut book = Book::new(a_written(T0, vec![ada], sessions));
    assert!(book.time(Some(T0)) == Some(T0));
    assert!(book.begins(signed(&mark(20), "ada", &key_id(1), "p"), None));
    let marks: Vec<&str> = book.written().sessions.iter().map(|s| s.mark.as_str()).collect();
    assert!(
        marks.len() == 16 && marks[0] == mark(1) && !marks.contains(&mark(0).as_str()) && marks[15] == mark(20),
        "the first of the same moment went: {marks:?}"
    );
}

#[test]
fn every_reason_for_a_false_begins() {
    refused("no such person", |b| b.begins(signed(&mark(9), "ghost", &key_id(1), "ok"), None));
    refused("key of another person", |b| b.begins(signed(&mark(9), "ada", &key_id(2), "ok"), None));
    refused("unknown key", |b| b.begins(signed(&mark(9), "ada", &key_id(77), "ok"), None));
    refused("short mark", |b| b.begins(signed("abc", "ada", &key_id(1), "ok"), None));
    refused("mark with a g", |b| b.begins(signed(&"g".repeat(64), "ada", &key_id(1), "ok"), None));
    refused("63 signs", |b| b.begins(signed(&"a".repeat(63), "ada", &key_id(1), "ok"), None));
    refused("mark already there", |b| b.begins(signed(&mark(1), "ada", &key_id(1), "ok"), None));
    refused("before is the same mark", |b| b.begins(signed(&mark(1), "ada", &key_id(1), "ok"), Some(&mark(1))));
    refused("empty passkey", |b| b.begins(signed(&mark(9), "ada", &key_id(1), ""), None));
    refused("passkey too long", |b| b.begins(signed(&mark(9), "ada", &key_id(1), &"x".repeat(2049)), None));
    refused("passkey outside ascii", |b| b.begins(signed(&mark(9), "ada", &key_id(1), "p\u{7f}"), None));
}

#[test]
fn every_reason_for_a_false_said_yes() {
    refused("not from us", |b| b.said_yes(&b.finds(Some(&mark(1)), false), &key_id(1), "ok"));
    refused("unknown key", |b| b.said_yes(&b.finds(Some(&mark(1)), true), &key_id(77), "ok"));
    refused("key of another person", |b| b.said_yes(&b.finds(Some(&mark(1)), true), &key_id(2), "ok"));
    refused("empty passkey", |b| b.said_yes(&b.finds(Some(&mark(1)), true), &key_id(1), ""));
    refused("passkey too long", |b| b.said_yes(&b.finds(Some(&mark(1)), true), &key_id(1), &"x".repeat(2049)));
}

#[test]
fn said_yes_with_another_key_changes_only_this_session() {
    let mut book = Book::new(a_written(
        T0,
        vec![
            a_person("ada", "ada", 1, true, vec![a_key(&key_id(1), T0 - 10, "a1"), a_key(&key_id(2), T0 - 10, "a2")]),
            a_person("bert", "bert", 2, false, vec![a_key(&key_id(3), T0 - 10, "b1")]),
        ],
        vec![
            a_session(&mark(1), "ada", &key_id(1), T0 - 8, T0 - 7, T0 - 8),
            a_session(&mark(2), "bert", &key_id(3), T0 - 6, T0 - 5, T0 - 6),
        ],
    ));
    assert!(book.time(Some(T0)) == Some(T0));
    assert!(book.said_yes(&book.finds(Some(&mark(1)), true), &key_id(2), "new-a2"));
    let w = book.written();
    assert!(w.sessions[0].last_yes == T0 && w.sessions[0].last_used == T0, "both are now, because a yes is a use too");
    assert!(w.sessions[1].last_yes == T0 - 6, "the other session stays");
    assert!(
        w.people[0].keys[1].passkey == "new-a2" && w.people[0].keys[0].passkey == "a1",
        "the other key got the new text"
    );
}

#[test]
fn adds_makes_the_first_person_the_owner_and_the_next_not() {
    let mut book = Book::new(a_written(T0, vec![], vec![]));
    assert!(book.time(Some(T0)) == Some(T0));
    assert!(book.adds(new("ada", Some("ada"), 1, &key_id(1), "p1")));
    assert!(book.adds(new("bert", Some("bert"), 2, &key_id(2), "p2")));
    let w = book.written();
    assert!(w.people[0].owner && !w.people[1].owner, "the first is the owner, the second is not");
    assert!(w.people[0].rooms.is_none() && w.people[1].keys[0].made == T0, "all rooms, made is now");
    assert!(book.adds(new("ada", Some("adanew"), 1, "AA", "p3")), "one more key with a new name");
    assert!(book.adds(new("ada", None, 1, &key_id(4), "p4")), "one more key without a name");
    let ada = &book.written().people[0];
    assert!(
        ada.name == "adanew"
            && ada.keys.len() == 3
            && ada.keys[1].id == "AA"
            && ada.keys[2].id == key_id(4)
            && ada.keys[2].made == T0,
        "the name came and the keys stand behind the others"
    );
}

#[test]
fn the_16th_person_and_the_8th_key_are_the_last() {
    let people: Vec<Person> = (0..15u8)
        .map(|i| a_person(&format!("p{i}"), "someone", i + 1, i == 0, vec![a_key(&key_id(u64::from(i) + 1), T0, "p")]))
        .collect();
    let mut book = Book::new(a_written(T0, people, vec![]));
    assert!(book.time(Some(T0)) == Some(T0));
    assert!(book.adds(new("p15", Some("someone"), 16, &key_id(100), "p")), "the 16th person");
    assert!(!book.adds(new("p16", Some("someone"), 17, &key_id(101), "p")), "the 17th person");
    for i in 0..7u64 {
        assert!(book.adds(new("p0", None, 1, &key_id(200 + i), "p")));
    }
    assert!(!book.adds(new("p0", None, 1, &key_id(300), "p")), "the 9th key");
    let w = book.written();
    assert!(w.people.len() == 16 && w.people[0].keys.len() == 8);
}

#[test]
fn every_reason_for_a_false_adds() {
    refused("new person without a name", |b| b.adds(new("carl", None, 3, &key_id(10), "ok")));
    refused("bad id", |b| b.adds(new(&a_bad(is_id), Some("carl"), 3, &key_id(10), "ok")));
    refused("bad name of a new person", |b| b.adds(new("carl", Some(&a_bad(is_name)), 3, &key_id(10), "ok")));
    refused("handle of somebody else, new person", |b| b.adds(new("carl", Some("carl"), 2, &key_id(10), "ok")));
    refused("handle is not his", |b| b.adds(new("ada", Some("ada"), 9, &key_id(10), "ok")));
    refused("key already in the book", |b| b.adds(new("ada", None, 1, &key_id(1), "ok")));
    refused("key of another person in the book", |b| b.adds(new("ada", None, 1, &key_id(2), "ok")));
    refused("key id of another form", |b| b.adds(new("ada", None, 1, "AB", "ok")));
    refused("one sign", |b| b.adds(new("ada", None, 1, "A", "ok")));
    refused("five signs", |b| b.adds(new("ada", None, 1, "AAAAA", "ok")));
    refused("bad last sign of three", |b| b.adds(new("ada", None, 1, "AAB", "ok")));
    refused("172 signs", |b| b.adds(new("ada", None, 1, &"A".repeat(172), "ok")));
    refused("bad passkey", |b| b.adds(new("ada", None, 1, &key_id(10), "")));
    refused("bad name for a known person", |b| b.adds(new("ada", Some(&a_bad(is_name)), 1, &key_id(10), "ok")));
}

#[test]
fn owner_again_gives_the_owner_a_new_only_key() {
    let mut book = base();
    assert!(book.begins(signed(&mark(2), "bert", &key_id(2), "b"), None));
    assert!(book.owner_again(new("ada", Some("adanew"), 1, &key_id(9), "machine")));
    let w = book.written();
    assert!(w.sessions.is_empty(), "nobody has a session any more");
    assert!(w.new_owner_key == Some(T0), "new_owner_key is now");
    assert!(
        w.people[0].keys.len() == 1
            && w.people[0].keys[0].id == key_id(9)
            && w.people[0].keys[0].made == T0
            && w.people[0].keys[0].passkey == "machine",
        "the new key is his only one"
    );
    assert!(
        w.people[0].name == "adanew" && w.people[1].keys[0].id == key_id(2),
        "his name came, the keys of the others stay"
    );
    let keys: Vec<Key> = (1..=8u64).map(|i| a_key(&key_id(i), T0 - 1, "old")).collect();
    let mut book = Book::new(a_written(
        T0,
        vec![a_person("ada", "ada", 1, true, keys)],
        vec![a_session(&mark(1), "ada", &key_id(1), T0 - 1, T0 - 1, T0 - 1)],
    ));
    assert!(book.time(Some(T0)) == Some(T0));
    assert!(book.owner_again(new("ada", None, 1, &key_id(20), "machine")), "eight keys before are no reason for a no");
    let w = book.written();
    assert!(
        w.people[0].keys.len() == 1
            && w.people[0].keys[0].id == key_id(20)
            && w.sessions.is_empty()
            && w.new_owner_key == Some(T0)
    );
}

#[test]
fn every_reason_for_a_false_owner_again() {
    refused("not the owner", |b| b.owner_again(new("bert", None, 2, &key_id(10), "ok")));
    refused("no such person", |b| b.owner_again(new("ghost", Some("ghost"), 3, &key_id(10), "ok")));
    refused("bad id", |b| b.owner_again(new(&a_bad(is_id), Some("x"), 3, &key_id(10), "ok")));
    refused("his own key already there", |b| b.owner_again(new("ada", None, 1, &key_id(1), "ok")));
    refused("key of another person", |b| b.owner_again(new("ada", None, 1, &key_id(2), "ok")));
    refused("wrong handle", |b| b.owner_again(new("ada", None, 9, &key_id(10), "ok")));
    refused("key of another form", |b| b.owner_again(new("ada", None, 1, "AB", "ok")));
    refused("bad passkey", |b| b.owner_again(new("ada", None, 1, &key_id(10), "")));
    refused("bad name", |b| b.owner_again(new("ada", Some(&a_bad(is_name)), 1, &key_id(10), "ok")));
}

#[test]
fn ends_takes_the_session_out_once() {
    let mut book = base();
    assert!(book.ends(&mark(1)) && book.written().sessions.is_empty());
    assert!(!book.ends(&mark(1)) && !book.ends(&mark(77)));
}

#[test]
fn takes_key_removes_the_key_and_its_sessions() {
    let mut book = Book::new(a_written(
        T0,
        vec![
            a_person("ada", "ada", 1, true, vec![a_key(&key_id(1), T0 - 10, "a1"), a_key(&key_id(2), T0 - 10, "a2")]),
            a_person("bert", "bert", 2, false, vec![a_key(&key_id(3), T0 - 10, "b1")]),
        ],
        vec![
            a_session(&mark(1), "ada", &key_id(1), T0 - 5, T0 - 5, T0 - 5),
            a_session(&mark(2), "ada", &key_id(1), T0 - 4, T0 - 4, T0 - 4),
            a_session(&mark(3), "ada", &key_id(2), T0 - 3, T0 - 3, T0 - 3),
            a_session(&mark(4), "bert", &key_id(3), T0 - 2, T0 - 2, T0 - 2),
        ],
    ));
    assert!(book.time(Some(T0)) == Some(T0));
    assert!(book.takes_key("ada", &key_id(1)) == Some(Took::Taken));
    let w = book.written();
    assert!(w.people[0].keys.len() == 1 && w.people[0].keys[0].id == key_id(2));
    let marks: Vec<&str> = w.sessions.iter().map(|s| s.mark.as_str()).collect();
    assert!(marks == [&mark(3), &mark(4)], "only the sessions with this key went: {marks:?}");
    assert!(
        book.takes_key("ada", &key_id(2)) == Some(Took::LastOfTheOwner) && book.written().people[0].keys.len() == 1,
        "the last key of the owner stays"
    );
    assert!(
        book.takes_key("bert", &key_id(3)) == Some(Took::Taken) && book.written().people[1].keys.is_empty(),
        "the last key of somebody else goes"
    );
    let marks: Vec<&str> = book.written().sessions.iter().map(|s| s.mark.as_str()).collect();
    assert!(marks == [mark(3)], "and with it his session, and no other one: {marks:?}");
    assert!(
        book.takes_key("ada", &key_id(1)) == Some(Took::NotThere)
            && book.takes_key("ada", &key_id(99)) == Some(Took::NotThere)
            && book.takes_key("ghost", &key_id(1)) == Some(Took::NotThere)
    );
    let mut book = base();
    assert!(book.takes_key("ada", &key_id(2)) == Some(Took::NotThere), "that key is bert's");
    let found = book.finds(Some(&mark(1)), true);
    assert!(book.takes_key("ada", &key_id(1)) == Some(Took::LastOfTheOwner));
    assert!(
        book.may_answer(&found, Some(Question::Home)) == Decision::Answer && book.person_of(&found).is_some(),
        "nothing changed, so the found is still good"
    );
}

#[test]
fn a_found_from_before_a_change_is_worth_nothing() {
    changed(|b| assert!(b.begins(signed(&mark(2), "ada", &key_id(1), "p"), None)));
    changed(|b| assert!(b.said_yes(&b.finds(Some(&mark(1)), true), &key_id(1), "yes")));
    changed(|b| assert!(b.adds(new("ada", None, 1, &key_id(5), "p"))));
    changed(|b| assert!(b.owner_again(new("ada", None, 1, &key_id(5), "p"))));
    changed(|b| assert!(b.ends(&mark(1))));
    changed(|b| assert!(b.takes_key("bert", &key_id(2)) == Some(Took::Taken)));
    changed(|b| assert!(b.time(Some(T0 + 1)) == Some(T0 + 1)));
    changed(|b| b.the_owner_says_it_is(T0 + 2));
    let mut book = base();
    let foreign = base().finds(Some(&mark(1)), true);
    assert!(
        book.may_answer(&foreign, Some(Question::Home)) == Decision::SignedOut,
        "a found of another book is worth nothing"
    );
    assert!(book.person_of(&foreign).is_none() && !book.writes_down(&foreign) && book.written() == &base_written());
}

#[test]
fn a_session_that_is_over_is_taken_out_when_written_down() {
    let one = |began: u64, used: u64| {
        let mut book = Book::new(a_written(
            T0,
            vec![a_person("ada", "ada", 1, true, vec![a_key(&key_id(1), 0, "a")])],
            vec![a_session(&mark(1), "ada", &key_id(1), began, used, began)],
        ));
        assert!(book.time(Some(T0)) == Some(T0));
        let found = book.finds(Some(&mark(1)), true);
        assert!(book.may_answer(&found, Some(Question::Home)) == Decision::SignedOut);
        assert!(book.writes_down(&found), "it was taken out");
        assert!(book.written().sessions.is_empty());
        assert!(book.time(Some(T0 - 1000)) == Some(T0), "the clock went back a little");
        let again = book.finds(Some(&mark(1)), true);
        assert!(
            book.may_answer(&again, Some(Question::Home)) == Decision::SignedOut
                && book.session_of(&again).is_none()
                && !book.writes_down(&again),
            "nothing is found with its mark any more"
        );
    };
    one(T0 - 181 * DAY, T0);
    one(T0 - 40 * DAY, T0 - 31 * DAY);
}

#[test]
fn who_gives_the_person_with_this_handle_and_his_key() {
    let book = base();
    let (person, key) = book.who(&[1; 16], &key_id(1)).unwrap();
    assert!(person.id == "ada" && key.id == key_id(1));
    assert!(book.who(&[1; 16], &key_id(2)).is_none(), "the key of somebody else");
    assert!(book.who(&[9; 16], &key_id(1)).is_none(), "unknown handle");
}

#[test]
fn open_sessions_are_the_open_ones_in_order() {
    let mut book = Book::new(a_written(
        T0,
        vec![a_person("ada", "ada", 1, true, vec![a_key(&key_id(1), 0, "a")])],
        vec![
            a_session(&mark(1), "ada", &key_id(1), T0 - 1, T0 - 1, T0 - 1),
            a_session(&mark(2), "ada", &key_id(1), T0 - 40 * DAY, T0 - 31 * DAY, T0 - 40 * DAY),
            a_session(&mark(3), "ada", &key_id(1), T0 - 181 * DAY, T0, T0),
            a_session(&mark(4), "ada", &key_id(1), T0 - 2, T0 - 2, T0 - 2),
        ],
    ));
    assert!(book.time(Some(T0)) == Some(T0));
    let open: Vec<&str> = book.open_sessions().iter().map(|s| s.mark.as_str()).collect();
    assert!(open == [&mark(1), &mark(4)], "only the well ones, in order: {open:?}");
}

fn door_is_quiet(book: &mut Book) {
    let before = book.written().clone();
    assert!(!book.begins(signed(&mark(2), "ada", &key_id(1), "p"), None));
    let found = book.finds(Some(&mark(1)), true);
    assert!(book.may_answer(&found, Some(Question::Home)) == Decision::SignedOut);
    assert!(!book.said_yes(&found, &key_id(1), "p"));
    assert!(!book.adds(new("ada", None, 1, &key_id(5), "p")));
    assert!(!book.owner_again(new("ada", None, 1, &key_id(5), "p")));
    assert!(!book.ends(&mark(1)) && book.takes_key("ada", &key_id(1)).is_none());
    assert!(book.open_sessions().is_empty() && book.person_of(&found).is_none() && book.session_of(&found).is_none());
    assert!(book.written() == &before, "nothing has changed");
}

#[test]
fn nothing_happens_while_no_moment_counts() {
    let mut book = Book::new(base_written());
    door_is_quiet(&mut book);
    assert!(book.time(Some(T0)) == Some(T0));
    assert!(book.time(Some(T0 - 400_000)).is_none(), "the clock went back too far");
    door_is_quiet(&mut book);
    assert!(book.time(None).is_none());
    door_is_quiet(&mut book);
}

#[test]
fn the_owner_says_it_is_leaves_no_sessions_and_caps_the_moments() {
    let mut written = a_written(
        T0,
        vec![
            a_person("ada", "ada", 1, true, vec![a_key(&key_id(1), T0 - 1, "a")]),
            a_person("bert", "bert", 2, false, vec![a_key(&key_id(2), T0 - 501, "b")]),
        ],
        vec![a_session(&mark(1), "ada", &key_id(1), T0 - 1, T0 - 1, T0 - 1)],
    );
    written.new_owner_key = Some(T0);
    let mut book = Book::new(written);
    assert!(book.time(Some(T0)) == Some(T0));
    book.the_owner_says_it_is(T0 - 500);
    let w = book.written();
    assert!(
        w.sessions.is_empty() && book.latest() == T0 - 500 && w.latest == T0 - 500,
        "no sessions, the moment is his"
    );
    assert!(
        w.people[0].keys[0].made == T0 - 500 && w.people[1].keys[0].made == T0 - 501,
        "no made after the moment, and the one before it stays"
    );
    assert!(w.new_owner_key == Some(T0 - 500), "new_owner_key was capped");
    assert!(
        book.may_answer(&book.finds(Some(&mark(1)), true), Some(Question::Home)) == Decision::SignedOut,
        "nobody is signed in before the next look"
    );
    assert!(!book.begins(signed(&mark(2), "ada", &key_id(1), "p"), None), "nobody signs in before the next look");
    assert!(book.time(Some(T0 - 500)) == Some(T0 - 500));
    assert!(book.begins(signed(&mark(2), "ada", &key_id(1), "p"), None) && book.written().sessions.len() == 1);
}

#[test]
fn the_decision_gets_key_taken_away_and_last_yes_from_the_session() {
    // The house reads no such book, and its rule stands all the same.
    let mut written = base_written();
    written.sessions[0].key = key_id(77);
    let mut book = Book::new(written);
    assert!(book.time(Some(T0)) == Some(T0));
    let found = book.finds(Some(&mark(1)), true);
    assert!(
        book.may_answer(&found, Some(Question::Home)) == Decision::SignedOut,
        "the key of the session is not among the keys of its person"
    );
    assert!(book.open_sessions().is_empty());
    let room = |last_yes: u64, person: &str, key: u64| {
        let mut written = base_written();
        written.people.iter_mut().for_each(|one| one.keys[0].made = 0);
        written.sessions = vec![a_session(&mark(1), person, &key_id(key), T0 - 10 * MINUTE, last_yes, last_yes)];
        let mut book = Book::new(a_written(T0, written.people, written.sessions));
        assert!(book.time(Some(T0)) == Some(T0));
        book.may_answer(&book.finds(Some(&mark(1)), true), Some(Question::Room(Right::OnlyForTheOwner)))
    };
    assert!(room(T0 - MINUTE, "ada", 1) == Decision::Answer, "a yes within five minutes");
    assert!(room(T0 - 6 * MINUTE, "ada", 1) == Decision::NotAllowed, "a yes older than five minutes");
    assert!(room(T0 - MINUTE, "bert", 2) == Decision::NotAllowed, "a yes of somebody who is not the owner");
}
