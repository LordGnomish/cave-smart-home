//! What the house has to remember between a question and the signature of a device: under which ticket, for what, and
//! until when. What is remembered is a `T`, and nobody looks into it here. Each ticket is good for one try.

use crate::forms::is_word;
use crate::heard::Moment;
use std::fmt;

const SIGN_IN_AND_YES_LIFE: Moment = 120_000;
const KEY_LIFE: Moment = 600_000;
const SIGN_IN_LIMIT: usize = 64;
const ADDRESS_LIMIT: usize = 8;
/// Of all kinds together. A home has at most 256 sessions and five links, so nobody gets here.
const LIMIT: usize = 512;

/// What a ticket is for: somebody at this address signs in, somebody in this session says yes, or a device brings a new
/// key with this link. Sessions and links are marks.
#[derive(Clone, PartialEq, Eq)]
pub enum For {
    SignIn { address: String },
    Yes { session: String },
    Key { link: String },
}

struct Remembered<T> {
    ticket: String,
    what: For,
    thing: T,
    until: Moment,
}

pub struct Tickets<T> {
    remembered: Vec<Remembered<T>>,
    latest: Moment,
}

impl<T> Default for Tickets<T> {
    fn default() -> Self {
        Self { remembered: Vec::new(), latest: 0 }
    }
}

impl<T> Tickets<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Not when the ticket is there already, and not when eight people at this address are signing in. A new ticket for
    /// the same session or the same link takes the place of the one before. When 64 people sign in, the oldest one goes.
    pub fn makes(&mut self, ticket: &str, what: For, thing: T, now: Moment) -> bool {
        self.prepare(now);
        if !is_word(ticket) {
            return false;
        }
        if self.has_ticket(ticket) {
            return false;
        }
        if !self.has_room(&what) {
            return false;
        }
        self.make_room(&what);
        if self.remembered.len() >= LIMIT {
            return false;
        }
        let life = match &what {
            For::SignIn { .. } | For::Yes { .. } => SIGN_IN_AND_YES_LIFE,
            For::Key { .. } => KEY_LIFE,
        };
        let until = self.latest.saturating_add(life - 1);
        self.remembered.push(Remembered { ticket: ticket.to_owned(), what, thing, until });
        true
    }

    /// Whatever comes of it, the ticket is used up. The same is true for the next two. From which address it comes does not
    /// count here, because one phone can have two of them.
    pub fn signs_in(&mut self, ticket: &str, now: Moment) -> Option<T> {
        let Remembered { what, thing, .. } = self.take(ticket, now)?;
        if matches!(what, For::SignIn { .. }) { Some(thing) } else { None }
    }

    pub fn says_yes(&mut self, ticket: &str, session: &str, now: Moment) -> Option<T> {
        let Remembered { what, thing, .. } = self.take(ticket, now)?;
        match what {
            For::Yes { session: expected } if expected.as_str() == session => Some(thing),
            _ => None,
        }
    }

    pub fn brings(&mut self, ticket: &str, link: &str, now: Moment) -> Option<T> {
        let Remembered { what, thing, .. } = self.take(ticket, now)?;
        match what {
            For::Key { link: expected } if expected.as_str() == link => Some(thing),
            _ => None,
        }
    }

    pub fn session_ended(&mut self, session: &str) {
        self.remove_yes(session);
    }

    pub fn link_ended(&mut self, link: &str) {
        self.remove_key(link);
    }

    fn prepare(&mut self, now: Moment) {
        self.latest = self.latest.max(now);
        let latest = self.latest;
        self.remembered.retain(|entry| entry.until >= latest);
    }

    fn has_ticket(&self, ticket: &str) -> bool {
        self.remembered.iter().any(|entry| entry.ticket.as_str() == ticket)
    }

    fn has_room(&self, what: &For) -> bool {
        match what {
            For::SignIn { address } => self.sign_ins_for(address) < ADDRESS_LIMIT,
            _ => true,
        }
    }

    fn make_room(&mut self, what: &For) {
        match what {
            For::SignIn { .. } => {
                if self.sign_ins() == SIGN_IN_LIMIT {
                    self.remove_oldest_sign_in();
                }
            }
            For::Yes { session } => self.remove_yes(session),
            For::Key { link } => self.remove_key(link),
        }
    }

    fn remove_oldest_sign_in(&mut self) {
        self.remove_matching(|what| matches!(what, For::SignIn { .. }));
    }

    fn remove_yes(&mut self, session: &str) {
        self.remove_matching(|what| matches!(what, For::Yes { session: saved } if saved.as_str() == session));
    }

    fn remove_key(&mut self, link: &str) {
        self.remove_matching(|what| matches!(what, For::Key { link: saved } if saved.as_str() == link));
    }

    fn remove_matching(&mut self, wanted: impl Fn(&For) -> bool) {
        let found = self.remembered.iter().position(|entry| wanted(&entry.what));
        if let Some(found) = found {
            drop(self.remembered.remove(found));
        }
    }

    fn sign_ins(&self) -> usize {
        self.remembered.iter().filter(|entry| matches!(&entry.what, For::SignIn { .. })).count()
    }

    fn sign_ins_for(&self, address: &str) -> usize {
        self.remembered
            .iter()
            .filter(|entry| matches!(&entry.what, For::SignIn { address: saved } if saved.as_str() == address))
            .count()
    }

    fn take(&mut self, ticket: &str, now: Moment) -> Option<Remembered<T>> {
        self.prepare(now);
        let found = self.remembered.iter().position(|entry| entry.ticket.as_str() == ticket);
        found.map(|at| self.remembered.remove(at))
    }
}

