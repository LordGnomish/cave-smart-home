//! The door of a home. Somebody signs in, brings a new device, or is the owner and lets people in and out. This module
//! puts the parts for that together and answers each of the sixteen questions. It has no network, no file, no clock and
//! no log. Chance and moments are handed in. Only the library for passkeys takes its own chance from the system.

use crate::asks::{self, Asks};
use crate::book_2::{Book, Found, MOST_KEYS, MOST_PEOPLE, New, Signed, Took};
use crate::door_says::{self as says, NOTHING, mark};
use crate::heard::Moment;
use crate::link::{Brought, Links, Whom};
use crate::measure::Measure;
use crate::passkey::{Handle, Key, Passkeys, ToBring, ToSignIn, ToYes, Why};
use crate::question::Address;
use crate::ticket::{For, Tickets};
use crate::written::{Person, Session};
use decisions::answer::{Decision, Question, Right};
use std::collections::BTreeSet;
use std::{array, fmt};

/// 32 new bytes of chance each time.
pub type Chance = Box<dyn FnMut() -> [u8; 32] + Send>;

/// One question: the last part of its address, its whole body, the address of whoever asks, the word of the session in
/// the cookie of his browser, and whether it comes from our own page.
pub struct Knock<'a> {
    pub name: &'a str,
    pub body: &'a [u8],
    pub address: &'a str,
    pub session: Option<&'a str>,
    pub from_us: bool,
}

/// What becomes of the cookie with the word of the session.
#[derive(Clone, PartialEq, Eq)]
pub enum Cookie {
    Stays,
    Is(String),
    Goes,
}

impl fmt::Debug for Cookie {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Cookie::Stays => "Stays",
            Cookie::Is(_) => "Is(..)",
            Cookie::Goes => "Goes",
        })
    }
}

pub struct Reply {
    pub status: u16,
    pub body: String,
    pub cookie: Cookie,
    /// The book has changed, so it has to be on the disk before anybody hears this answer.
    pub keeps: bool,
    /// For the log of the house. It never goes out. It is there when the status is not 200, and only then.
    pub why: Option<No>,
}

impl Reply {
    fn with(body: impl Into<String>) -> Reply {
        Reply { status: 200, body: body.into(), cookie: Cookie::Stays, keeps: false, why: None }
    }
}

/// Why it was a no.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum No {
    Form,
    NotFromUs,
    SignedOut,
    NotTheOwner,
    NoTicket,
    NoLink,
    NoPerson,
    NoKey,
    TooMany,
    LastKey,
    Passkey(Why),
}

impl No {
    /// Nobody knows yet who it is that signs in. So he gets a 401 where all others get a 403.
    fn reply(self, signs_in: bool) -> Reply {
        let status = match self {
            No::Form => 400,
            No::SignedOut => 401,
            No::NoTicket | No::NoLink | No::NoKey | No::Passkey(_) if signs_in => 401,
            No::TooMany => 503,
            _ => 403,
        };
        Reply { status, why: Some(self), ..Reply::with("") }
    }
}

type Answer = Result<Reply, No>;

/// What is remembered with a ticket. With a new key goes its handle, and the name that the very first person has said.
enum Waiting {
    SignIn(ToSignIn),
    Yes(ToYes),
    Key(ToBring, Handle, Option<String>),
}

/// The tickets, the links, and how often somebody has knocked. After a new start of the program all of it is gone.
pub struct Door {
    passkeys: Passkeys,
    chance: Chance,
    measure: Measure,
    tickets: Tickets<Waiting>,
    links: Links<(Handle, Key)>,
    /// The marks of the sessions that have asked for a link.
    have_invited: BTreeSet<String>,
}

impl fmt::Debug for Door {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Door { .. }")
    }
}

impl Door {
    pub fn new(address: &Address, chance: Chance) -> Result<Door, Why> {
        let passkeys = Passkeys::new(address)?;
        let (measure, tickets, links) = (Measure::new(), Tickets::new(), Links::new());
        Ok(Door { passkeys, chance, measure, tickets, links, have_invited: BTreeSet::new() })
    }

    /// Whether one more question from this address may be answered. The program asks it when there is no open session.
    pub fn lets(&mut self, address: &str, now: Moment) -> bool {
        self.measure.lets(address, now)
    }

