//! The links with which a new device gets into the home. The owner asks for one, the device brings its key, both screens
//! show the same six digits, the owner accepts, and with its first signature the key counts. A link from the machine
//! itself has no digits, and nobody has to accept it. Marks come in here and never a secret.

use crate::forms::{are_digits, is_key_id, is_mark};
use crate::heard::Moment;
use crate::home::{is_id, is_name};
use std::fmt;

const MACHINE_LIFE: u128 = 600_000;
const SESSION_LIFE: u128 = 300_000;
const KEY_LIFE: u128 = 120_000;
const LINK_LIMIT: usize = 4;

/// The very first person, the owner who has lost every key, somebody who is there, or somebody new who gets this id.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Whom {
    First,
    Owner(String),
    Person(String),
    New(String),
}

/// When more than one is true, the first one is said. `Dead` never says why: no such link, too old, in another state, or
/// not the one of this session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum No {
    Form,
    Dead,
    Many,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Open {
    pub whom: Whom,
    pub name: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Waits {
    pub digits: Option<String>,
    pub accepted: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Asked {
    pub whom: Whom,
    pub name: Option<String>,
    pub waits: Option<Waits>,
}

pub struct Brought<T> {
    pub whom: Whom,
    pub name: Option<String>,
    pub thing: T,
    pub session: Option<String>,
}

pub struct Links<T> {
    links: Vec<Link<T>>,
    latest: Moment,
}

struct Link<T> {
    mark: String,
    whom: Whom,
    name: Option<String>,
    session: Option<String>,
    until: u128,
    wrong: u8,
    state: State<T>,
}

enum State<T> {
    Open,
    Held(Holding<T>),
}

struct Holding<T> {
    key: String,
    thing: T,
    digits: Option<String>,
    accepted: bool,
}

impl<T> Default for Links<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> fmt::Debug for Links<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Links").field("living", &self.links.len()).finish()
    }
}

impl<T> Links<T> {
    pub fn new() -> Self {
        Self { links: Vec::new(), latest: 0 }
    }

    /// It ends every other link.
    pub fn makes_at_the_machine(&mut self, link: &str, whom: Whom, name: Option<&str>, now: Moment) -> Result<(), No> {
        let now = self.advance(now);
        let right_whom = match &whom {
            Whom::First => name.is_none(),
            Whom::Owner(id) => is_id(id) && name.is_some_and(is_name),
            _ => false,
        };
        if !is_mark(link) || !right_whom {
            return Err(No::Form);
        }
        if self.links.iter().any(|stored| stored.mark.as_str() == link) {
            return Err(No::Form);
        }
        self.links.clear();
        self.links.push(Link::opened(link, whom, name, None, now, MACHINE_LIFE));
        Ok(())
    }

    /// It ends the link that lives for the same person, whoever has asked for that one.
    pub fn makes(&mut self, link: &str, whom: Whom, name: &str, session: &str, now: Moment) -> Result<(), No> {
        let now = self.advance(now);
        let id = match &whom {
            Whom::Person(id) | Whom::New(id) => id,
            _ => return Err(No::Form),
        };
        if !is_mark(link) || !is_mark(session) || !is_id(id) || !is_name(name) {
            return Err(No::Form);
        }
        if self.links.iter().any(|stored| stored.mark.as_str() == link) {
            return Err(No::Form);
        }
        let same_person = self.links.iter().position(|stored| stored.id() == Some(id.as_str()));
        if same_person.is_none() && self.links.len() >= LINK_LIMIT {
            return Err(No::Many);
        }
        if let Some(index) = same_person {
            drop(self.links.remove(index));
        }
        self.links.push(Link::opened(link, whom, Some(name), Some(session), now, SESSION_LIFE));
        Ok(())
    }

    /// For whom it is, as long as no key has come.
    pub fn looks(&self, link: &str, now: Moment) -> Option<Open> {
        let stored = self.marked(link, now)?;
        if !matches!(&stored.state, State::Open) {
            return None;
        }
        Some(Open { whom: stored.whom.clone(), name: stored.name.clone() })
    }

    /// Somebody has tried to bring a key, and it was not right. The fifth time ends the link.
    pub fn went_wrong(&mut self, link: &str, now: Moment) {
        self.advance(now);
        for stored in &mut self.links {
            if stored.mark == link && matches!(stored.state, State::Open) {
                stored.wrong += 1;
            }
        }
        self.links.retain(|stored| stored.wrong < 5);
    }

