//! The door, the book, both clocks and the devices of these tests.

pub use crate::device::{Device, parse, ready};
pub use house::book_2::Book;
pub use house::door::{Chance, Cookie, Door, Knock, No, Reply};
pub use house::door_says;
pub use house::passkey::Key;
pub use house::question::Address;
pub use house::written::{Person, Written};
pub use serde_json::{Value, json};

pub const START: u64 = 1_000_000;
pub const ASKER: &str = "192.0.2.1";
pub const OTHER: &str = "192.0.2.2";
pub const THIRD: &str = "192.0.2.3";

pub fn make_device(seed: u8, id: &str) -> Device {
    Device { seed: [seed; 32], id: id.as_bytes().to_vec(), ..Device::default() }
}

pub fn machine_word() -> String {
    door_says::word([250; 32])
}

pub fn person<'a>(book: &'a Book, id: &str) -> &'a Person {
    book.written().people.iter().find(|person| person.id == id).unwrap()
}

pub fn unchanged(lab: &Lab, before: &Written, case: &str) {
    assert!(lab.book.written() == before, "{case}: the book changed");
}

pub fn check(
    reply: &Reply,
    case: &str,
    status: u16,
    body: Option<&str>,
    cookie: &Cookie,
    keeps: bool,
    why: Option<No>,
) {
    assert_eq!(reply.status, status, "{case}: status");
    if let Some(expected) = body {
        assert_eq!(reply.body.as_str(), expected, "{case}: body");
    }
    assert!(&reply.cookie == cookie, "{case}: cookie");
    assert_eq!(reply.keeps, keeps, "{case}: keeps");
    assert_eq!(reply.why, why, "{case}: why");
    assert_eq!(reply.why.is_some(), status != 200, "{case}: reason and status disagree");
}

pub fn no_shape(reply: &Reply, case: &str, status: u16) {
    assert_eq!(reply.status, status, "{case}: status");
    assert_eq!(reply.body, "", "{case}: a no has a body");
    assert!(reply.cookie == Cookie::Stays, "{case}: a no changed the cookie");
    assert!(!reply.keeps, "{case}: a no asked to keep the book");
    assert!(reply.why.is_some(), "{case}: a no has no reason");
}

pub fn began(reply: &Reply, case: &str) -> String {
    let word = match &reply.cookie {
        Cookie::Is(word) => word.clone(),
        _ => panic!("{case}: no session cookie"),
    };
    check(reply, case, 200, Some("{}"), &Cookie::Is(word.clone()), true, None);
    word
}

pub struct Offer {
    pub ticket: String,
    pub options: Value,
    pub device: Device,
}

pub struct Pending {
    pub person: String,
    pub link: String,
    pub device: Device,
    pub key: String,
    pub digits: String,
}

pub struct Lab {
    pub door: Door,
    pub book: Book,
    pub stopwatch: u64,
    pub clock: u64,
}

impl Lab {
    pub fn new() -> Self {
        let mut counter = 0_u64;
        let chance: Chance = Box::new(move || {
            counter += 1;
            let mut bytes = [0; 32];
            bytes[..8].copy_from_slice(&counter.to_be_bytes());
            bytes
        });
        let address = Address::new(crate::device::ORIGIN).unwrap();
        let written = Written { latest: 0, new_owner_key: None, people: vec![], sessions: vec![] };
        let mut book = Book::new(written);
        book.time(Some(START)).unwrap();
        Self { door: Door::new(&address, chance).unwrap(), book, stopwatch: START, clock: START }
    }

    pub fn advance(&mut self, milliseconds: u64) {
        self.stopwatch += milliseconds;
        self.clock += milliseconds;
        self.book.time(Some(self.clock)).unwrap();
    }

    pub fn ask_at(&mut self, name: &str, body: &str, session: Option<&str>, from_us: bool, address: &str) -> Reply {
        self.book.time(Some(self.clock)).unwrap();
        let knock = Knock { name, body: body.as_bytes(), address, session, from_us };
        self.door.knocks(&mut self.book, knock, self.stopwatch)
    }

    pub fn ok(&mut self, case: &str, name: &str, body: &str, session: Option<&str>) -> String {
        let reply = self.ask_at(name, body, session, true, ASKER);
        check(&reply, case, 200, None, &Cookie::Stays, false, None);
        reply.body
    }

    pub fn ok_empty(&mut self, case: &str, name: &str, body: &str, session: Option<&str>) {
        let text = self.ok(case, name, body, session);
        assert_eq!(text, "{}", "{case}: body");
    }

    pub fn no(&mut self, case: &str, name: &str, body: &str, session: Option<&str>, status: u16, why: No) {
        let reply = self.ask_at(name, body, session, true, ASKER);
        check(&reply, case, status, Some(""), &Cookie::Stays, false, Some(why));
    }