    /// The link for the very first person, made at the machine itself. `link` is its mark. Every other link ends.
    pub fn first(&mut self, book: &Book, link: &str, now: Moment) -> bool {
        book.written().people.is_empty() && self.links.makes_at_the_machine(link, Whom::First, None, now).is_ok()
    }

    /// The same for the owner, when he has lost every key.
    pub fn owner_again(&mut self, book: &Book, link: &str, now: Moment) -> bool {
        let Some(owner) = book.written().people.iter().find(|person| person.owner) else { return false };
        self.links.makes_at_the_machine(link, Whom::Owner(owner.id.clone()), Some(&owner.name), now).is_ok()
    }

    /// One question. The program has looked at the clock of the book right before.
    pub fn knocks(&mut self, book: &mut Book, knock: Knock<'_>, now: Moment) -> Reply {
        let here = knock.session.map(mark);
        let found = book.finds(here.as_deref(), knock.from_us);
        let was_over = book.writes_down(&found);
        // A link dies with the session that has asked for it, however that one has ended.
        for session in self.have_invited.extract_if(.., |session| !is_open_for_the_owner(book, session)) {
            self.links.session_ended(&session);
        }
        let said = self.answer(book, &knock, here.as_deref(), &found, now);
        let reply = said.unwrap_or_else(|no| no.reply(knock.name == "sign-in"));
        Reply { keeps: reply.keeps || was_over, ..reply }
    }

    /// The first no ends it. Four of them stand here: the form, where it comes from, the session (`session?`), and the
    /// owner (`owner?`). All others come after them, in the function of the question.
    fn answer(&mut self, book: &mut Book, knock: &Knock<'_>, here: Option<&str>, found: &Found, now: Moment) -> Answer {
        let asks = asks::read(knock.name, knock.body).ok_or(No::Form)?;
        if !knock.from_us {
            return Err(No::NotFromUs);
        }
        let session = book.session_of(found).cloned().ok_or(No::SignedOut);
        // Whoever has not said yes in the last five minutes is not the owner here.
        let is_owner = book.may_answer(found, Some(Question::Room(Right::OnlyForTheOwner))) == Decision::Answer;
        let owner = session.clone().and_then(|session| if is_owner { Ok(session) } else { Err(No::NotTheOwner) });
        match asks {
            Asks::ToSignIn => self.wants_to_sign_in(knock.address, now),
            Asks::SignIn { ticket, signed } => self.sign_in(book, &ticket, &signed, here, now),
            Asks::SignOut => Door::sign_out(book, here),
            Asks::Look { link } => self.look(&mark(&link), now),
            Asks::ToBring { link, name } => self.wants_to_bring(book, mark(&link), name, now),
            Asks::Bring { link, ticket, made } => self.bring(book, &mark(&link), &ticket, &made, now),
            Asks::Wait { link } => self.wait(&mark(&link), now),
            Asks::Me => Door::me(book, &session?),
            Asks::ToYes => self.wants_to_say_yes(book, &session?, now),
            Asks::Yes { ticket, signed } => self.yes(book, &session?, &ticket, &signed, now),
            Asks::People => self.people(book, &owner?, now),
            Asks::Invite { person, name } => self.invite(book, &owner?, person, &name, now),
            Asks::Accept { person, digits } => self.accept(&owner?, &person, &digits, now),
            Asks::Refuse { person } => self.refuse(&owner?, &person),
            Asks::TakeKey { person, key } => owner.and_then(|_| Door::take_key(book, &person, &key)),
            Asks::End { session } => owner.and_then(|_| Door::end(book, &session)),
        }
    }

    fn wants_to_sign_in(&mut self, address: &str, now: Moment) -> Answer {
        let (options, state) = self.passkeys.to_sign_in().map_err(No::Passkey)?;
        self.gives_ticket(For::SignIn { address: address.to_owned() }, Waiting::SignIn(state), &options, now)
    }

