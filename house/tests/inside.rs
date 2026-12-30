//! Tests for `house::inside`, written from the card alone. Every check names its case, so a red test says what is wrong.

use house::book::Book;
use house::heard::{Moment, Report, Values, Why};
use house::home::Home;
use house::inside::{Clocks, Inside, Said, Trouble};
use house::line::Next;
use house::question::{Address, Head};
use house::wire::Kind;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

const DAY: u64 = 86_400_000;
const T0: u64 = 1_000_000_000_000;
const ASK: &str = "askwordaskwordaskwordaskword12";
const HOME: &str = r#"{"site":"site-1","rooms":[{"id":"ra","name":"Room A"},{"id":"rb","name":"Room B"},{"id":"rc","name":"Room C"}],
"things":[{"id":"ta","room":"ra","kind":"lamp","name":"Lamp A","dim_from":10,"dim_step":5},{"id":"tb","room":"rb","kind":"air","name":"Air B"},
{"id":"tc","room":"rc","kind":"lamp","name":"Lamp C"}]}"#;

fn mark_of(word: &str) -> String {
    Sha256::digest(word.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The word of a session: 43 signs that begin with this.
fn word(begin: &str) -> String {
    format!("{begin:x<43}")
}

/// Only ada is the owner. rooms and the moment at which the key was taken away are written as in the book.
fn person(id: &str, rooms: &str, taken: &str) -> String {
    format!(r#"{{"id":"{id}","owner":{},"rooms":{rooms},"key_taken_away":{taken}}}"#, id == "ada")
}

fn ada() -> Vec<String> {
    vec![person("ada", "null", "null")]
}

fn session(word: &str, who: &str, began: u64, used: u64, closed: bool) -> String {
    let mark = mark_of(word);
    format!(
        r#"{{"mark":"{mark}","person":"{who}","began":{began},"last_used":{used},"closed":{closed},"last_yes":null}}"#
    )
}

fn open_session(word: &str, who: &str) -> String {
    session(word, who, T0 - 1000, T0 - 1000, false)
}

fn over_session(word: &str) -> String {
    session(word, "ada", T0 - 40 * DAY, T0 - 31 * DAY, false) // for 30 days nobody has used it
}

fn begin(keep: &Keep, book: &str) -> Inside {
    let address = Address::new("https://home.example.com").unwrap();
    Inside::new(address, Home::read(HOME).unwrap(), Book::read(book).unwrap(), keep.boxed())
}

fn make_inside(keep: &Keep, people: &[String], sessions: &[String]) -> Inside {
    let (people, sessions) = (people.join(","), sessions.join(","));
    begin(keep, &format!(r#"{{"form":"house-book-1","latest":{T0},"people":[{people}],"sessions":[{sessions}]}}"#))
}

#[derive(Default)]
struct Kept {
    says_no: bool,
    texts: Vec<String>,
    /// The last text for which keep has said true.
    safe: String,
}

#[derive(Clone, Default)]
struct Keep(Arc<Mutex<Kept>>);

impl Keep {
    fn look(&self) -> MutexGuard<'_, Kept> {
        self.0.lock().unwrap()
    }

    fn says(&self, yes: bool) {
        self.look().says_no = !yes;
    }

    fn calls(&self) -> usize {
        self.look().texts.len()
    }

    fn last(&self) -> String {
        self.look().texts.last().expect("keep was called").clone()
    }

    /// The time that is surely on the disk. Before keep has said true for the first time it is the one of the first book.
    fn time(&self) -> u64 {
        let text: serde_json::Value = serde_json::from_str(&self.look().safe).unwrap_or_default();
        text["latest"].as_u64().unwrap_or(T0)
    }

    fn boxed(&self) -> Box<dyn FnMut(&str) -> bool + Send> {
        let keep = self.clone();
        Box::new(move |text| {
            let mut kept = keep.look();
            kept.texts.push(text.to_owned());
            if !kept.says_no {
                kept.safe = text.to_owned();
            }
            !kept.says_no
        })
    }
}

#[derive(Clone)]
struct Ask {
    method: &'static str,
    target: String,
    headers: Vec<(&'static str, String)>,
}

impl Ask {
    fn get(target: &str) -> Ask {
        let headers = vec![("Host", "home.example.com".to_owned()), ("Origin", "https://home.example.com".to_owned())];
        Ask { method: "GET", target: target.to_owned(), headers }
    }

    fn cookie(self, word: &str) -> Ask {
        self.with("Cookie", &format!("__Host-cave={word}"))
    }

    fn not_ours(mut self) -> Ask {
        self.headers[1].1 = "https://other.example.com".to_owned();
        self
    }

    fn post(self) -> Ask {
        Ask { method: "POST", ..self }
    }

    fn with(mut self, name: &'static str, value: &str) -> Ask {
        self.headers.push((name, value.to_owned()));
        self
    }

    fn of(&self, inside: &mut Inside, clocks: Clocks) -> Said {
        let headers: Vec<(&str, &[u8])> = self.headers.iter().map(|(name, value)| (*name, value.as_bytes())).collect();
        let said = inside.asked(&Head { method: self.method, target: &self.target, headers: &headers }, clocks);
        if let Said::Line(number) = said {
            inside.ties(number, Box::new(())); // Here stands no connection behind it.
        }
        said
    }
}

fn values() -> Ask {
    Ask::get(&format!("/api/home/v2/values?ask={ASK}"))
}

fn values_of(room: &str) -> Ask {
    Ask::get(&format!("/api/home/v2/values?ask={ASK}&room={room}"))
}

fn names() -> Ask {
    Ask::get(&format!("/api/home/v2/names?ask={ASK}"))
}

fn changes() -> Ask {
    Ask::get("/api/home/v2/changes")
}

fn at(stopwatch: Moment, machine: u64) -> Clocks {
    Clocks { stopwatch, machine: Some(machine) }
}

/// The body of an answer that is no line, after a look at its status and its kind.
fn whole(name: &str, said: Said, status: u16) -> Vec<u8> {
    let Said::Whole { status: got, kind, body } = said else {
        panic!("{name}: wanted {status}, got a line");
    };
    assert_eq!(got, status, "{name}");
    assert_eq!(kind, if status == 200 { Kind::Json } else { Kind::Nothing }, "{name}");
    assert_eq!(body.is_empty(), status != 200, "{name}: only a 200 has a body");
    body
}

fn line(name: &str, said: Said) -> u64 {
    match said {
        Said::Line(number) => number,
        Said::Whole { status, .. } => panic!("{name}: wanted a line, got {status}"),
    }
}

/// Every room that stands anywhere in this answer or word, and every thing with its room.
fn check_visible(name: &str, body: &[u8], allowed: &[&str]) -> Vec<String> {
    let value: serde_json::Value = serde_json::from_slice(body).expect("right JSON");
    let of = |field: &str| value[field].as_array().cloned().unwrap_or_default();
    let mut rooms: Vec<String> = value["room"].as_str().map(str::to_owned).into_iter().collect();
    rooms.extend(of("rooms").iter().map(|room| room["id"].as_str().or(room.as_str()).unwrap().to_owned()));
    rooms.extend(of("things").iter().map(|thing| thing["room"].as_str().unwrap().to_owned()));
    for room in rooms {
        assert!(allowed.contains(&room.as_str()), "{name}: {room} stands in it");
    }
    of("things").iter().map(|thing| thing["id"].as_str().unwrap().to_owned()).collect()
}

fn says(event: &str, data: &str) -> Next {
    Next::Say(format!("event: {event}\ndata: {data}\n\n"))
}

fn changed(room: &str) -> Next {
    says("changed", &format!(r#"{{"rooms":["{room}"]}}"#))
}

/// tb is the thermometer, and every other thing is a lamp.
fn report(thing: &str, at: Moment) -> Report {
    let values = if thing == "tb" {
        Values::Air { temperature: Some(2000), humidity: Some(4000), co2: Some(600) }
    } else {
        Values::Lamp { on: Some(true), brightness: Some(5000) }
    };
    Report { thing: thing.to_owned(), at, holds: 60, values }
}

fn is_closed(text: &str, word: &str) -> bool {
    let begin = text.split(&format!(r#""mark":"{}""#, mark_of(word))).nth(1).expect("the session is there");
    begin.split('}').next().unwrap().contains(r#""closed":true"#)
}

#[test]
fn every_kind_of_question_in_every_state_of_a_session() {
    assert_eq!(mark_of(&"A".repeat(43)), "0f007385b6f9d4b7eeb2748605afe1a984a0a3bfa3f014d09e2a784ce9e5cd1a");
    let asks = [
        ("values", values(), 200),
        ("one room", values_of("ra"), 200),
        ("names", names(), 200),
        ("line", changes(), 200),
        ("short word", Ask::get("/api/home/v2/values?ask=short"), 400),
        ("POST", changes().post(), 400),
        ("a body", changes().with("Content-Length", "3"), 400),
        ("nowhere", Ask::get("/nowhere"), 400),
    ];
    let w = word("w1");
    let taken = [person("ada", "null", &(T0 - 500).to_string())];
    let open = open_session(&w, "ada");
    let states = [
        ("none", None, ada(), open.clone(), 401),
        ("unknown", Some(word("zz")), ada(), open.clone(), 401),
        ("closed", Some(w.clone()), ada(), session(&w, "ada", T0 - 1000, T0 - 1000, true), 401),
        ("over after 30 days", Some(w.clone()), ada(), over_session(&w), 401),
        ("over after 180 days", Some(w.clone()), ada(), session(&w, "ada", T0 - 181 * DAY, T0 - 1000, false), 401),
        ("key taken away", Some(w.clone()), taken.to_vec(), open.clone(), 401),
        ("not from us", Some(w.clone()), ada(), open.clone(), 403),
        ("open", Some(w.clone()), ada(), open, 200),
    ];
    for (state, cookie, people, stored, status) in &states {
        for (kind, ask, when_open) in &asks {
            let name = format!("{kind}, session {state}");
            let ask = cookie.iter().fold(ask.clone(), |ask, word| ask.cookie(word));
            let ask = if *status == 403 { ask.not_ours() } else { ask };
            let mut inside = make_inside(&Keep::default(), people, std::slice::from_ref(stored));
            let said = ask.of(&mut inside, at(1000, T0));
            match (if *status == 200 { *when_open } else { *status }, *kind) {
                (200, "line") => assert_eq!(line(&name, said), 1, "the numbers begin with 1"),
                (wanted, _) => drop(whole(&name, said, wanted)),
            }
        }
    }
}

#[test]
fn one_person_sees_one_room_only() {
    let w = word("w2");
    let ben = [person("ben", r#"["ra"]"#, "null")];
    let mut inside = make_inside(&Keep::default(), &ben, &[open_session(&w, "ben")]);
    for (name, ask) in [("values", values()), ("names", names()), ("ra", values_of("ra"))] {
        let body = whole(name, ask.cookie(&w).of(&mut inside, at(1000, T0)), 200);
        assert_eq!(check_visible(name, &body, &["ra"]), ["ta"], "{name}");
    }
    for room in ["rb", "rz"] {
        whole(room, values_of(room).cookie(&w).of(&mut inside, at(1000, T0)), 403);
    }
}

#[test]
fn an_answer_is_about_the_room_and_the_moment_of_its_question() {
    let w = word("w3");
    let mut inside = make_inside(&Keep::default(), &ada(), &[open_session(&w, "ada")]);
    assert!(inside.hears(report("ta", 1000), 1000));
    let body = whole("ra", values_of("ra").cookie(&w).of(&mut inside, at(5000, T0)), 200);
    assert_eq!(check_visible("ra", &body, &["ra"]), ["ta"], "somebody who sees all asks for one room");
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!((&answer["things"][0]["age"], &answer["ask"]), (&4.into(), &ASK.into()), "four seconds later");
}

#[test]
fn a_session_over_at_the_question_is_closed_before_the_answer() {
    let (w, keep) = (word("w4"), Keep::default());
    let mut inside = make_inside(&keep, &ada(), &[over_session(&w)]);
    for time in ["first", "second"] {
        whole(time, values().cookie(&w).of(&mut inside, at(1000, T0)), 401);
        assert_eq!(keep.calls(), 1, "{time}: keep is called once, before the first answer is there");
        assert!(is_closed(&keep.last(), &w), "in the text that keep got, the session is closed");
    }
}

#[test]
fn when_keep_says_false_the_house_is_behind() {
    let (over, w, keep) = (word("over"), word("open"), Keep::default());
    let mut inside = make_inside(&keep, &ada(), &[over_session(&over), open_session(&w, "ada")]);
    let first = line("while keep says true", changes().cookie(&w).of(&mut inside, at(1000, T0)));
    assert_eq!((first, keep.calls()), (1, 0));
    keep.says(false);
    whole("the session that is over", values().cookie(&over).of(&mut inside, at(1000, T0)), 503);
    assert_eq!(keep.calls(), 1);
    for (calls, (name, ask)) in
        (2..).zip([("values", values()), ("names", names()), ("line", changes()), ("nowhere", Ask::get("/nowhere"))])
    {
        whole(name, ask.cookie(&w).of(&mut inside, at(1000, T0)), 503);
        assert_eq!(keep.calls(), calls, "{name}: every question calls keep once");
    }
    assert_eq!((inside.word(first, at(1000, T0)), keep.calls()), (Next::End, 6), "a word calls keep once, and ends");
    keep.says(true);
    assert!(inside.keeps(at(1000, T0)));
    assert_eq!((inside.word(first, at(2000, T0)), keep.calls()), (Next::End, 7), "this number is not there any more");
    whole("still closed", values().cookie(&over).of(&mut inside, at(2000, T0)), 401);
    whole("answered again", values().cookie(&w).of(&mut inside, at(2000, T0)), 200);
    assert_eq!(line("a free place", changes().cookie(&w).of(&mut inside, at(2000, T0))), 2, "no number comes twice");
    assert_eq!(keep.calls(), 7, "nothing was closed since then");
}

#[test]
fn every_line_ends_when_the_clock_or_the_disk_is_away_for_one_question() {
    for what in ["clock", "disk"] {
        let (over, w, keep) = (word("over"), word("open"), Keep::default());
        let mut inside = make_inside(&keep, &ada(), &[over_session(&over), open_session(&w, "ada")]);
        let open = |inside: &mut Inside| line(what, changes().cookie(&w).of(inside, at(1000, T0)));
        let numbers = [(); 4].map(|()| open(&mut inside));
        keep.says(what == "clock");
        let away = Clocks { stopwatch: 1000, machine: (what == "disk").then_some(T0) };
        whole(what, values().cookie(&over).of(&mut inside, away), 503);
        keep.says(true);
        whole("it is back", values().cookie(&w).of(&mut inside, at(1000, T0)), 200);
        assert!(what == "clock" || is_closed(&keep.last(), &over), "the closed session comes onto the disk first");
        assert_eq!(numbers.map(|number| inside.word(number, at(1000, T0))), [(); 4].map(|()| Next::End), "{what}");
        assert_eq!([(); 4].map(|()| open(&mut inside)), [5, 6, 7, 8], "{what}: all four places are free");
    }
}

#[test]
fn no_machine_clock_no_moment() {
    let (over, w, keep) = (word("over"), word("open"), Keep::default());
    let mut inside = make_inside(&keep, &ada(), &[open_session(&w, "ada"), over_session(&over)]);
    let none = Clocks { stopwatch: 1000, machine: None };
    for (ask, word) in [(values(), &w), (names(), &w), (changes(), &w), (Ask::get("/nowhere"), &w), (values(), &over)] {
        whole(&ask.target.clone(), ask.cookie(word).of(&mut inside, none), 503);
    }
    assert_eq!(keep.calls(), 0, "no question without a clock calls keep");
    whole("after the clock was set", values().cookie(&w).of(&mut inside, at(2000, T0)), 200);
    assert!(inside.keeps(none) && keep.calls() == 1, "keeps calls keep also when no moment counts");
}

#[test]
fn a_clock_that_goes_back() {
    let w = word("w7");
    let mut inside = make_inside(&Keep::default(), &ada(), &[open_session(&w, "ada")]);
    for (back, status) in [(0, 200), (240_000, 200), (300_000, 200), (300_001, 503), (3_600_000, 503), (0, 200)] {
        whole(&format!("{back} back"), values().cookie(&w).of(&mut inside, at(1000, T0 - back)), status);
    }
}

#[test]
fn an_open_line_says_here_and_then_what_has_changed() {
    let w = word("w8");
    let ben = [person("ben", r#"["ra"]"#, "null")];
    let mut inside = make_inside(&Keep::default(), &ben, &[open_session(&w, "ben")]);
    let number = line("open", changes().cookie(&w).of(&mut inside, at(1000, T0)));
    assert_eq!(inside.word(number, at(1000, T0)), says("here", "{}"), "at once");
    assert!(inside.hears(report("ta", 1000), 1000));
    assert_eq!(inside.word(number, at(1000, T0)), changed("ra"), "after something new");
    let nothing = [("again", "ta", 1000), ("a thing that is not there", "tz", 1000), ("older", "ta", 999)];
    for (name, thing, moment) in nothing {
        assert!(!inside.hears(report(thing, moment), 1000), "{name}");
        assert_eq!(inside.word(number, at(1500, T0)), Next::WaitUntil(16_000), "{name}");
    }
    assert!(inside.hears(report("tb", 1000), 1000), "news from a room that ben may not see");
    assert_eq!(inside.word(number, at(1500, T0)), Next::WaitUntil(16_000), "it stands in no word");
    assert_eq!(inside.word(number, at(16_000, T0)), says("here", "{}"), "when it is due");
}

#[test]
fn a_session_over_while_its_line_is_open() {
    let (w, other, keep) = (word("w9"), word("other"), Keep::default());
    let sessions = [session(&w, "ada", T0 - 170 * DAY, T0 - DAY, false), open_session(&other, "ada")];
    let mut inside = make_inside(&keep, &ada(), &sessions);
    let number = line("open", changes().cookie(&w).of(&mut inside, at(1000, T0)));
    let later = T0 + 10 * DAY; // 180 days after it began
    for time in ["first", "second"] {
        assert_eq!(inside.word(number, at(2000, later)), Next::End, "{time}");
        assert_eq!(
            keep.calls(),
            2,
            "{time}: the new time was kept, and then that the end of the line closed the session"
        );
    }
    assert!(is_closed(&keep.last(), &w) && !is_closed(&keep.last(), &other));
    assert_eq!(line("a free place", changes().cookie(&other).of(&mut inside, at(2000, later))), 2);
    whole("signed out", values().cookie(&w).of(&mut inside, at(3000, later)), 401);
}

#[test]
fn the_end_of_a_line_is_a_use_and_closes_what_is_over() {
    for (days, closed) in [(5, false), (30, true)] {
        let (w, keep) = (word("w10"), Keep::default());
        let mut inside = make_inside(&keep, &ada(), &[open_session(&w, "ada")]);
        let number = line("open", changes().cookie(&w).of(&mut inside, at(1000, T0)));
        let later = T0 + days * DAY;
        inside.ends(number, at(2000, later));
        assert_eq!(keep.calls(), usize::from(closed), "after {days} days");
        assert!(inside.keeps(at(2000, later)));
        let used = if closed { T0 } else { later };
        assert_eq!(is_closed(&keep.last(), &w), closed, "after {days} days");
        assert!(keep.last().contains(&format!(r#""last_used":{used},"#)), "after {days} days: {}", keep.last());
    }
}

#[test]
fn sixteen_lines_and_no_place_for_the_seventeenth() {
    let words: Vec<String> = (0..4).map(|index| word(&format!("p{index}"))).collect();
    let sessions: Vec<String> = words.iter().map(|word| open_session(word, "ada")).collect();
    let mut inside = make_inside(&Keep::default(), &ada(), &sessions);
    let open = |inside: &mut Inside, session: usize| changes().cookie(&words[session]).of(inside, at(1000, T0));
    for number in 1..=16 {
        assert_eq!(line("one of sixteen", open(&mut inside, (number as usize - 1) / 4)), number);
        if number == 4 {
            whole("the 5th of one session", open(&mut inside, 0), 503);
            assert_eq!(inside.troubles(), [Trouble::NoPlace]);
        }
    }
    whole("the 17th", open(&mut inside, 1), 503);
    assert_eq!(inside.troubles(), [Trouble::NoPlace]);
    inside.ends(1, at(1000, T0));
    inside.ends(1, at(1000, T0));
    assert_eq!(line("one place is free", open(&mut inside, 0)), 17, "no number comes twice");
    whole("ends twice has freed one place only", open(&mut inside, 0), 503);
}

#[test]
fn reports_and_doubts_with_and_without_open_lines() {
    let w = word("w12");
    let mut inside = make_inside(&Keep::default(), &ada(), &[open_session(&w, "ada")]);
    assert!(inside.hears(report("ta", 1000), 1000));
    for (why, moment, is_new) in [(Why::Silent, 1000, true), (Why::Silent, 1000, false), (Why::Apart, 999, false)] {
        assert_eq!(inside.doubts("ta", why, moment, moment), is_new, "{why:?} at {moment}");
    }
    assert!(!inside.doubts("tz", Why::Apart, 1000, 1000), "a thing that is not there");
    assert!(inside.doubts("ta", Why::Apart, 1001, 1001), "another reason");
    let numbers = [(); 3].map(|()| line("open", changes().cookie(&w).of(&mut inside, at(2000, T0))));
    let all_say = |inside: &mut Inside, moment, word: &Next| {
        for number in numbers {
            assert_eq!(&inside.word(number, at(moment, T0)), word, "line {number} at {moment}");
        }
    };
    all_say(&mut inside, 2000, &says("here", "{}"));
    assert!(inside.hears(report("tb", 2000), 2000));
    all_say(&mut inside, 2000, &changed("rb"));
    assert!(!inside.hears(report("tb", 2000), 2000), "the same again");
    all_say(&mut inside, 3000, &Next::WaitUntil(17_000));
    assert!(inside.doubts("tb", Why::Silent, 3000, 3000));
    all_say(&mut inside, 3000, &changed("rb"));
}

#[test]
fn keeps_writes_the_last_use_and_the_moment_down() {
    let (w, keep) = (word("w13"), Keep::default());
    let mut inside = make_inside(&keep, &ada(), &[open_session(&w, "ada")]);
    whole("a question", values().cookie(&w).of(&mut inside, at(1000, T0 + 7)), 200);
    assert!(inside.keeps(at(1000, T0 + 9)) && keep.calls() == 1);
    for part in [format!(r#""latest":{}"#, T0 + 9), format!(r#""last_used":{}"#, T0 + 7), mark_of(&w)] {
        assert!(keep.last().contains(&part), "{part}");
    }
    let mut next = begin(&Keep::default(), &keep.last());
    whole("a new house goes on with it", values().cookie(&w).of(&mut next, at(1000, T0 + 9)), 200);
}

/// A house that begins with what is surely on the disk, or with the first book when nothing was kept.
fn after_a_crash(keep: &Keep, first: &str) -> Inside {
    let safe = keep.look().safe.clone();
    begin(&Keep::default(), if safe.is_empty() { first } else { &safe })
}

#[test]
fn a_jump_of_the_clock_is_on_the_disk_before_an_answer() {
    // Nobody asks with the second session while the clock is far ahead, and there it would be over.
    let (w, other) = (word("w15"), word("other"));
    let sessions = [open_session(&w, "ada"), session(&other, "ada", T0 - 10 * DAY, T0 - 2 * DAY, false)];
    let first = format!(
        r#"{{"form":"house-book-1","latest":{T0},"people":[{}],"sessions":[{}]}}"#,
        ada().join(","),
        sessions.join(",")
    );
    let later = T0 + 29 * DAY;
    type Way = fn(&mut Inside, &str, u64);
    let ways: [(&str, Way); 2] = [
        ("a question", |inside, w, later| drop(whole("29 days", values().cookie(w).of(inside, at(2000, later)), 200))),
        ("a word on a line", |inside, w, later| {
            let number = line("before the jump", changes().cookie(w).of(inside, at(1000, T0)));
            assert_eq!(inside.word(number, at(2000, later)), says("here", "{}"));
        }),
    ];
    for (way, jumps) in ways {
        let keep = Keep::default();
        let mut inside = begin(&keep, &first);
        whole("before the jump", values().cookie(&w).of(&mut inside, at(1000, T0)), 200);
        assert_eq!(keep.calls(), 0, "{way}: nothing has to be kept yet");
        jumps(&mut inside, &w, later);
        assert_eq!(keep.calls(), 1, "{way}: the time is kept before the answer");
        assert_eq!(keep.time(), later, "{way}");
        // The program is killed. The clock goes back to where it was, or by the five minutes that it may.
        for (back, status) in [(29 * DAY, 503), (300_001, 503), (300_000, 401), (0, 401)] {
            let said = values().cookie(&other).of(&mut after_a_crash(&keep, &first), at(1000, later - back));
            whole(&format!("{way}, {back} back: the session that was over"), said, status);
        }
    }
}

#[test]
fn no_answer_after_a_jump_that_the_disk_does_not_take() {
    let (w, keep) = (word("w16"), Keep::default());
    let mut inside = make_inside(&keep, &ada(), &[open_session(&w, "ada")]);
    let numbers = [(); 2].map(|()| line("open", changes().cookie(&w).of(&mut inside, at(1000, T0))));
    keep.says(false);
    whole("a question", values().cookie(&w).of(&mut inside, at(2000, T0 + DAY)), 503);
    keep.says(true);
    assert_eq!(
        numbers.map(|number| inside.word(number, at(2000, T0 + DAY))),
        [Next::End, Next::End],
        "no line is left"
    );
    whole("the disk is there again", values().cookie(&w).of(&mut inside, at(2000, T0 + DAY)), 200);
    assert_eq!(keep.time(), T0 + DAY);
}

#[test]
fn the_time_on_the_disk_is_never_far_behind_an_answer() {
    let (w, keep) = (word("w17"), Keep::default());
    let mut inside = make_inside(&keep, &ada(), &[open_session(&w, "ada")]);
    // How long after the beginning, whether the program keeps the book then, and how often keep was called up to there.
    let steps = [
        (60_000, false, 0),
        (120_000, false, 0),
        (120_001, false, 1),
        (240_001, false, 1),
        (240_002, false, 2),
        (300_000, true, 3),
        (420_000, false, 3),
        (300_000, false, 3), // the clock goes back a little, and the house stays where it was
        (420_001, false, 4),
    ];
    for (after, keeps, calls) in steps {
        let clocks = at(1000, T0 + after);
        if keeps {
            assert!(inside.keeps(clocks));
        } else {
            whole(&format!("after {after}"), values().cookie(&w).of(&mut inside, clocks), 200);
        }
        assert_eq!(keep.calls(), calls, "after {after}");
    }
}

#[test]
fn troubles_come_once_and_in_order() {
    let (w, keep) = (word("w14"), Keep::default());
    let mut inside = make_inside(&keep, &ada(), &[open_session(&w, "ada")]);
    assert!(inside.troubles().is_empty());
    for time in ["first", "second"] {
        for _ in 0..2 {
            let _open = [(); 4].map(|()| line("open", changes().cookie(&w).of(&mut inside, at(1000, T0))));
            whole("the 5th line", changes().cookie(&w).of(&mut inside, at(1000, T0)), 503);
            whole("no clock", values().cookie(&w).of(&mut inside, Clocks { stopwatch: 1000, machine: None }), 503);
            keep.says(false);
            assert!(!inside.keeps(at(1000, T0)));
            keep.says(true);
        }
        assert_eq!(inside.troubles(), [Trouble::NoClock, Trouble::NotKept, Trouble::NoPlace], "{time}");
        assert!(inside.troubles().is_empty(), "{time}: they are forgotten");
    }
}

struct Chance(u64);

impl Chance {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % limit
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u64) as usize]
    }
}

/// Two of the six sessions of a play belong to each of them, and these are the rooms that he may see.
const PLAYERS: [(&str, &[&str]); 3] = [("ada", &["ra", "rb", "rc"]), ("ben", &["ra"]), ("cy", &["rb", "rc"])];

#[test]
fn a_play_of_five_thousand_steps() {
    let mut chance = Chance(0x1234_5678_9abc_def0);
    let (mut answers, mut news, mut outs) = (0, 0, 0);
    for story in 0..20 {
        let played = play(&format!("story {story}"), &mut chance);
        (answers, news, outs) = (answers + played.0, news + played.1, outs + played.2);
    }
    assert!(
        answers > 200 && news > 50 && outs > 50,
        "it was a dull play: {answers} answers, {news} words, {outs} outs"
    );
}

/// 250 steps. It gives the number of the answers, of the words on a line, and of the sessions that ended.
fn play(story: &str, chance: &mut Chance) -> (usize, usize, usize) {
    let words: Vec<String> = (0..7).map(|index| word(&format!("play{index}"))).collect(); // the last one is in no book
    let people = [ada().remove(0), person("ben", r#"["ra"]"#, "null"), person("cy", r#"["rb","rc"]"#, "null")];
    let sessions: Vec<String> = (0..6).map(|index| open_session(&words[index], PLAYERS[index / 2].0)).collect();
    let keep = Keep::default();
    let mut inside = make_inside(&keep, &people, &sessions);
    let (mut machine, mut stopwatch) = (T0, 1000_u64);
    let mut lines: Vec<(u64, usize)> = Vec::new();
    let (mut signed_out, mut answers, mut news) = (HashSet::new(), 0, 0);
    for step in 0..250 {
        let name = format!("{story}, step {step}");
        stopwatch += chance.below(30_000);
        match chance.below(80) {
            0..=6 => machine += chance.below(600_000),
            7..=8 => machine += chance.below(20 * DAY),
            9 => machine -= 240_000 + chance.below(3_600_000),
            _ => (),
        }
        keep.says(chance.below(20) != 0);
        let clocks = at(stopwatch, machine);
        match chance.below(14) {
            0..=7 => {
                let room = chance.one_of(&["ra", "rb", "rc", "rz"]);
                let asks = [values(), values_of(room), names(), changes(), Ask::get("/nowhere"), changes().post()];
                let who = chance.below(8) as usize;
                let mut ask = asks[chance.below(6) as usize].clone();
                if let Some(word) = words.get(who) {
                    ask = ask.cookie(word);
                }
                if chance.below(8) == 0 {
                    ask = ask.not_ours();
                }
                match ask.of(&mut inside, clocks) {
                    Said::Whole { status: 401, .. } => drop(signed_out.insert(who)),
                    Said::Whole { status: 400 | 403 | 503, body, .. } => assert!(body.is_empty(), "{name}"),
                    said => {
                        assert!(!signed_out.contains(&who) && who < 6, "{name}: {said:?} for session {who}");
                        match said {
                            Said::Line(number) => lines.push((number, who)),
                            Said::Whole { body, .. } => drop(check_visible(&name, &body, PLAYERS[who / 2].1)),
                        }
                        assert!(
                            machine.saturating_sub(keep.time()) <= 120_000,
                            "{name}: the disk is far behind the answer"
                        );
                        answers += 1;
                    }
                }
            }
            8..=9 if !lines.is_empty() => {
                let (number, who) = chance.one_of(&lines);
                match inside.word(number, clocks) {
                    Next::Say(word) => {
                        let data = word.split_once("data: ").expect("a word has data").1;
                        check_visible(&name, data.as_bytes(), PLAYERS[who / 2].1);
                        assert!(
                            machine.saturating_sub(keep.time()) <= 120_000,
                            "{name}: the disk is far behind the word"
                        );
                        news += 1;
                    }
                    Next::End => lines.retain(|(open, _)| *open != number),
                    Next::WaitUntil(moment) => assert!(moment > stopwatch, "{name}"),
                }
            }
            10 if !lines.is_empty() => {
                let (number, _) = lines.swap_remove(chance.below(lines.len() as u64) as usize);
                inside.ends(number, clocks);
            }
            11..=12 => {
                let heard = stopwatch.saturating_sub(chance.below(200_000));
                let thing = chance.one_of(&["ta", "tb", "tc", "tz"]);
                if chance.below(3) == 0 {
                    inside.doubts(thing, chance.one_of(&[Why::Silent, Why::Apart, Why::Unfit]), heard, stopwatch);
                } else {
                    inside.hears(report(thing, heard), stopwatch);
                }
            }
            _ => assert_eq!(inside.keeps(clocks), !keep.look().says_no, "{name}"),
        }
        let safe = keep.look().safe.clone();
        if step % 50 == 49 && !safe.is_empty() {
            // The program ends here, and the next one begins with what was surely on the disk.
            inside = begin(&keep, &safe);
            lines.clear();
        }
    }
    (answers, news, signed_out.len())
}