impl<T> fmt::Debug for Tickets<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Tickets").field("tickets", &self.remembered.len()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};

    struct WithoutDebug;
    struct Counted(Rc<Cell<usize>>);
    type Count = Rc<Cell<usize>>;

    impl Drop for Counted {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    fn ticket(number: usize) -> String {
        format!("{number:043}")
    }

    fn sign_in(address: &str) -> For {
        For::SignIn { address: address.into() }
    }

    fn yes(session: &str) -> For {
        For::Yes { session: session.into() }
    }

    fn key(link: &str) -> For {
        For::Key { link: link.into() }
    }

    fn make(tickets: &mut Tickets<Counted>, number: usize, what: For, drops: &Count) {
        let thing = Counted(Rc::clone(drops));
        assert!(tickets.makes(&ticket(number), what, thing, 0));
    }

    #[test]
    fn debug_shows_only_the_number_of_tickets() {
        let mut tickets = Tickets::new();
        let kinds = [sign_in("address"), yes("session"), key("link")];
        for (number, what) in kinds.into_iter().enumerate() {
            assert!(tickets.makes(&ticket(number), what, WithoutDebug, 0));
        }
        assert_eq!(format!("{tickets:?}"), "Tickets { tickets: 3 }");
    }

    #[test]
    fn every_way_a_ticket_goes_drops_its_thing_once() {
        let drops = Rc::new(Cell::new(0));
        let mut tickets = Tickets::new();
        make(&mut tickets, 1, sign_in("a"), &drops);
        drop(tickets.signs_in(&ticket(1), 0));
        make(&mut tickets, 2, yes("s"), &drops);
        make(&mut tickets, 3, yes("s"), &drops);
        tickets.session_ended("s");
        make(&mut tickets, 4, key("l"), &drops);
        make(&mut tickets, 5, key("l"), &drops);
        tickets.link_ended("l");
        make(&mut tickets, 6, sign_in("b"), &drops);
        assert!(tickets.signs_in(&ticket(6), 120_000).is_none());
        make(&mut tickets, 7, yes("s"), &drops);
        assert!(tickets.says_yes(&ticket(7), "other", 0).is_none());
        assert_eq!(drops.get(), 7);

        let mut tickets = Tickets::new();
        for number in 0..65 {
            make(&mut tickets, number, sign_in(&number.to_string()), &drops);
        }
        assert_eq!(drops.get(), 8);
        drop(tickets);
        assert_eq!(drops.get(), 72);
    }

    #[test]
    fn a_ticket_near_the_largest_moment_is_usable() {
        let mut tickets = Tickets::new();
        assert!(tickets.makes(&ticket(1), key("l"), 11, Moment::MAX - 1));
        assert_eq!(tickets.brings(&ticket(1), "l", Moment::MAX), Some(11));
    }
}