    fn sign_in(&mut self, book: &mut Book, ticket: &str, signed: &str, before: Option<&str>, now: Moment) -> Answer {
        let Some(Waiting::SignIn(state)) = self.tickets.signs_in(ticket, now) else { return Err(No::NoTicket) };
        let (handle, id) = self.passkeys.who(signed).map_err(No::Passkey)?;
        let word = says::word(self.new_bytes());
        let new_mark = mark(&word);
        if let Some((person, key)) = book.who(&handle, &id) {
            let (person, key) = (person.id.clone(), Key::read(&key.passkey).ok_or(No::NoKey)?);
            let key = self.passkeys.signs_in(state, signed, handle, &key).map_err(No::Passkey)?;
            if !book.begins(Signed { mark: &new_mark, person: &person, key: &id, passkey: &key.write() }, before) {
                return Err(No::NoKey);
            }
        } else {
            // Or a link holds this key, and it signs for the first time.
            let (handle, key) = self.links.thing(&id, now).ok_or(No::NoKey)?;
            let key = self.passkeys.signs_in(state, signed, *handle, key).map_err(No::Passkey)?;
            self.gets_in(book, &key, &new_mark, before, now)?;
        }
        Ok(Reply { cookie: Cookie::Is(word), keeps: true, ..Reply::with(NOTHING) })
    }

    fn sign_out(book: &mut Book, here: Option<&str>) -> Answer {
        let keeps = here.is_some_and(|here| book.ends(here));
        Ok(Reply { cookie: Cookie::Goes, keeps, ..Reply::with(NOTHING) })
    }

    fn look(&self, link: &str, now: Moment) -> Answer {
        let open = self.links.looks(link, now).ok_or(No::NoLink)?;
        Ok(Reply::with(says::look(open.name.as_deref())))
    }

    fn wants_to_bring(&mut self, book: &Book, link: String, name: Option<String>, now: Moment) -> Answer {
        let open = self.links.looks(&link, now).ok_or(No::NoLink)?;
        // The link has the name or the question has it, and never both.
        let his_name = open.name.xor(name.clone()).ok_or(No::Form)?;
        let person = match &open.whom {
            Whom::First | Whom::New(_) => None,
            Whom::Owner(id) | Whom::Person(id) => Some(book.find_person(id).ok_or(No::NoLink)?),
        };
        let handle = person.map_or_else(|| self.new_bytes(), |person| person.handle);
        let keys = person.map(keys_of).unwrap_or_default();
        let (options, state) = self.passkeys.to_bring(handle, &his_name, &keys).map_err(No::Passkey)?;
        self.gives_ticket(For::Key { link }, Waiting::Key(state, handle, name), &options, now)
    }

    fn bring(&mut self, book: &Book, link: &str, ticket: &str, made: &str, now: Moment) -> Answer {
        let Some(Waiting::Key(state, handle, name)) = self.tickets.brings(ticket, link, now) else {
            return Err(No::NoTicket);
        };
        let whom = self.links.looks(link, now).ok_or(No::NoLink)?.whom;
        let said = self.passkeys.brings(state, made).and_then(|key| {
            let id = key.id().to_owned();
            let digits = self.digits(link, &whom, &id, now);
            let is_in_the_book = book.written().people.iter().flat_map(|person| &person.keys).any(|key| key.id == id);
            // `links` says no when another link holds this key.
            let is_known = is_in_the_book
                || self.links.brings(link, &id, (handle, key), name.as_deref(), digits.as_deref(), now).is_err();
            if is_known { Err(Why::KnownAlready) } else { Ok(says::brought(digits.as_deref())) }
        });
        said.map(Reply::with).map_err(|why| {
            self.links.went_wrong(link, now);
            No::Passkey(why)
        })
    }

    fn wait(&self, link: &str, now: Moment) -> Answer {
        let waits = self.links.waits(link, now).ok_or(No::NoLink)?;
        Ok(Reply::with(says::waits(&waits)))
    }

    fn me(book: &Book, session: &Session) -> Answer {
        let person = book.find_person(&session.person).ok_or(No::SignedOut)?;
        Ok(Reply::with(says::me(person, session, book.written().new_owner_key, book.latest())))
    }

    fn wants_to_say_yes(&mut self, book: &Book, session: &Session, now: Moment) -> Answer {
        let person = book.find_person(&session.person).ok_or(No::SignedOut)?;
        let (options, state) = self.passkeys.to_yes(&keys_of(person)).map_err(No::Passkey)?;
        self.gives_ticket(For::Yes { session: session.mark.clone() }, Waiting::Yes(state), &options, now)
    }