    pub fn offer(&mut self, link: &str, name: Option<&str>, base: &Device) -> Offer {
        let body = json!({ "link": link, "name": name }).to_string();
        let value = parse(&self.ok("to-bring", "to-bring", &body, None));
        let ticket = value["ticket"].as_str().unwrap().to_owned();
        let options = value["options"].clone();
        let mut fresh = base.clone();
        fresh.challenge.clear();
        let mut device = ready(&fresh, &options);
        device.handle = Some(crate::device::decode(options["user"]["id"].as_str().unwrap()));
        Offer { ticket, options, device }
    }

    pub fn try_bring(&mut self, link: &str, ticket: &str, device: &Device) -> Reply {
        let made = parse(&device.registration());
        let body = json!({ "link": link, "ticket": ticket, "made": made }).to_string();
        self.ask_at("bring", &body, None, true, ASKER)
    }

    pub fn bring(&mut self, link: &str, offer: &Offer) -> Value {
        let reply = self.try_bring(link, &offer.ticket, &offer.device);
        check(&reply, "bring", 200, None, &Cookie::Stays, false, None);
        parse(&reply.body)
    }

    pub fn wait(&mut self, link: &str) -> Value {
        let body = json!({ "link": link }).to_string();
        parse(&self.ok("wait", "wait", &body, None))
    }

    pub fn sign_ticket(&mut self, address: &str) -> (String, Value) {
        let reply = self.ask_at("to-sign-in", "{}", None, true, address);
        check(&reply, "to-sign-in", 200, None, &Cookie::Stays, false, None);
        let value = parse(&reply.body);
        (value["ticket"].as_str().unwrap().to_owned(), value["options"].clone())
    }

    pub fn signed(device: &mut Device, options: &Value) -> String {
        device.count += 1;
        device.challenge = options["challenge"].as_str().unwrap().to_owned();
        device.authentication()
    }

    pub fn attempt(&mut self, ticket: &str, signed: &str, before: Option<&str>, address: &str) -> Reply {
        let body = json!({ "ticket": ticket, "signed": parse(signed) }).to_string();
        self.ask_at("sign-in", &body, before, true, address)
    }

    pub fn begin(&mut self, device: &mut Device, before: Option<&str>) -> String {
        let (ticket, options) = self.sign_ticket(ASKER);
        let signed = Self::signed(device, &options);
        began(&self.attempt(&ticket, &signed, before, ASKER), "sign-in")
    }

    pub fn try_begin(&mut self, device: &mut Device) -> Reply {
        let (ticket, options) = self.sign_ticket(ASKER);
        let signed = Self::signed(device, &options);
        self.attempt(&ticket, &signed, None, ASKER)
    }

    pub fn invite(&mut self, session: &str, person: Option<&str>, name: &str) -> (String, String) {
        let body = json!({ "person": person, "name": name }).to_string();
        let value = parse(&self.ok("invite", "invite", &body, Some(session)));
        (value["person"].as_str().unwrap().to_owned(), value["link"].as_str().unwrap().to_owned())
    }

    pub fn invited_key(&mut self, session: &str, name: &str, seed: u8, key: &str) -> Pending {
        let (person, link) = self.invite(session, None, name);
        let offer = self.offer(&link, None, &make_device(seed, key));
        let brought = self.bring(&link, &offer);
        let digits = brought["digits"].as_str().unwrap().to_owned();
        let key = crate::device::b64(&offer.device.id);
        Pending { person, link, device: offer.device, key, digits }
    }

    pub fn accept(&mut self, session: &str, pending: &Pending) {
        let body = json!({ "person": pending.person, "digits": pending.digits }).to_string();
        self.ok_empty("accept", "accept", &body, Some(session));
    }

    pub fn bad_bring(&mut self, link: &str, base: &Device, case: &str) {
        let mut offer = self.offer(link, None, base);
        offer.device.origin = "https://wrong.example".to_owned();
        let reply = self.try_bring(link, &offer.ticket, &offer.device);
        no_shape(&reply, case, 403);
        assert!(matches!(reply.why, Some(No::Passkey(_))), "{case}: reason");
    }
}

pub struct Owner {
    pub lab: Lab,
    pub device: Device,
    pub session: String,
}

pub fn owner() -> Owner {
    let mut lab = Lab::new();
    let link = machine_word();
    let mark = door_says::mark(&link);
    assert!(lab.door.first(&lab.book, &mark, lab.stopwatch), "first was refused");
    let look = parse(&lab.ok("first look", "look", &json!({ "link": link }).to_string(), None));
    assert!(look["name"].is_null(), "the first link already has a name");
    let offer = lab.offer(&link, Some("Owner"), &make_device(7, "owner-key"));
    assert!(lab.bring(&link, &offer)["digits"].is_null(), "machine link has digits");
    assert_eq!(lab.wait(&link)["accepted"], true, "the first key was not accepted");
    let mut device = offer.device;
    let session = lab.begin(&mut device, None);
    Owner { lab, device, session }
}

pub fn add_person(owner: &mut Owner, name: &str, seed: u8, key: &str) -> Pending {
    let mut pending = owner.lab.invited_key(&owner.session, name, seed, key);
    owner.lab.accept(&owner.session, &pending);
    owner.lab.begin(&mut pending.device, None);
    pending
}