    /// The key of the new device. Only the very first person says his name here, and only a link of a session has digits.
    pub fn brings(
        &mut self,
        link: &str,
        key: &str,
        thing: T,
        name: Option<&str>,
        digits: Option<&str>,
        now: Moment,
    ) -> Result<(), No> {
        let now = self.advance(now);
        if !is_mark(link) || !is_key_id(key) {
            return Err(No::Form);
        }
        if name.is_some_and(|name| !is_name(name)) || digits.is_some_and(|digits| !are_digits(digits)) {
            return Err(No::Form);
        }
        if self.links.iter().any(|stored| stored.has_key(key)) {
            return Err(No::Form);
        }
        let Some(stored) = self.links.iter_mut().find(|stored| stored.mark == link) else {
            return Err(No::Dead);
        };
        let first = matches!(stored.whom, Whom::First);
        let from_session = stored.session.is_some();
        if name.is_some() != first || digits.is_some() != from_session {
            return Err(No::Form);
        }
        if !matches!(stored.state, State::Open) {
            return Err(No::Dead);
        }
        if first {
            stored.name = name.map(str::to_owned);
        }
        stored.until = deadline(now, KEY_LIFE);
        stored.state = State::Held(Holding {
            key: key.to_owned(),
            thing,
            digits: digits.map(str::to_owned),
            accepted: !from_session,
        });
        Ok(())
    }

    pub fn waits(&self, link: &str, now: Moment) -> Option<Waits> {
        self.marked(link, now).and_then(Link::waits)
    }

    /// All links that this session has asked for, in the order in which they were made.
    pub fn asked_by(&self, session: &str, now: Moment) -> Vec<Asked> {
        let now = self.moment(now);
        self.links
            .iter()
            .filter(|stored| stored.alive(now) && stored.session.as_deref() == Some(session))
            .map(|stored| Asked { whom: stored.whom.clone(), name: stored.name.clone(), waits: stored.waits() })
            .collect()
    }

    /// The owner says that the digits are the same. When they are not, the link is dead from then on.
    pub fn accepts(&mut self, session: &str, person: &str, digits: &str, now: Moment) -> Result<(), No> {
        let now = self.advance(now);
        if !is_mark(session) || !is_id(person) || !are_digits(digits) {
            return Err(No::Form);
        }
        let asked = |stored: &Link<T>| stored.session.as_deref() == Some(session) && stored.id() == Some(person);
        let Some(index) = self.links.iter().position(asked) else {
            return Err(No::Dead);
        };
        let Some(Link { state: State::Held(held), until, .. }) = self.links.get_mut(index) else {
            return Err(No::Dead);
        };
        if held.digits.as_deref() != Some(digits) {
            // Somebody may stand in between.
            self.links.remove(index);
            return Err(No::Dead);
        }
        if !held.accepted {
            held.accepted = true;
            *until = deadline(now, KEY_LIFE);
        }
        Ok(())
    }

    /// The link of this person ends, whichever session of the owner has asked for it. One from the machine stays, so nobody
    /// at an open browser of the owner can keep him from getting back in there.
    pub fn refuses(&mut self, person: &str) {
        self.links.retain(|stored| stored.session.is_none() || stored.id() != Some(person));
    }

    pub fn session_ended(&mut self, session: &str) {
        self.links.retain(|stored| stored.session.as_deref() != Some(session));
    }

    /// What was remembered of a key that is accepted.
    pub fn thing(&self, key: &str, now: Moment) -> Option<&T> {
        let now = self.moment(now);
        self.links
            .iter()
            .find(|stored| stored.alive(now) && stored.accepted_key(key))
            .and_then(|stored| stored.held().map(|held| &held.thing))
    }

    /// This key has signed for the first time. Everything about its link goes out once, and the link is gone.
    pub fn counts(&mut self, key: &str, now: Moment) -> Option<Brought<T>> {
        self.advance(now);
        let index = self.links.iter().position(|stored| stored.accepted_key(key))?;
        let Link { whom, name, session, state, .. } = self.links.remove(index);
        match state {
            State::Held(held) => Some(Brought { whom, name, thing: held.thing, session }),
            State::Open => None,
        }
    }

    fn moment(&self, now: Moment) -> Moment {
        self.latest.max(now)
    }

    fn advance(&mut self, now: Moment) -> Moment {
        let now = self.moment(now);
        self.latest = now;
        self.links.retain(|stored| stored.alive(now));
        now
    }

    fn marked(&self, mark: &str, now: Moment) -> Option<&Link<T>> {
        let now = self.moment(now);
        self.links.iter().find(|stored| stored.alive(now) && stored.mark.as_str() == mark)
    }
}