    fn yes(&mut self, book: &mut Book, session: &Session, ticket: &str, signed: &str, now: Moment) -> Answer {
        let Some(Waiting::Yes(state)) = self.tickets.says_yes(ticket, &session.mark, now) else {
            return Err(No::NoTicket);
        };
        let (handle, id) = self.passkeys.who(signed).map_err(No::Passkey)?;
        let his = book.who(&handle, &id).filter(|(person, _)| person.id == session.person);
        let key = his.and_then(|(_, key)| Key::read(&key.passkey)).ok_or(No::NoKey)?;
        let key = self.passkeys.says_yes(state, signed, handle, &key).map_err(No::Passkey)?;
        let found = book.finds(Some(&session.mark), true);
        let is_written = book.said_yes(&found, &id, &key.write());
        if is_written { Ok(Reply { keeps: true, ..Reply::with(NOTHING) }) } else { Err(No::NoKey) }
    }

    fn people(&self, book: &Book, owner: &Session, now: Moment) -> Answer {
        let asked = self.links.asked_by(&owner.mark, now);
        let syncs = |passkey: &str| Key::read(passkey).is_some_and(|key| key.syncs());
        let (people, open) = (&book.written().people, book.open_sessions());
        Ok(Reply::with(says::people(people, &open, &asked, &owner.mark, book.latest(), &syncs)))
    }

    fn invite(&mut self, book: &Book, owner: &Session, person: Option<String>, name: &str, now: Moment) -> Answer {
        let has_room = match &person {
            Some(id) => book.find_person(id).ok_or(No::NoPerson)?.keys.len() < MOST_KEYS,
            None => book.written().people.len() < MOST_PEOPLE,
        };
        let id = person.clone().unwrap_or_else(|| says::person_id(self.new_bytes()));
        let whom = if person.is_some() { Whom::Person(id.clone()) } else { Whom::New(id.clone()) };
        let link = says::word(self.new_bytes());
        if !has_room || self.links.makes(&mark(&link), whom, name, &owner.mark, now).is_err() {
            return Err(No::TooMany);
        }
        self.have_invited.insert(owner.mark.clone());
        Ok(Reply::with(says::invited(&id, &link)))
    }

    fn accept(&mut self, owner: &Session, person: &str, digits: &str, now: Moment) -> Answer {
        self.links.accepts(&owner.mark, person, digits, now).map_err(|_| No::NoLink)?;
        Ok(Reply::with(NOTHING))
    }

    fn refuse(&mut self, owner: &Session, person: &str) -> Answer {
        self.links.refuses(&owner.mark, person);
        Ok(Reply::with(NOTHING))
    }

    fn take_key(book: &mut Book, person: &str, key: &str) -> Answer {
        // It says nothing while no moment counts. But then no session is open.
        match book.takes_key(person, key).ok_or(No::SignedOut)? {
            Took::Taken => Ok(Reply { keeps: true, ..Reply::with(NOTHING) }),
            Took::NotThere => Ok(Reply::with(NOTHING)),
            Took::LastOfTheOwner => Err(No::LastKey),
        }
    }

    fn end(book: &mut Book, session: &str) -> Answer {
        Ok(Reply { keeps: book.ends(session), ..Reply::with(NOTHING) })
    }

    fn gives_ticket(&mut self, what: For, waiting: Waiting, options: &str, now: Moment) -> Answer {
        let ticket = says::word(self.new_bytes());
        let is_made = self.tickets.makes(&ticket, what, waiting, now);
        if is_made { Ok(Reply::with(says::ticket(&ticket, options))) } else { Err(No::TooMany) }
    }

    /// The digits for both screens. A link from the machine has none.
    fn digits(&self, link: &str, whom: &Whom, key: &str, now: Moment) -> Option<String> {
        let (Whom::Person(person) | Whom::New(person)) = whom else { return None };
        // A person has one link at most. So whoever has asked for this person has asked for this link.
        let has_asked = |session: &&String| self.links.asked_by(session, now).iter().any(|asked| asked.whom == *whom);
        let session = self.have_invited.iter().find(has_asked)?;
        Some(says::digits(link, person, session, key))
    }

