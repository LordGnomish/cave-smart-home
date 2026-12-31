//! The door, the book, both clocks and the devices of these tests. Everybody has signed in already.

pub use crate::device::{Device, ORIGIN, parse, ready};
pub use house::book_2::Book;
pub use house::door::{Chance, Cookie, Door, Knock, No, Reply};
pub use house::door_says::{invited, mark, person_id, word};
pub use house::passkey::{Key, Passkeys};
pub use house::question::Address;
pub use house::written::{Key as WrittenKey, Person, Session, Written};
pub use serde_json::{Value, json};

pub const NOW: u64 = 20_000_000_000;
pub const DAY: u64 = 86_400_000;
pub const OWNER: &str = "person-0000000000000001";
pub const OTHER: &str = "person-0000000000000002";
pub const UNKNOWN: &str = "person-ffffffffffffffff";
pub const QUESTIONS: [(&str, &str); 16] = [
    ("to-sign-in", "{}"),
    ("sign-in", "{\"ticket\":\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\",\"signed\":{}}"),
    ("sign-out", "{}"),
    ("look", "{\"link\":\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\"}"),
    ("to-bring", "{\"link\":\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\",\"name\":null}"),
    (
        "bring",
        "{\"link\":\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\",\"ticket\":\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\",\"made\":{}}",
    ),
    ("wait", "{\"link\":\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\"}"),
    ("me", "{}"),
    ("to-yes", "{}"),
    ("yes", "{\"ticket\":\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\",\"signed\":{}}"),
    ("people", "{}"),
    ("invite", "{\"person\":\"person-ffffffffffffffff\",\"name\":\"Robin\"}"),
    ("accept", "{\"person\":\"person-0000000000000002\",\"digits\":\"000000\"}"),
    ("refuse", "{\"person\":\"person-0000000000000002\"}"),
    ("take-key", "{\"person\":\"person-0000000000000002\",\"key\":\"q83v\"}"),
    ("end", "{\"session\":\"0000000000000000000000000000000000000000000000000000000000000000\"}"),
];

pub fn needs_session(name: &str) -> bool {
    matches!(name, "me" | "to-yes" | "yes" | "people" | "invite" | "accept" | "refuse" | "take-key" | "end")
}

pub fn openless(name: &str) -> (u16, Option<No>) {
    match name {
        "to-sign-in" | "sign-out" => (200, None),
        "sign-in" => (401, Some(No::NoTicket)),
        "look" | "to-bring" | "wait" => (403, Some(No::NoLink)),
        "bring" => (403, Some(No::NoTicket)),
        _ => (401, Some(No::SignedOut)),
    }
}

pub fn chance_row(number: u64) -> [u8; 32] {
    let mut row = [0; 32];
    row[..8].copy_from_slice(&number.to_be_bytes());
    row
}

pub fn chance() -> Chance {
    let mut next = 0;
    Box::new(move || {
        next += 1;
        chance_row(next)
    })
}

pub fn session_word(number: u8) -> String {
    word([number; 32])
}

pub fn device(id: &str, seed: u8, handle: [u8; 16]) -> Device {
    Device { id: id.as_bytes().to_vec(), seed: [seed; 32], handle: Some(handle.to_vec()), ..Device::default() }
}

pub fn enroll(device: &Device, handle: [u8; 16], name: &str) -> Key {
    let address = Address::new(ORIGIN).unwrap();
    let passkeys = Passkeys::new(&address).unwrap();
    let (options, state) = passkeys.to_bring(handle, name, &[]).unwrap();
    let ready = ready(device, &parse(&options));
    passkeys.brings(state, &ready.registration()).unwrap()
}

pub fn written_key(key: &Key, made: u64) -> WrittenKey {
    WrittenKey { id: key.id().to_owned(), made, passkey: key.write() }
}

pub fn person(id: &str, name: &str, handle: [u8; 16], key: &Key, owner: bool, made: u64) -> Person {
    Person { id: id.to_owned(), name: name.to_owned(), handle, owner, rooms: None, keys: vec![written_key(key, made)] }
}

pub fn session(word: &str, person: &str, key: &str, began: u64, used: u64) -> Session {
    Session { mark: mark(word), person: person.to_owned(), key: key.to_owned(), began, last_used: used, last_yes: used }
}

pub fn session_ref<'a>(written: &'a Written, word: &str) -> &'a Session {
    let mark = mark(word);
    written.sessions.iter().find(|session| session.mark == mark).unwrap()
}

pub fn session_mut<'a>(written: &'a mut Written, word: &str) -> &'a mut Session {
    let mark = mark(word);
    written.sessions.iter_mut().find(|session| session.mark == mark).unwrap()
}

pub fn without_last_used(mut written: Written) -> Written {
    for session in &mut written.sessions {
        session.last_used = 0;
    }
    written
}

