mod device;

use device::{Device, HOST, ORIGIN, decode, parse, ready};
use house::book_2::Book;
use house::door::{Cookie, Door, Knock, No, Reply};
use house::home::Home;
use house::inside::{Clocks, Inside, Said};
use house::line::Next;
use house::question::{Address, Head};
use house::written::{Key, Person, Session, Written};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::array;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

const PAGE: &str = "https://home.example.com";
const A1: &str = "192.0.2.1";
const A2: &str = "192.0.2.2";
const A3: &str = "192.0.2.3";
const MONTH: u64 = 30 * 24 * 60 * 60 * 1000;
const NAMES: [&str; 16] = [
    "to-sign-in",
    "sign-in",
    "look",
    "to-bring",
    "bring",
    "wait",
    "me",
    "to-yes",
    "yes",
    "people",
    "invite",
    "accept",
    "refuse",
    "take-key",
    "end",
    "sign-out",
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn mark(word: &str) -> String {
    hex(&Sha256::digest(word.as_bytes()))
}

fn device(number: u8) -> Device {
    Device { seed: [number; 32], id: vec![number; 16], ..Device::default() }
}

struct Disk {
    tries: Vec<String>,
    kept: Vec<String>,
    ok: bool,
}

struct House {
    inside: Inside,
    disk: Arc<Mutex<Disk>>,
}

fn home() -> Home {
    Home::read(r#"{"site":"site","rooms":[{"id":"room","name":"room"}],"things":[]}"#).unwrap()
}

fn new_house(book: Book) -> House {
    let door_address = Address::new(ORIGIN).unwrap();
    let call = Arc::new(AtomicU8::new(1));
    let counter = call.clone();
    let chance = Box::new(move || {
        let number = counter.fetch_add(1, Relaxed);
        array::from_fn(|place| if place == 0 { number } else { place as u8 })
    });
    let door = Door::new(&door_address, chance).unwrap();
    let disk = Arc::new(Mutex::new(Disk { tries: Vec::new(), kept: Vec::new(), ok: true }));
    let shared = disk.clone();
    let inside = Inside::new(
        Address::new(PAGE).unwrap(),
        home(),
        book,
        door,
        Box::new(move |text| {
            let mut disk = shared.lock().unwrap();
            disk.tries.push(text.to_owned());
            if disk.ok {
                disk.kept.push(text.to_owned());
                true
            } else {
                false
            }
        }),
    );
    House { inside, disk }
}

fn empty_book() -> Book {
    Book::new(Written { latest: 0, new_owner_key: None, people: Vec::new(), sessions: Vec::new() })
}

fn book(latest: u64, people: Vec<Person>, sessions: Vec<Session>) -> Book {
    Book::new(Written { latest, new_owner_key: None, people, sessions })
}

fn key(id: &str) -> Key {
    Key { id: id.to_owned(), made: 0, passkey: "passkey".to_owned() }
}

fn person(id: &str, owner: bool, key_id: &str, handle: u8) -> Person {
    Person { id: id.to_owned(), name: id.to_owned(), handle: [handle; 16], owner, rooms: None, keys: vec![key(key_id)] }
}

fn session(word: &str, person_id: &str, key_id: &str, began: u64, last_used: u64, last_yes: u64) -> Session {
    Session { mark: mark(word), person: person_id.to_owned(), key: key_id.to_owned(), began, last_used, last_yes }
}

fn clocks(at: u64) -> Clocks {
    Clocks { stopwatch: at, machine: Some(at) }
}

fn no_clock() -> Clocks {
    Clocks { stopwatch: 0, machine: None }
}

fn ask_clocks(
    house: &mut House,
    address: &str,
    name: &str,
    body: &str,
    session: Option<&str>,
    clocks: Clocks,
) -> Reply {
    house.inside.knocks(Knock { name, body, address, session, from_us: true }, clocks)
}

fn ask(house: &mut House, address: &str, name: &str, body: &str, session: Option<&str>, at: u64) -> Reply {
    ask_clocks(house, address, name, body, session, clocks(at))
}

fn home_ask(house: &mut House, word: Option<&str>, at: u64) -> Said {
    let cookie = word.map(|word| format!("__Host-cave={word}")).unwrap_or_default();
    let headers = [("host", HOST.as_bytes()), ("origin", PAGE.as_bytes()), ("cookie", cookie.as_bytes())];
    let head = Head { method: "GET", target: "/api/home/v2/changes", headers: &headers };
    house.inside.asked(&head, clocks(at))
}

fn open_line(house: &mut House, word: &str, at: u64) -> u64 {
    match home_ask(house, Some(word), at) {
        Said::Line(number) => number,
        other => panic!("no line for {word}: {other:?}"),
    }
}

struct Tied(Arc<AtomicBool>);

impl Drop for Tied {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

fn tie(house: &mut House, line: u64) -> Arc<AtomicBool> {
    let gone = Arc::new(AtomicBool::new(false));
    house.inside.ties(line, Box::new(Tied(gone.clone())));
    gone
}

fn dropped(flag: &Arc<AtomicBool>) -> bool {
    flag.load(Relaxed)
}

fn ended(house: &mut House, line: u64, at: u64) -> bool {
    house.inside.word(line, clocks(at)) == Next::End
}

fn empty_503(reply: &Reply) -> bool {
    reply.status == 503 && reply.body.is_empty() && reply.cookie == Cookie::Stays && !reply.keeps && reply.why.is_none()
}

fn body(value: &Value) -> String {
    value.to_string()
}

fn to_sign_in(house: &mut House, address: &str, phone: &Device, session: Option<&str>, at: u64) -> (String, Value) {
    let reply = ask(house, address, "to-sign-in", "{}", session, at);
    assert_eq!((reply.status, reply.why), (200, None), "to-sign-in");
    let asked = parse(&reply.body);
    let ticket = asked["ticket"].as_str().unwrap().to_owned();
    (ticket, asked["options"].clone())
}

fn sign_in(house: &mut House, address: &str, phone: &Device, session: Option<&str>, at: u64) -> Reply {
    let (ticket, options) = to_sign_in(house, address, phone, session, at);
    let signed = parse(&ready(phone, &options).authentication());
    let body = body(&json!({ "ticket": ticket, "signed": signed }));
    ask(house, address, "sign-in", &body, session, at)
}

fn session_word(reply: Reply) -> String {
    let Cookie::Is(word) = reply.cookie else { panic!("no cookie: {:?}", reply.why) };
    assert_eq!((reply.status, reply.body.as_str(), reply.keeps, reply.why), (200, "{}", true, None));
    word
}

fn bring(house: &mut House, address: &str, phone: &mut Device, link: &str, name: Option<&str>, at: u64) -> Value {
    let reply = ask(house, address, "to-bring", &body(&json!({ "link": link, "name": name })), None, at);
    assert_eq!((reply.status, reply.why), (200, None), "to-bring");
    let asked = parse(&reply.body);
    phone.handle = Some(decode(asked["options"]["user"]["id"].as_str().unwrap()));
    let made = parse(&ready(phone, &asked["options"]).registration());
    let body = body(&json!({ "link": link, "ticket": asked["ticket"], "made": made }));
    let reply = ask(house, address, "bring", &body, None, at);
    assert_eq!((reply.status, reply.why), (200, None), "bring");
    parse(&reply.body)
}

fn first_sign_in(house: &mut House, phone: &mut Device, at: u64) -> String {
    let link = "l".repeat(43);
    assert!(house.inside.first(&mark(&link), clocks(at)));
    bring(house, A1, phone, &link, Some("Ada"), at);
    session_word(sign_in(house, A1, phone, None, at))
}

fn invite_sign_in(house: &mut House, owner: &str, phone: &mut Device, address: &str, at: u64) -> String {
    let reply = ask(house, A1, "invite", &body(&json!({ "person": null, "name": "Ben" })), Some(owner), at);
    assert_eq!((reply.status, reply.why), (200, None), "invite");
    let invited = parse(&reply.body);
    let link = invited["link"].as_str().unwrap().to_owned();
    let person = invited["person"].as_str().unwrap().to_owned();
    let digits = bring(house, address, phone, &link, None, at)["digits"].clone();
    let reply = ask(house, A1, "accept", &body(&json!({ "person": person, "digits": digits })), Some(owner), at);
    assert_eq!((reply.status, reply.why), (200, None), "accept");
    session_word(sign_in(house, address, phone, None, at))
}

#[test]
fn sign_in_keeps_the_book_before_the_cookie_and_home_questions_work_around_it() {
    let mut house = new_house(empty_book());
    let Said::Whole { status, .. } = home_ask(&mut house, None, 0) else { panic!("the home answered") };
    assert_eq!(status, 401);

    let mut ada = device(1);
    let owner = first_sign_in(&mut house, &mut ada, 0);
    {
        let disk = house.disk.lock().unwrap();
        assert_eq!(disk.kept.len(), 1);
        let kept = parse(&disk.kept[0]);
        let marks: Vec<&str> =
            kept["sessions"].as_array().unwrap().iter().map(|one| one["mark"].as_str().unwrap()).collect();
        assert!(marks.contains(&mark(&owner).as_str()));
    }

    let old_line = open_line(&mut house, &owner, 0);
    let old_flag = tie(&mut house, old_line);
    let again = session_word(sign_in(&mut house, A1, &ada, Some(&owner), 0));
    assert_ne!(again, owner);
    assert!(dropped(&old_flag));
    assert!(ended(&mut house, old_line, 0));
    let new_line = open_line(&mut house, &again, 0);
    assert!(new_line > old_line);
}

#[test]
fn no_clock_answers_503_for_all_sixteen_questions_and_writes_nothing() {
    let word = "o".repeat(43);
    let mut house =
        new_house(book(1000, vec![person("owner", true, "k", 1)], vec![session(&word, "owner", "k", 0, 1000, 1000)]));
    for name in NAMES {
        let reply = ask_clocks(&mut house, A1, name, "{}", Some(&word), no_clock());
        assert!(empty_503(&reply), "{name}: {} {:?}", reply.status, reply.why);
    }
    assert!(house.disk.lock().unwrap().tries.is_empty());
    assert!(!house.inside.first(&mark(&"l".repeat(43)), no_clock()));
    assert!(!house.inside.owner_again(&mark(&"m".repeat(43)), no_clock()));
}

#[test]
fn the_eleventh_question_without_a_session_is_too_many_but_an_open_session_is_answered() {
    let owner = "o".repeat(43);
    let over = "v".repeat(43);
    let unknown = "u".repeat(43);
    let mut house = new_house(book(
        MONTH,
        vec![person("owner", true, "k", 1)],
        vec![session(&owner, "owner", "k", 0, MONTH, MONTH), session(&over, "owner", "k", 0, 0, 0)],
    ));
    for (index, name) in NAMES.iter().take(10).enumerate() {
        let reply = ask(&mut house, A1, name, "{}", None, MONTH);
        assert_ne!(reply.why, Some(No::TooMany), "{name} {index}");
    }
    for (case, word) in [("none", None), ("unknown", Some(unknown.as_str())), ("over", Some(over.as_str()))] {
        let reply = ask(&mut house, A1, "me", "{}", word, MONTH);
        assert_eq!((reply.status, reply.why), (503, Some(No::TooMany)), "{case}");
    }
    let reply = ask(&mut house, A1, "me", "{}", Some(&owner), MONTH);
    assert_eq!((reply.status, reply.why), (200, None));
}

#[test]
fn sign_out_end_and_take_key_end_their_own_lines_in_the_same_step() {
    let owner = "o".repeat(43);
    let first = "f".repeat(43);
    let second = "s".repeat(43);
    let people =
        vec![person("owner", true, "ko", 1), person("first", false, "kf", 2), person("second", false, "ks", 3)];
    let sessions = vec![
        session(&owner, "owner", "ko", 0, 1000, 1000),
        session(&first, "first", "kf", 0, 1000, 1000),
        session(&second, "second", "ks", 0, 1000, 1000),
    ];
    let mut house = new_house(book(1000, people, sessions));
    let lines = [
        open_line(&mut house, &owner, 1000),
        open_line(&mut house, &first, 1000),
        open_line(&mut house, &second, 1000),
    ];
    let flags = lines.map(|line| tie(&mut house, line));

    let reply = ask(&mut house, A1, "take-key", &body(&json!({ "person": "first", "key": "kf" })), Some(&owner), 1000);
    assert_eq!((reply.status, reply.keeps, reply.why), (200, true, None));
    assert_eq!(flags.each_ref().map(dropped).collect::<Vec<_>>(), vec![false, true, false]);
    assert!(ended(&mut house, lines[1], 1000));

    let reply = ask(&mut house, A1, "end", &body(&json!({ "session": mark(&second) })), Some(&owner), 1000);
    assert_eq!((reply.status, reply.keeps, reply.why), (200, true, None));
    assert_eq!(flags.each_ref().map(dropped).collect::<Vec<_>>(), vec![false, true, true]);
    assert!(ended(&mut house, lines[2], 1000));

    let reply = ask(&mut house, A1, "sign-out", "{}", Some(&owner), 1000);
    assert_eq!((reply.status, reply.cookie, reply.keeps), (200, Cookie::Goes, true));
    assert!(flags.iter().all(|flag| dropped(flag)));
    for line in lines {
        assert!(ended(&mut house, line, 1000));
    }
}

#[test]
fn a_session_over_by_time_at_the_door_is_401_gone_from_the_disk_and_its_line_ends() {
    let word = "o".repeat(43);
    let mut house =
        new_house(book(1000, vec![person("owner", true, "k", 1)], vec![session(&word, "owner", "k", 0, 0, 1000)]));
    let line = open_line(&mut house, &word, 1000);
    let flag = tie(&mut house, line);

    let reply = ask(&mut house, A1, "me", "{}", Some(&word), MONTH);
    assert_eq!((reply.status, reply.why), (401, Some(No::SignedOut)));
    assert!(reply.keeps);
    assert!(dropped(&flag));
    assert!(ended(&mut house, line, MONTH));

    let disk = house.disk.lock().unwrap();
    let last = parse(disk.kept.last().unwrap());
    assert!(last["sessions"].as_array().map_or(true, |sessions| sessions.is_empty()));
}

#[test]
fn first_and_owner_again_say_what_the_door_says_and_need_a_clock() {
    let mut empty = new_house(empty_book());
    assert!(empty.inside.first(&mark(&"l".repeat(43)), clocks(0)));

    let mut with_owner = new_house(book(1000, vec![person("owner", true, "k", 1)], Vec::new()));
    assert_eq!(format!("{:?}", with_owner.inside), "Inside { .. }");
    assert!(!with_owner.inside.first(&mark(&"l".repeat(43)), clocks(1000)));
    assert!(with_owner.inside.owner_again(&mark(&"m".repeat(43)), clocks(1000)));
    assert!(!with_owner.inside.first(&mark(&"n".repeat(43)), no_clock()));
    assert!(!with_owner.inside.owner_again(&mark(&"o".repeat(43)), no_clock()));
}

#[test]
fn a_use_at_the_door_goes_to_the_disk_once_a_minute_not_each_question() {
    let word = "o".repeat(43);
    let mut house =
        new_house(book(0, vec![person("owner", true, "k", 1)], vec![session(&word, "owner", "k", 0, 0, 0)]));
    for at in [0, 1000, 59_000] {
        let reply = ask(&mut house, A1, "me", "{}", Some(&word), at);
        assert_eq!((reply.status, reply.why), (200, None), "{at}");
    }
    assert!(house.disk.lock().unwrap().kept.is_empty());

    let reply = ask(&mut house, A1, "me", "{}", Some(&word), 61_000);
    assert_eq!((reply.status, reply.why), (200, None));
    {
        let disk = house.disk.lock().unwrap();
        assert_eq!(disk.kept.len(), 1);
        assert_eq!(parse(&disk.kept[0])["sessions"][0]["last_used"], json!(61_000));
    }

    let reply = ask(&mut house, A1, "me", "{}", Some(&word), 62_000);
    assert_eq!((reply.status, reply.why), (200, None));
    assert_eq!(house.disk.lock().unwrap().kept.len(), 1);
}

#[test]
fn a_disk_that_says_no_during_sign_in_hides_the_answer() {
    let mut house = new_house(empty_book());
    let mut ada = device(1);
    let link = "l".repeat(43);
    assert!(house.inside.first(&mark(&link), clocks(0)));
    bring(&mut house, A1, &mut ada, &link, Some("Ada"), 0);
    house.disk.lock().unwrap().ok = false;

    let reply = sign_in(&mut house, A1, &ada, None, 0);
    assert!(empty_503(&reply), "{} {:?}", reply.status, reply.why);
    assert!(house.disk.lock().unwrap().kept.is_empty());

    house.disk.lock().unwrap().ok = true;
    let reply = ask(&mut house, A1, "to-sign-in", "{}", None, 0);
    assert_eq!((reply.status, reply.why), (200, None));
}

#[test]
fn a_disk_that_says_no_hides_a_kept_answer_and_ends_every_line() {
    let owner = "o".repeat(43);
    let guest = "g".repeat(43);
    let mut house = new_house(book(
        1000,
        vec![person("owner", true, "ko", 1), person("guest", false, "kg", 2)],
        vec![session(&owner, "owner", "ko", 0, 1000, 1000), session(&guest, "guest", "kg", 0, 1000, 1000)],
    ));
    let lines = [open_line(&mut house, &owner, 1000), open_line(&mut house, &guest, 1000)];
    let flags = lines.map(|line| tie(&mut house, line));
    house.disk.lock().unwrap().ok = false;

    let reply = ask(&mut house, A1, "take-key", &body(&json!({ "person": "guest", "key": "kg" })), Some(&owner), 1000);
    assert!(empty_503(&reply), "{} {:?}", reply.status, reply.why);
    assert!(flags.iter().all(|flag| dropped(flag)));
    for line in lines {
        assert!(ended(&mut house, line, 1000));
    }

    house.disk.lock().unwrap().ok = true;
    let reply = ask(&mut house, A1, "me", "{}", Some(&owner), 1000);
    assert_eq!((reply.status, reply.why), (200, None));
}

#[test]
fn owner_again_sign_in_ends_every_session_and_drops_every_tied_thing() {
    let mut house = new_house(empty_book());
    let mut ada = device(1);
    let owner = first_sign_in(&mut house, &mut ada, 0);
    let mut ben = device(2);
    let guest = invite_sign_in(&mut house, &owner, &mut ben, A2, 0);

    let lines = [open_line(&mut house, &owner, 0), open_line(&mut house, &guest, 0)];
    let flags = lines.map(|line| tie(&mut house, line));

    let link = "m".repeat(43);
    assert!(house.inside.owner_again(&mark(&link), clocks(0)));
    let mut cy = device(3);
    bring(&mut house, A3, &mut cy, &link, None, 0);
    let again = session_word(sign_in(&mut house, A3, &cy, None, 0));

    assert!(flags.iter().all(|flag| dropped(flag)));
    for line in lines {
        assert!(ended(&mut house, line, 0));
    }
    {
        let disk = house.disk.lock().unwrap();
        let kept = parse(disk.kept.last().unwrap());
        let marks: Vec<&str> =
            kept["sessions"].as_array().unwrap().iter().map(|one| one["mark"].as_str().unwrap()).collect();
        let wanted = mark(&again);
        assert_eq!(marks, vec![wanted.as_str()]);
    }
    let line = open_line(&mut house, &again, 0);
    assert!(line > lines[1]);
}