    /// The first signature with the key of a link. The key comes into the book, and its person is signed in. When one
    /// of the two goes wrong, nothing of it stays in the book. The link is gone in any case.
    fn gets_in(&mut self, book: &mut Book, key: &Key, mark: &str, before: Option<&str>, now: Moment) -> Result<(), No> {
        let Brought { whom, name, thing: (handle, _), session } = self.links.counts(key.id(), now).ok_or(No::NoLink)?;
        // `knocks` has asked this already. It is asked again, because a new key comes into the home here.
        if session.is_some_and(|session| !is_open_for_the_owner(book, &session)) {
            return Err(No::NoLink);
        }
        let old = book.written().clone();
        let person = match &whom {
            Whom::First => says::person_id(self.new_bytes()),
            Whom::Owner(id) | Whom::Person(id) | Whom::New(id) => id.clone(),
        };
        let passkey = &key.write();
        let new = New { person: &person, name: name.as_deref(), handle, key: key.id(), passkey };
        let counts = match whom {
            Whom::First => old.people.is_empty() && book.adds(new),
            Whom::Owner(_) => book.owner_again(new),
            Whom::Person(_) | Whom::New(_) => book.adds(new),
        };
        let is_signed_in = counts && book.begins(Signed { mark, person: &person, key: key.id(), passkey }, before);
        if counts && !is_signed_in {
            *book = Book::new(old);
        }
        if is_signed_in { Ok(()) } else { Err(No::NoLink) }
    }

    /// New bytes of chance. A word takes all 32 of them, and an id or a handle takes the first ones.
    fn new_bytes<const MANY: usize>(&mut self) -> [u8; MANY] {
        let mut chance = (self.chance)().into_iter();
        array::from_fn(|_| chance.next().unwrap_or_default())
    }
}

fn is_open_for_the_owner(book: &Book, session: &str) -> bool {
    book.person_of(&book.finds(Some(session), true)).is_some_and(|person| person.owner)
}

fn keys_of(person: &Person) -> Vec<Key> {
    person.keys.iter().filter_map(|key| Key::read(&key.passkey)).collect()
}

#[cfg(test)]
#[path = "../tests/device/mod.rs"]
mod device;

#[cfg(test)]
mod tests {
    use super::device::{Device, ORIGIN, b64, decode, parse, ready};
    use super::*;
    use crate::written::Written;
    use serde_json::{Value, json};
    use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

    /// The chance of these tests: the number of the call, and 31 other bytes.
    fn chance(call: u8) -> [u8; 32] {
        array::from_fn(|place| if place == 0 { call } else { place as u8 })
    }

    fn phone(number: u8) -> Device {
        Device { seed: [number; 32], id: vec![number; 16], ..Device::default() }
    }

    /// The word of the session that has begun.
    fn session(reply: Reply) -> String {
        let Cookie::Is(word) = reply.cookie else { panic!("{:?}", reply.why) };
        assert_eq!((reply.status, reply.body.as_str(), reply.keeps), (200, "{}", true));
        word
    }

    /// A home where nobody lives yet. `call` is the number of the next call of its chance.
    struct Home {
        door: Door,
        book: Book,
        call: &'static AtomicU8,
        clock: Option<u64>,
    }

    impl Home {
        fn new() -> Home {
            let call: &AtomicU8 = Box::leak(Box::new(AtomicU8::new(1)));
            let chance = Box::new(|| chance(call.fetch_add(1, Relaxed)));
            let door = Door::new(&Address::new(ORIGIN).unwrap(), chance).unwrap();
            let book = Book::new(Written { latest: 0, new_owner_key: None, people: vec![], sessions: vec![] });
            Home { door, book, call, clock: Some(0) }
        }

        fn asks(&mut self, session: Option<&str>, name: &str, body: &str, from_us: bool) -> Reply {
            self.book.time(self.clock);
            let knock = Knock { name, body: body.as_bytes(), address: "192.0.2.1", session, from_us };
            let reply = self.door.knocks(&mut self.book, knock, 0);
            if reply.why.is_some() {
                assert_eq!((reply.body.as_str(), &reply.cookie, reply.keeps), ("", &Cookie::Stays, false), "{name}");
            }
            reply
        }