pub fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap()
}
pub fn invite_body(person: Option<&str>) -> String {
    json!({"person": person, "name": "Robin"}).to_string()
}
pub fn look_body(link: &str) -> String {
    json!({"link": link}).to_string()
}
pub fn yes_body(ticket: &str, signed: &str) -> String {
    format!("{{\"ticket\":{},\"signed\":{}}}", quoted(ticket), signed)
}
pub fn person_at(number: u8) -> String {
    format!("person-{number:016x}")
}

pub struct Rig {
    pub door: Door,
    pub book: Book,
    pub initial: Written,
    pub clock: u64,
    pub stopwatch: u64,
    pub main: String,
    pub other: String,
    pub extra: String,
    pub devices: Vec<Device>,
}

impl Rig {
    pub fn new() -> Self {
        let owner_device = device("owner-key", 11, [1; 16]);
        let other_device = device("other-key", 12, [2; 16]);
        let owner_key = enroll(&owner_device, [1; 16], "Alex");
        let other_key = enroll(&other_device, [2; 16], "Robin");
        let main = session_word(51);
        let other = session_word(52);
        let extra = session_word(53);
        let written = Written {
            latest: NOW,
            new_owner_key: None,
            people: vec![
                person(OWNER, "Alex", [1; 16], &owner_key, true, NOW - 86_400_000),
                person(OTHER, "Robin", [2; 16], &other_key, false, NOW - 60_000),
            ],
            sessions: vec![
                session(&main, OWNER, owner_key.id(), NOW - 86_300_000, NOW - 1_000),
                session(&other, OTHER, other_key.id(), NOW - 50_000, NOW - 20_000),
                session(&extra, OWNER, owner_key.id(), NOW - 30_000, NOW - 10_000),
            ],
        };
        let mut book = Book::new(written.clone());
        let _ = book.time(Some(NOW));
        let address = Address::new(ORIGIN).unwrap();
        let door = Door::new(&address, chance()).unwrap();
        Self {
            door,
            book,
            initial: written,
            clock: NOW,
            stopwatch: NOW,
            main,
            other,
            extra,
            devices: vec![owner_device, other_device],
        }
    }

    /// Every book in these tests is one that the house would read.
    pub fn edit(&mut self, change: impl FnOnce(&mut Written)) {
        let mut written = self.book.written().clone();
        change(&mut written);
        Written::read(&written.write()).expect("a right book");
        self.book = Book::new(written);
        let _ = self.book.time(Some(self.clock));
    }

    pub fn restore(&mut self) {
        self.book = Book::new(self.initial.clone());
        let _ = self.book.time(Some(self.clock));
    }

    pub fn set_main_yes(&mut self, age: u64) {
        let main = self.main.clone();
        self.set_yes(&main, age);
    }

    pub fn set_yes(&mut self, word: &str, age: u64) {
        let now = self.clock;
        self.edit(|written| {
            let session = session_mut(written, word);
            session.last_yes = now - age;
            session.last_used = session.last_used.max(session.last_yes);
        });
    }

    pub fn expire_main(&mut self) {
        let main = self.main.clone();
        let now = self.clock;
        self.edit(|written| {
            written.people[0].keys[0].made = 0;
            let session = session_mut(written, &main);
            (session.began, session.last_yes, session.last_used) = (0, 0, now - 31 * DAY);
        });
    }

    pub fn add_key(&mut self, person_index: usize, tag: u8) -> (String, Device) {
        let handle = self.book.written().people[person_index].handle;
        let name = self.book.written().people[person_index].name.clone();
        let device = device(&format!("extra-{person_index}-{tag}"), tag.wrapping_add(30), handle);
        let key = enroll(&device, handle, &name);
        let id = key.id().to_owned();
        let made = self.clock - DAY;
        self.edit(|written| written.people[person_index].keys.push(written_key(&key, made)));
        (id, device)
    }

    pub fn add_person(&mut self, number: u8) {
        let device = device(&format!("person-{number}"), number.wrapping_add(60), [number; 16]);
        let key = enroll(&device, [number; 16], "Robin");
        let id = person_at(number);
        let made = self.clock;
        self.edit(|written| written.people.push(person(&id, "Robin", [number; 16], &key, false, made)));
    }

    pub fn ask(&mut self, case: &str, name: &str, body: &str, session: Option<&str>, from_us: bool) -> Reply {
        let _ = self.book.time(Some(self.clock));
        let before = self.book.written().clone();
        let reply = self.door.knocks(
            &mut self.book,
            Knock { name, body: body.as_bytes(), address: "192.0.2.1", session, from_us },
            self.stopwatch,
        );
        let changed = without_last_used(before) != without_last_used(self.book.written().clone());
        assert!(reply.keeps == changed, "{case}: keeps must describe a book change other than last_used");
        assert!(reply.why.is_some() == (reply.status != 200), "{case}: why and status disagree");
        if reply.status != 200 {
            assert!(reply.body.is_empty(), "{case}: a no has a body");
            assert!(reply.cookie == Cookie::Stays, "{case}: a no changed the cookie");
        }
        reply
    }