impl<T> Link<T> {
    fn opened(mark: &str, whom: Whom, name: Option<&str>, session: Option<&str>, now: Moment, life: u128) -> Self {
        Self {
            mark: mark.to_owned(),
            whom,
            name: name.map(str::to_owned),
            session: session.map(str::to_owned),
            until: deadline(now, life),
            wrong: 0,
            state: State::Open,
        }
    }

    fn id(&self) -> Option<&str> {
        match &self.whom {
            Whom::Owner(id) | Whom::Person(id) | Whom::New(id) => Some(id.as_str()),
            Whom::First => None,
        }
    }

    fn alive(&self, now: Moment) -> bool {
        u128::from(now) < self.until
    }

    fn held(&self) -> Option<&Holding<T>> {
        match &self.state {
            State::Held(held) => Some(held),
            State::Open => None,
        }
    }

    fn has_key(&self, key: &str) -> bool {
        self.held().is_some_and(|held| held.key.as_str() == key)
    }

    fn accepted_key(&self, key: &str) -> bool {
        self.held().is_some_and(|held| held.accepted && held.key.as_str() == key)
    }

    fn waits(&self) -> Option<Waits> {
        self.held().map(|held| Waits { digits: held.digits.clone(), accepted: held.accepted })
    }
}

fn deadline(now: Moment, life: u128) -> u128 {
    u128::from(now) + life
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};

    struct NotDebug;

    struct Counted(Rc<Cell<usize>>);

    impl Drop for Counted {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    fn mark(character: char) -> String {
        character.to_string().repeat(64)
    }

    fn counted_link(drops: &Rc<Cell<usize>>) -> Links<Counted> {
        let mut links = Links::new();
        assert!(links.makes(&mark('a'), Whom::Person("person".to_owned()), "Person", &mark('1'), 0,).is_ok());
        assert!(links.brings(&mark('a'), "key1", Counted(Rc::clone(drops)), None, Some("123456"), 0,).is_ok());
        assert!(links.accepts(&mark('1'), "person", "123456", 0).is_ok());
        links
    }

    #[test]
    fn debug_shows_only_living_count_without_debug_things() {
        let mut links = Links::new();
        assert!(links.makes(&mark('a'), Whom::Person("one".to_owned()), "One", &mark('1'), 0).is_ok());
        assert!(links.makes(&mark('b'), Whom::Person("two".to_owned()), "Two", &mark('1'), 0).is_ok());
        assert!(links.makes(&mark('c'), Whom::New("three".to_owned()), "Three", &mark('1'), 0).is_ok());
        assert!(links.brings(&mark('b'), "key2", NotDebug, None, Some("123456"), 1).is_ok());
        assert!(links.brings(&mark('c'), "key3", NotDebug, None, Some("654321"), 2).is_ok());
        assert!(links.accepts(&mark('1'), "three", "654321", 3).is_ok());
        assert_eq!(format!("{links:?}"), "Links { living: 3 }");
    }

    #[test]
    fn ending_drops_thing_once_and_counts_hands_it_out() {
        let drops = Rc::new(Cell::new(0));

        let mut links = counted_link(&drops);
        links.refuses("person");
        assert_eq!(drops.get(), 1);

        let mut links = counted_link(&drops);
        links.session_ended(&mark('1'));
        assert_eq!(drops.get(), 2);

        let mut links = counted_link(&drops);
        assert_eq!(links.accepts(&mark('1'), "person", "654321", 0), Err(No::Dead));
        assert_eq!(drops.get(), 3);

        let mut links = counted_link(&drops);
        assert!(links.counts("key1", 120_000).is_none());
        assert_eq!(drops.get(), 4);

        let mut links = counted_link(&drops);
        let brought = links.counts("key1", 0);
        assert!(brought.is_some());
        assert_eq!(drops.get(), 4);
        drop(brought);
        assert_eq!(drops.get(), 5);
    }

    #[test]
    fn links_finish_at_the_largest_moment() {
        let mut links = Links::new();
        let now = Moment::MAX;
        assert!(links.makes(&mark('a'), Whom::New("new".to_owned()), "New", &mark('1'), now).is_ok());
        assert!(links.looks(&mark('a'), now).is_some());
        assert!(links.brings(&mark('a'), "near-max", (), None, Some("123456"), now).is_ok());
        assert!(links.waits(&mark('a'), now).is_some());
        assert!(links.accepts(&mark('1'), "new", "123456", now).is_ok());
        assert!(links.thing("near-max", now).is_some());
        assert!(links.counts("near-max", now).is_some());
    }
}