        /// The body of an answer that has to be a 200.
        fn hears(&mut self, session: Option<&str>, name: &str, body: Value) -> Value {
            let reply = self.asks(session, name, &body.to_string(), true);
            assert_eq!((reply.status, reply.why), (200, None), "{name}");
            parse(&reply.body)
        }

        /// This phone brings a new key with a link. What comes back are the digits.
        fn brings(&mut self, phone: &mut Device, link: &str, name: Option<&str>) -> Value {
            let asked = self.hears(None, "to-bring", json!({ "link": link, "name": name }));
            phone.handle = Some(decode(asked["options"]["user"]["id"].as_str().unwrap()));
            let made = parse(&ready(phone, &asked["options"]).registration());
            self.hears(None, "bring", json!({ "link": link, "ticket": asked["ticket"], "made": made }))["digits"].take()
        }

        /// The very first person brings his key with a link from the machine.
        fn first(&mut self, phone: &mut Device) {
            let link = "l".repeat(43);
            assert!(self.door.first(&self.book, &mark(&link), 0));
            assert_eq!(self.brings(phone, &link, Some("Ada")), Value::Null);
        }

        /// The owner invites somebody new, whose phone brings a key, and he accepts it.
        fn invites(&mut self, owner: &str, phone: &mut Device) {
            let invited = self.hears(Some(owner), "invite", json!({ "person": null, "name": "Ben" }));
            let digits = self.brings(phone, invited["link"].as_str().unwrap(), None);
            self.hears(Some(owner), "accept", json!({ "person": invited["person"], "digits": digits }));
        }

        /// With a session this phone says yes, and without one it signs in.
        fn signs(&mut self, phone: &Device, session: Option<&str>) -> Reply {
            let (question, answer) = if session.is_some() { ("to-yes", "yes") } else { ("to-sign-in", "sign-in") };
            let asked = self.hears(session, question, json!({}));
            let signed = parse(&ready(phone, &asked["options"]).authentication());
            self.asks(session, answer, &json!({ "ticket": asked["ticket"], "signed": signed }).to_string(), true)
        }
    }

    #[test]
    fn debug_says_no_word() {
        assert_eq!(format!("{:?}", Home::new().door), "Door { .. }");
        let cookies = [Cookie::Stays, Cookie::Is("word".to_owned()), Cookie::Goes];
        assert_eq!(format!("{cookies:?}"), "[Stays, Is(..), Goes]");
    }

    #[test]
    fn the_first_no_ends_a_question() {
        let (mut home, mut ada, mut ben) = (Home::new(), phone(1), phone(2));
        home.first(&mut ada);
        let owner = session(home.signs(&ada, None));
        home.invites(&owner, &mut ben);
        let guest = session(home.signs(&ben, None));
        let (word, mark) = ("w".repeat(43), "0".repeat(64));
        // Each question, how much somebody has to be for it, and what the owner hears.
        for (name, body, needs, own) in [
            ("to-sign-in", json!({}), 0, None),
            ("sign-in", json!({ "ticket": word, "signed": {} }), 0, Some(No::NoTicket)),
            ("look", json!({ "link": word }), 0, Some(No::NoLink)),
            ("to-bring", json!({ "link": word, "name": null }), 0, Some(No::NoLink)),
            ("bring", json!({ "link": word, "ticket": word, "made": {} }), 0, Some(No::NoTicket)),
            ("wait", json!({ "link": word }), 0, Some(No::NoLink)),
            ("me", json!({}), 1, None),
            ("to-yes", json!({}), 1, None),
            ("yes", json!({ "ticket": word, "signed": {} }), 1, Some(No::NoTicket)),
            ("people", json!({}), 2, None),
            ("invite", json!({ "person": "nobody", "name": "Cy" }), 2, Some(No::NoPerson)),
            ("accept", json!({ "person": "nobody", "digits": "000000" }), 2, Some(No::NoLink)),
            ("refuse", json!({ "person": "nobody" }), 2, None),
            ("take-key", json!({ "person": "nobody", "key": "AQ" }), 2, None),
            ("end", json!({ "session": mark }), 2, None),
            ("sign-out", json!({}), 0, None),
        ] {
            for (session, is) in [(None, 0), (Some(guest.as_str()), 1), (Some(owner.as_str()), 2)] {
                for (is_right, from_us) in [(false, false), (false, true), (true, false), (true, true)] {
                    let wanted = match own {
                        _ if !is_right => (400, Some(No::Form)),
                        _ if !from_us => (403, Some(No::NotFromUs)),
                        _ if needs > 0 && is == 0 => (401, Some(No::SignedOut)),
                        _ if needs > is => (403, Some(No::NotTheOwner)),
                        None => (200, None),
                        Some(_) => (if name == "sign-in" { 401 } else { 403 }, own),
                    };
                    let body = if is_right { body.to_string() } else { "[]".to_owned() };
                    let reply = home.asks(session, name, &body, from_us);
                    assert_eq!((reply.status, reply.why), wanted, "{name} {is} {is_right} {from_us}");
                }
            }
        }
    }