    pub fn expect(
        &mut self,
        case: &str,
        name: &str,
        body: &str,
        session: Option<&str>,
        from_us: bool,
        expected: (u16, Option<No>),
    ) -> Reply {
        let reply = self.ask(case, name, body, session, from_us);
        assert_eq!(reply.status, expected.0, "{case}: status for {name}");
        assert_eq!(reply.why, expected.1, "{case}: reason for {name}");
        reply
    }

    pub fn no(&mut self, case: &str, name: &str, body: &str, session: Option<&str>, expected: (u16, No)) -> Reply {
        self.expect(case, name, body, session, true, (expected.0, Some(expected.1)))
    }

    pub fn ok(&mut self, case: &str, name: &str, body: &str, session: Option<&str>) -> Reply {
        let reply = self.expect(case, name, body, session, true, (200, None));
        assert!(reply.cookie == Cookie::Stays, "{case}: unexpected cookie change");
        reply
    }
}

pub fn yes_parts(rig: &mut Rig, session: &str) -> (String, Value) {
    let reply = rig.ok("to-yes options", "to-yes", "{}", Some(session));
    let answer = parse(&reply.body);
    (answer["ticket"].as_str().unwrap().to_owned(), answer["options"].clone())
}

pub fn authentication(rig: &mut Rig, session: &str, device: &Device) -> (String, String) {
    let (ticket, options) = yes_parts(rig, session);
    let signed = ready(device, &options).authentication();
    (ticket, signed)
}

pub fn do_yes(rig: &mut Rig, session: &str, device: &Device) -> Reply {
    let (ticket, signed) = authentication(rig, session, device);
    rig.ok("accepted yes", "yes", &yes_body(&ticket, &signed), Some(session))
}

pub fn refused_yes(rig: &mut Rig, authentication_session: &str, asking_session: &str, device: &Device, expected: No) {
    let (ticket, signed) = authentication(rig, authentication_session, device);
    rig.no("refused yes", "yes", &yes_body(&ticket, &signed), Some(asking_session), (403, expected));
}

pub fn invited_link(rig: &mut Rig, person: &str) -> String {
    let main = rig.main.clone();
    let reply = rig.ok("invite", "invite", &invite_body(Some(person)), Some(&main));
    parse(&reply.body)["link"].as_str().unwrap().to_owned()
}

pub fn bring_waiting(rig: &mut Rig, link: &str, tag: u8) -> String {
    let body = json!({"link": link, "name": null}).to_string();
    let reply = rig.ok("to-bring setup", "to-bring", &body, None);
    let answer = parse(&reply.body);
    let ticket = answer["ticket"].as_str().unwrap();
    let device = device(&format!("link-key-{tag}"), tag.wrapping_add(90), [2; 16]);
    let made = ready(&device, &answer["options"]).registration();
    let body = format!("{{\"link\":{},\"ticket\":{},\"made\":{}}}", quoted(link), quoted(ticket), made);
    let reply = rig.ok("bring setup", "bring", &body, None);
    parse(&reply.body)["digits"].as_str().unwrap().to_owned()
}

pub fn waiting_link(rig: &mut Rig, tag: u8) -> (String, String) {
    let link = invited_link(rig, OTHER);
    let digits = bring_waiting(rig, &link, tag);
    (link, digits)
}

pub fn expected_people(rig: &Rig, main_here: bool, waits: Option<(&str, bool)>) -> String {
    let owner_key = &rig.book.written().people[0].keys[0].id;
    let other_key = &rig.book.written().people[1].keys[0].id;
    let main = mark(&rig.main);
    let other = mark(&rig.other);
    let extra = mark(&rig.extra);
    let waits = waits.map_or_else(
        || "null".to_owned(),
        |(digits, accepted)| format!("{{\"digits\":\"{digits}\",\"accepted\":{accepted}}}"),
    );
    let (main_mark_here, extra_here, extra_used) = (main_here, !main_here, if main_here { 10 } else { 0 });
    format!(
        concat!(
            "{{\"people\":[{{\"person\":\"",
            "person-0000000000000001",
            "\",\"name\":\"Alex\",\"owner\":true,\"waits\":null,",
            "\"keys\":[{{\"key\":\"{}\",\"made\":86400,\"syncs\":false}}],\"sessions\":[",
            "{{\"session\":\"{}\",\"key\":\"{}\",\"began\":86300,\"used\":0,\"here\":{}}},",
            "{{\"session\":\"{}\",\"key\":\"{}\",\"began\":30,\"used\":{},\"here\":{}}}]}},",
            "{{\"person\":\"",
            "person-0000000000000002",
            "\",\"name\":\"Robin\",\"owner\":false,\"waits\":{},",
            "\"keys\":[{{\"key\":\"{}\",\"made\":60,\"syncs\":false}}],\"sessions\":[",
            "{{\"session\":\"{}\",\"key\":\"{}\",\"began\":50,\"used\":20,\"here\":false}}]}}]}}"
        ),
        owner_key,
        main,
        owner_key,
        main_mark_here,
        extra,
        owner_key,
        extra_used,
        extra_here,
        waits,
        other_key,
        other,
        other_key
    )
}