    #[test]
    fn each_word_is_made_of_32_new_bytes() {
        let (mut home, mut ada) = (Home::new(), phone(1));
        home.first(&mut ada);
        let owner = session(home.signs(&ada, None));
        let invited = home.hears(Some(&owner), "invite", json!({ "person": null, "name": "Ben" }));
        let to_bring = home.hears(None, "to-bring", json!({ "link": invited["link"], "name": null }));
        let to_sign_in = home.hears(None, "to-sign-in", json!({}));
        let first = &home.book.written().people[0];
        // The numbers are the calls of the chance, and none of them stands here twice.
        let words = [json!(owner), invited["link"].clone(), to_bring["ticket"].clone(), to_sign_in["ticket"].clone()];
        assert_eq!(words, [4, 7, 9, 10].map(|call| json!(says::word(chance(call)))));
        let ids = [first.id.as_str(), invited["person"].as_str().unwrap()];
        assert_eq!(ids, [5, 6].map(|call| says::person_id(*chance(call).first_chunk().unwrap())));
        let handles = [json!(b64(&first.handle)), to_bring["options"]["user"]["id"].clone()];
        assert_eq!(handles, [1, 8].map(|call| json!(b64(&chance(call)[..16]))));
    }

    #[test]
    fn when_the_book_says_no_nothing_is_half_done() {
        let refused = |home: &mut Home, phone: &Device, why: No| {
            let before = home.book.written().clone();
            let reply = home.signs(phone, None);
            assert_eq!((reply.status, reply.why), (401, Some(why)));
            assert!(*home.book.written() == before);
        };
        let (mut home, mut ada, mut ben) = (Home::new(), phone(1), phone(2));
        home.first(&mut ada);
        let call = home.call.load(Relaxed);
        let owner = session(home.signs(&ada, None));
        home.invites(&owner, &mut ben);
        // The same chance once more, so a new session would get the word of the one that is there.
        for (phone, why) in [(&ada, No::NoKey), (&ben, No::NoLink), (&ben, No::NoKey)] {
            home.call.store(call, Relaxed);
            refused(&mut home, phone, why);
        }
        // The clock says nothing when the very first person signs in.
        let mut home = Home::new();
        home.first(&mut ada);
        home.clock = None;
        refused(&mut home, &ada, No::NoLink);
        refused(&mut home, &ada, No::NoKey);
    }

    #[test]
    fn the_first_person_invites_a_second_one_and_says_yes() {
        let (mut home, mut ada, mut ben) = (Home::new(), phone(1), phone(2));
        home.first(&mut ada);
        let owner = session(home.signs(&ada, None));
        home.invites(&owner, &mut ben);
        session(home.signs(&ben, None));
        home.clock = Some(5 * 60_000 + 1);
        assert_eq!(home.asks(Some(&owner), "people", "{}", true).why, Some(No::NotTheOwner), "his yes is too old");
        let reply = home.signs(&ada, Some(&owner));
        assert_eq!((reply.status, reply.body.as_str(), reply.cookie, reply.keeps), (200, "{}", Cookie::Stays, true));
        let people = home.hears(Some(&owner), "people", json!({}))["people"].take();
        let said = [0, 1].map(|place| (people[place]["name"].clone(), people[place]["owner"].clone()));
        assert_eq!(said, [(json!("Ada"), json!(true)), (json!("Ben"), json!(false))]);
    }
}
