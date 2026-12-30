//! Tests for house::ticket, written from the card alone:
//! what the house remembers until a signature comes.

use house::heard::Moment;
use house::ticket::{For, Tickets};
use std::collections::HashSet;

/// A remembered thing with no Debug and no Clone: the module must need neither.
#[derive(PartialEq, Eq)]
struct Opaque(u64);

/// The 64 signs a ticket may be made of.
const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
/// Milliseconds a ticket for signing in or for a yes lives.
const SHORT_LIFE: Moment = 120_000;
/// Milliseconds a ticket for a key lives.
const LONG_LIFE: Moment = 600_000;

/// A ticket text of the right form, different for every small n.
fn tix(n: usize) -> String {
    format!("{}{}", SIGNS[n % 64] as char, SIGNS[n / 64 % 64] as char) + &"-".repeat(41)
}

/// A small fixed rule for chance: xorshift64. No other crate.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    /// A fresh ticket text of the right form.
    fn ticket(&mut self) -> String {
        (0..43).map(|_| SIGNS[self.below(64) as usize] as char).collect()
    }
}

fn sign_in(address: &str) -> For {
    For::SignIn { address: address.to_owned() }
}
fn yes(session: &str) -> For {
    For::Yes { session: session.to_owned() }
}
fn key(link: &str) -> For {
    For::Key { link: link.to_owned() }
}

/// A ticket has the right form when it is exactly 43 allowed signs.
fn well_formed(ticket: &str) -> bool {
    ticket.chars().count() == 43 && ticket.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}
fn want(stands: bool, why: String) -> Result<(), String> {
    if stands { Ok(()) } else { Err(why) }
}
/// The module's answer and the expected answer are the same.
fn same_answer(got: Option<Opaque>, expected: Option<u64>) -> Result<(), String> {
    match (got, expected) {
        (Some(g), Some(w)) if g == Opaque(w) => Ok(()),
        (Some(g), Some(w)) => Err(format!("got thing {}, wanted thing {w}", g.0)),
        (Some(g), None) => Err(format!("got thing {}, wanted nothing", g.0)),
        (None, Some(w)) => Err(format!("got nothing, wanted thing {w}")),
        (None, None) => Ok(()),
    }
}

fn case_each_kind_made_used_once(t: &mut Tickets<Opaque>) -> Result<(), String> {
    want(t.makes(&tix(0), sign_in("home"), Opaque(1), 10), "sign-in make refused".to_owned())?;
    same_answer(t.signs_in(&tix(0), 20), Some(1))?;
    same_answer(t.signs_in(&tix(0), 20), None)?;
    want(t.makes(&tix(1), yes("room"), Opaque(2), 10), "yes make refused".to_owned())?;
    same_answer(t.says_yes(&tix(1), "room", 20), Some(2))?;
    same_answer(t.says_yes(&tix(1), "room", 20), None)?;
    want(t.makes(&tix(2), key("door"), Opaque(3), 10), "key make refused".to_owned())?;
    same_answer(t.brings(&tix(2), "door", 20), Some(3))?;
    same_answer(t.brings(&tix(2), "door", 20), None)?;
    let f = sign_in("home");
    want(f == f.clone(), "a clone of For is not equal".to_owned())?;
    want(!(f == yes("home")), "a SignIn equals a Yes".to_owned())?;
    Ok(())
}
fn case_one_kind_in_the_other_functions(t: &mut Tickets<Opaque>) -> Result<(), String> {
    want(t.makes(&tix(0), sign_in("home"), Opaque(1), 10), "make refused".to_owned())?;
    same_answer(t.says_yes(&tix(0), "room", 20), None)?;
    same_answer(t.brings(&tix(0), "door", 20), None)?;
    same_answer(t.signs_in(&tix(0), 20), None)?;
    want(t.makes(&tix(1), yes("room"), Opaque(2), 10), "make refused".to_owned())?;
    same_answer(t.signs_in(&tix(1), 20), None)?;
    same_answer(t.brings(&tix(1), "door", 20), None)?;
    same_answer(t.says_yes(&tix(1), "room", 20), None)?;
    want(t.makes(&tix(2), key("door"), Opaque(3), 10), "make refused".to_owned())?;
    same_answer(t.signs_in(&tix(2), 20), None)?;
    same_answer(t.says_yes(&tix(2), "room", 20), None)?;
    same_answer(t.brings(&tix(2), "door", 20), None)
}
fn case_other_session_and_link(t: &mut Tickets<Opaque>) -> Result<(), String> {
    want(t.makes(&tix(0), yes("room"), Opaque(1), 10), "make refused".to_owned())?;
    same_answer(t.says_yes(&tix(0), "hall", 20), None)?;
    same_answer(t.says_yes(&tix(0), "room", 20), None)?;
    want(t.makes(&tix(1), key("door"), Opaque(2), 10), "make refused".to_owned())?;
    same_answer(t.brings(&tix(1), "gate", 20), None)?;
    same_answer(t.brings(&tix(1), "door", 20), None)
}
fn case_unknown_ticket_changes_nothing(t: &mut Tickets<Opaque>) -> Result<(), String> {
    want(t.makes(&tix(0), sign_in("home"), Opaque(1), 10), "make refused".to_owned())?;
    want(t.makes(&tix(1), yes("room"), Opaque(2), 11), "make refused".to_owned())?;
    same_answer(t.signs_in(&tix(2), 20), None)?;
    same_answer(t.says_yes(&tix(3), "room", 20), None)?;
    same_answer(t.brings(&tix(4), "door", 20), None)?;
    same_answer(t.signs_in("not a ticket", 20), None)?;
    same_answer(t.signs_in(&tix(0), 20), Some(1))?;
    same_answer(t.says_yes(&tix(1), "room", 20), Some(2))
}
fn case_bad_forms_and_duplicates(t: &mut Tickets<Opaque>) -> Result<(), String> {
    let mut bads = vec!["A".repeat(42), "A".repeat(44), String::new()];
    for sign in ["+", "/", "=", " ", "ş"] {
        bads.push(format!("{}{sign}", "A".repeat(42)));
    }
    for ticket in &bads {
        want(!t.makes(ticket, sign_in("home"), Opaque(9), 10), format!("bad ticket '{ticket}' accepted"))?;
    }
    want(t.makes(&tix(0), sign_in("home"), Opaque(1), 10), "good ticket refused".to_owned())?;
    want(!t.makes(&tix(0), sign_in("home"), Opaque(2), 20), "same ticket accepted twice".to_owned())?;
    want(!t.makes(&tix(0), yes("room"), Opaque(3), 20), "same ticket accepted for another kind".to_owned())?;
    same_answer(t.signs_in(&tix(0), 20), Some(1))
}
fn case_ends_of_life(_: &mut Tickets<Opaque>) -> Result<(), String> {
    let made_at = 1_000;
    for (left, there) in [(1, true), (0, false)] {
        let expected = |thing| there.then_some(thing);
        // Each kind gets tickets of its own here, because a moment never goes back.
        let mut t = Tickets::new();
        want(t.makes(&tix(0), sign_in("home"), Opaque(1), made_at), "make refused".to_owned())?;
        same_answer(t.signs_in(&tix(0), made_at + SHORT_LIFE - left), expected(1))?;
        let mut t = Tickets::new();
        want(t.makes(&tix(1), yes("room"), Opaque(2), made_at), "make refused".to_owned())?;
        same_answer(t.says_yes(&tix(1), "room", made_at + SHORT_LIFE - left), expected(2))?;
        let mut t = Tickets::new();
        want(t.makes(&tix(2), key("door"), Opaque(3), made_at), "make refused".to_owned())?;
        same_answer(t.brings(&tix(2), "door", made_at + LONG_LIFE - left), expected(3))?;
    }
    Ok(())
}
fn case_ninth_for_one_address(_t: &mut Tickets<Opaque>) -> Result<(), String> {
    let mut t = Tickets::<Opaque>::new();
    for i in 0..8 {
        want(
            t.makes(&tix(i), sign_in("home"), Opaque(i as u64 + 1), 100 + i as Moment),
            format!("sign-in {i} refused"),
        )?;
    }
    want(!t.makes(&tix(8), sign_in("home"), Opaque(50), 200), "ninth for one address accepted".to_owned())?;
    same_answer(t.signs_in(&tix(8), 200), None)?;
    same_answer(t.signs_in(&tix(0), 200), Some(1))?;
    want(t.makes(&tix(9), sign_in("away"), Opaque(51), 200), "other address refused".to_owned())?;
    same_answer(t.signs_in(&tix(9), 200), Some(51))?;
    let mut t = Tickets::<Opaque>::new();
    for i in 0..8 {
        want(
            t.makes(&tix(i), sign_in("home"), Opaque(i as u64 + 1), 100 + i as Moment),
            format!("sign-in {i} refused"),
        )?;
    }
    same_answer(t.signs_in(&tix(3), 200), Some(4))?;
    want(t.makes(&tix(8), sign_in("home"), Opaque(50), 200), "ninth after one was used refused".to_owned())?;
    same_answer(t.signs_in(&tix(8), 200), Some(50))?;
    let mut t = Tickets::<Opaque>::new();
    for i in 0..8 {
        want(
            t.makes(&tix(i), sign_in("home"), Opaque(i as u64 + 1), 100 + i as Moment),
            format!("sign-in {i} refused"),
        )?;
    }
    want(t.makes(&tix(20), key("bump"), Opaque(60), 200_000), "bump make refused".to_owned())?;
    same_answer(t.signs_in(&tix(0), 200_000), None)?;
    want(t.makes(&tix(8), sign_in("home"), Opaque(50), 200_000), "ninth after one died refused".to_owned())?;
    same_answer(t.signs_in(&tix(8), 200_000), Some(50))
}
fn case_all_kinds_together_have_an_end(t: &mut Tickets<Opaque>) -> Result<(), String> {
    for i in 0..512 {
        let made = t.makes(&tix(i), yes(&format!("session{i}")), Opaque(i as u64), 1_000);
        want(made, format!("yes {i} of 512 refused"))?;
    }
    want(!t.makes(&tix(512), yes("one more"), Opaque(512), 1_000), "a yes too many".to_owned())?;
    want(!t.makes(&tix(512), key("a link"), Opaque(512), 1_000), "a key too many".to_owned())?;
    want(!t.makes(&tix(512), sign_in("home"), Opaque(512), 1_000), "a sign-in too many".to_owned())?;
    want(t.makes(&tix(512), yes("session7"), Opaque(512), 1_000), "a new one for the same session".to_owned())?;
    same_answer(t.says_yes(&tix(0), "session0", 1_000), Some(0))?;
    want(t.makes(&tix(513), key("a link"), Opaque(513), 1_000), "there is room again".to_owned())
}
fn case_sixty_four_evict_the_oldest(t: &mut Tickets<Opaque>) -> Result<(), String> {
    for i in 0..64 {
        want(
            t.makes(&tix(i), sign_in(&format!("house{}", i % 8)), Opaque(i as u64 + 1), 1_000 + i as Moment),
            format!("sign-in {i} refused"),
        )?;
        if i == 10 {
            want(t.makes(&tix(100), yes("middle"), Opaque(900), 1_010), "yes in between refused".to_owned())?;
        }
        if i == 30 {
            want(t.makes(&tix(101), key("middle"), Opaque(901), 1_030), "key in between refused".to_owned())?;
        }
    }
    want(t.makes(&tix(64), sign_in("house8"), Opaque(65), 2_000), "the 65th sign-in refused".to_owned())?;
    same_answer(t.signs_in(&tix(0), 2_000), None)?;
    for i in 1..64 {
        same_answer(t.signs_in(&tix(i), 2_000), Some(i as u64 + 1)).map_err(|why| format!("ticket {i}: {why}"))?;
    }
    same_answer(t.signs_in(&tix(64), 2_000), Some(65))?;
    same_answer(t.says_yes(&tix(100), "middle", 2_000), Some(900))?;
    same_answer(t.brings(&tix(101), "middle", 2_000), Some(901))
}
fn case_replacement(t: &mut Tickets<Opaque>) -> Result<(), String> {
    want(t.makes(&tix(0), yes("room"), Opaque(1), 10), "first yes refused".to_owned())?;
    want(t.makes(&tix(1), yes("room"), Opaque(2), 20), "second yes for the session refused".to_owned())?;
    same_answer(t.says_yes(&tix(0), "room", 30), None)?;
    same_answer(t.says_yes(&tix(1), "room", 30), Some(2))?;
    want(t.makes(&tix(2), yes("hall"), Opaque(3), 30), "yes for another session refused".to_owned())?;
    same_answer(t.says_yes(&tix(2), "hall", 30), Some(3))?;
    want(t.makes(&tix(3), key("door"), Opaque(4), 30), "first key refused".to_owned())?;
    want(t.makes(&tix(4), key("door"), Opaque(5), 40), "second key for the link refused".to_owned())?;
    same_answer(t.brings(&tix(3), "door", 50), None)?;
    same_answer(t.brings(&tix(4), "door", 50), Some(5))?;
    want(t.makes(&tix(5), key("gate"), Opaque(6), 50), "key for another link refused".to_owned())?;
    same_answer(t.brings(&tix(5), "gate", 50), Some(6))
}
fn case_session_and_link_ended(t: &mut Tickets<Opaque>) -> Result<(), String> {
    want(t.makes(&tix(0), sign_in("home"), Opaque(1), 10), "sign-in refused".to_owned())?;
    want(t.makes(&tix(1), yes("room"), Opaque(2), 10), "yes refused".to_owned())?;
    want(t.makes(&tix(2), yes("hall"), Opaque(3), 10), "yes refused".to_owned())?;
    want(t.makes(&tix(3), key("door"), Opaque(4), 10), "key refused".to_owned())?;
    want(t.makes(&tix(4), key("gate"), Opaque(5), 10), "key refused".to_owned())?;
    t.session_ended("room");
    t.session_ended("nobody");
    same_answer(t.says_yes(&tix(1), "room", 20), None)?;
    same_answer(t.says_yes(&tix(2), "hall", 20), Some(3))?;
    t.link_ended("door");
    t.link_ended("nobody");
    same_answer(t.brings(&tix(3), "door", 20), None)?;
    same_answer(t.brings(&tix(4), "gate", 20), Some(5))?;
    same_answer(t.signs_in(&tix(0), 20), Some(1))
}
fn case_backward_now(_t: &mut Tickets<Opaque>) -> Result<(), String> {
    let mut t = Tickets::<Opaque>::new();
    let a = tix(0);
    want(t.makes(&a, sign_in("home"), Opaque(1), 1_000), "make refused".to_owned())?;
    want(!t.makes("short", key("bump"), Opaque(9), 200_000), "bad ticket accepted".to_owned())?;
    same_answer(t.signs_in(&a, 1_000 + SHORT_LIFE - 1), None)?;
    want(t.makes(&tix(1), sign_in("home"), Opaque(2), 200_000), "make refused".to_owned())?;
    same_answer(t.signs_in(&tix(1), 150_000), Some(2))?;
    let mut t = Tickets::<Opaque>::new();
    let a = tix(0);
    want(t.makes(&a, yes("room"), Opaque(1), 1_000), "make refused".to_owned())?;
    same_answer(t.signs_in(&tix(9), 200_000), None)?;
    same_answer(t.says_yes(&a, "room", 1_000 + SHORT_LIFE - 1), None)?;
    want(t.makes(&tix(1), yes("hall"), Opaque(2), 200_000), "make refused".to_owned())?;
    same_answer(t.says_yes(&tix(1), "hall", 5), Some(2))?;
    let mut t = Tickets::<Opaque>::new();
    let a = tix(0);
    want(t.makes(&a, key("door"), Opaque(1), 1_000), "make refused".to_owned())?;
    same_answer(t.says_yes(&tix(9), "room", 700_000), None)?;
    same_answer(t.brings(&a, "door", 1_000 + LONG_LIFE - 1), None)?;
    want(t.makes(&tix(1), key("gate"), Opaque(2), 700_000), "make refused".to_owned())?;
    same_answer(t.brings(&tix(1), "gate", 0), Some(2))?;
    let mut t = Tickets::<Opaque>::new();
    want(t.makes(&tix(0), sign_in("home"), Opaque(1), 1_000), "make refused".to_owned())?;
    want(t.makes(&tix(9), key("bump"), Opaque(9), 200_000), "bump refused".to_owned())?;
    want(t.makes(&tix(1), sign_in("home"), Opaque(2), 1_000), "backward make refused".to_owned())?;
    want(t.makes(&tix(2), sign_in("home"), Opaque(3), 1_000), "backward make refused".to_owned())?;
    same_answer(t.signs_in(&tix(1), 200_000 + SHORT_LIFE - 1), Some(2))?;
    same_answer(t.signs_in(&tix(2), 200_000 + SHORT_LIFE), None)
}
fn case_time_edges(t: &mut Tickets<Opaque>) -> Result<(), String> {
    let a = tix(0);
    want(t.makes(&a, sign_in("home"), Opaque(1), 0), "make refused".to_owned())?;
    want(t.makes(&tix(9), key("bump"), Opaque(9), SHORT_LIFE), "bump refused".to_owned())?;
    same_answer(t.signs_in(&a, SHORT_LIFE), None)?;
    want(t.makes(&a, sign_in("home"), Opaque(2), SHORT_LIFE), "a dead ticket still blocks making".to_owned())?;
    same_answer(t.signs_in(&a, SHORT_LIFE), Some(2))?;
    let edge = Moment::MAX;
    want(t.makes(&tix(1), sign_in("home"), Opaque(3), edge - SHORT_LIFE), "make refused".to_owned())?;
    want(t.makes(&tix(2), sign_in("home"), Opaque(4), edge - SHORT_LIFE + 1), "make refused".to_owned())?;
    want(t.makes(&tix(3), sign_in("home"), Opaque(5), edge), "make refused".to_owned())?;
    same_answer(t.signs_in(&tix(1), edge), None)?;
    same_answer(t.signs_in(&tix(2), edge), Some(4))?;
    same_answer(t.signs_in(&tix(3), edge), Some(5))
}
fn case_debug_count_only(t: &mut Tickets<Opaque>) -> Result<(), String> {
    let empty = format!("{t:?}");
    want(empty.contains('0'), format!("empty debug says '{empty}'"))?;
    want(t.makes(&tix(0), sign_in("secret-address"), Opaque(7), 10), "make refused".to_owned())?;
    want(t.makes(&tix(1), yes("secret-session"), Opaque(8), 10), "make refused".to_owned())?;
    let two = format!("{t:?}");
    want(two.contains('2'), format!("debug with two tickets says '{two}'"))?;
    for secret in [tix(0), tix(1), "secret-address".to_owned(), "secret-session".to_owned()] {
        want(!two.contains(&secret), format!("debug leaks '{secret}': '{two}'"))?;
    }
    same_answer(t.signs_in(&tix(0), 20), Some(7))?;
    let one = format!("{t:?}");
    want(one.contains('1'), format!("debug with one ticket says '{one}'"))?;
    Ok(())
}
/// Compare one use of a ticket with the model, and note a thing that came back.
fn try_use(
    op: &str,
    at: &str,
    got: Option<Opaque>,
    gave: Option<u64>,
    given_back: &mut HashSet<u64>,
) -> Result<(), String> {
    same_answer(got, gave).map_err(|why| format!("{at}: {op} {why}"))?;
    if let Some(thing) = gave
        && !given_back.insert(thing)
    {
        return Err(format!("{at}: {op} gave thing {thing} back twice"));
    }
    Ok(())
}
/// A small and simple model of the card, written the slow way.
struct Model {
    latest: Moment,
    entries: Vec<Entry>,
}
struct Entry {
    ticket: String,
    what: For,
    thing: u64,
    made: Moment,
}
fn life_of(what: &For) -> Moment {
    if matches!(what, For::Key { .. }) { LONG_LIFE } else { SHORT_LIFE }
}
impl Model {
    fn new() -> Self {
        Model { latest: 0, entries: Vec::new() }
    }
    // A moment that goes back counts as the latest one; a dead ticket counts nowhere.
    fn moment(&mut self, now: Moment) -> Moment {
        self.latest = self.latest.max(now);
        self.latest
    }
    fn live(&mut self, now: Moment) {
        self.entries.retain(|e| now - e.made < life_of(&e.what));
    }
    fn makes(&mut self, ticket: &str, what: For, thing: u64, now: Moment) -> bool {
        let now = self.moment(now);
        if !well_formed(ticket) {
            return false;
        }
        self.live(now);
        if self.entries.iter().any(|e| e.ticket == ticket) {
            return false;
        }
        if let For::SignIn { address } = &what {
            let live =
                self.entries.iter().filter(|e| matches!(&e.what, For::SignIn { address: a } if a == address)).count();
            if live >= 8 {
                return false;
            }
        }
        match &what {
            For::Yes { session } => {
                self.entries.retain(|e| !matches!(&e.what, For::Yes { session: s } if s == session))
            }
            For::Key { link } => self.entries.retain(|e| !matches!(&e.what, For::Key { link: l } if l == link)),
            For::SignIn { .. } => {}
        }
        self.entries.push(Entry { ticket: ticket.to_owned(), what: what.clone(), thing, made: now });
        if matches!(what, For::SignIn { .. })
            && self.entries.iter().filter(|e| matches!(e.what, For::SignIn { .. })).count() > 64
        {
            let oldest = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| matches!(e.what, For::SignIn { .. }))
                .min_by_key(|(_, e)| e.made)
                .map(|(i, _)| i)
                .unwrap();
            self.entries.remove(oldest);
        }
        true
    }
    fn take(&mut self, ticket: &str, now: Moment, right: impl Fn(&For) -> bool) -> Option<u64> {
        let now = self.moment(now);
        self.live(now);
        let at = self.entries.iter().position(|e| e.ticket == ticket)?;
        let entry = self.entries.remove(at);
        if right(&entry.what) { Some(entry.thing) } else { None }
    }
    fn signs_in(&mut self, ticket: &str, now: Moment) -> Option<u64> {
        self.take(ticket, now, |w| matches!(w, For::SignIn { .. }))
    }
    fn says_yes(&mut self, ticket: &str, session: &str, now: Moment) -> Option<u64> {
        let session = session.to_owned();
        self.take(ticket, now, |w| matches!(w, For::Yes { session: s } if s == &session))
    }
    fn brings(&mut self, ticket: &str, link: &str, now: Moment) -> Option<u64> {
        let link = link.to_owned();
        self.take(ticket, now, |w| matches!(w, For::Key { link: l } if l == &link))
    }
    fn session_ended(&mut self, session: &str) {
        self.entries.retain(|e| !matches!(&e.what, For::Yes { session: s } if s == session));
    }
    fn link_ended(&mut self, link: &str) {
        self.entries.retain(|e| !matches!(&e.what, For::Key { link: l } if l == link));
    }
}
fn case_twenty_thousand_steps(t: &mut Tickets<Opaque>) -> Result<(), String> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut model = Model::new();
    let addresses: Vec<String> = (0..10).map(|i| format!("address{i}")).collect();
    let sessions: Vec<String> = (0..5).map(|i| format!("session{i}")).collect();
    let links: Vec<String> = (0..5).map(|i| format!("link{i}")).collect();
    let mut pool: Vec<String> = Vec::new();
    let mut clock: Moment = 0;
    let mut next_thing: u64 = 1;
    let mut given_back: HashSet<u64> = HashSet::new();
    for step in 0..20_000 {
        clock += 1 + rng.below(400);
        let at = format!("step {step}, clock {clock}");
        let roll = rng.below(100);
        if roll < 45 {
            let ticket = match rng.below(4) {
                1 if !pool.is_empty() => pool[rng.below(pool.len() as u64) as usize].clone(),
                2 => format!("{}{}", "A".repeat(42), "ş"),
                _ => rng.ticket(),
            };
            let what = match rng.below(3) {
                0 => sign_in(&addresses[rng.below(10) as usize]),
                1 => yes(&sessions[rng.below(5) as usize]),
                _ => key(&links[rng.below(5) as usize]),
            };
            let got = t.makes(&ticket, what.clone(), Opaque(next_thing), clock);
            let gave = model.makes(&ticket, what, next_thing, clock);
            want(got == gave, format!("{at}: makes gave {got}, model gave {gave}"))?;
            if got {
                next_thing += 1;
                pool.push(ticket);
            }
        } else if roll < 90 {
            let ticket = if pool.len() > 600 && rng.below(2) == 0 {
                pool[pool.len() - 600 + rng.below(600) as usize].clone()
            } else if !pool.is_empty() && rng.below(2) == 0 {
                pool[rng.below(pool.len() as u64) as usize].clone()
            } else {
                rng.ticket()
            };
            if rng.below(3) == 0 {
                try_use("signs_in", &at, t.signs_in(&ticket, clock), model.signs_in(&ticket, clock), &mut given_back)?;
            } else if rng.below(2) == 0 {
                let session = &sessions[rng.below(5) as usize];
                try_use(
                    "says_yes",
                    &at,
                    t.says_yes(&ticket, session, clock),
                    model.says_yes(&ticket, session, clock),
                    &mut given_back,
                )?;
            } else {
                let link = &links[rng.below(5) as usize];
                try_use(
                    "brings",
                    &at,
                    t.brings(&ticket, link, clock),
                    model.brings(&ticket, link, clock),
                    &mut given_back,
                )?;
            }
        } else if roll < 95 {
            let session = &sessions[rng.below(5) as usize];
            let link = &links[rng.below(5) as usize];
            t.session_ended(session);
            t.link_ended(link);
            model.session_ended(session);
            model.link_ended(link);
        } else {
            let ticket = if rng.below(2) == 0 { rng.ticket() } else { format!("{}{}", "A".repeat(42), "+") };
            try_use("signs_in", &at, t.signs_in(&ticket, clock), model.signs_in(&ticket, clock), &mut given_back)?;
        }
    }
    Ok(())
}
macro_rules! cases {
    ($( $word:literal => $test:ident , $case:ident );*) => {
        $(
            #[test]
            fn $test() {
                let word = $word;
                let mut tickets = Tickets::<Opaque>::new();
                if let Err(why) = $case(&mut tickets) { panic!("case '{word}' failed: {why}"); }
            }
        )*
    };
}
cases! {
    "each kind made, used once, then gone" => each_kind_made_used_once, case_each_kind_made_used_once;
    "one kind tried in the two other functions" => one_kind_in_the_other_functions, case_one_kind_in_the_other_functions;
    "a yes with another session, a key with another link" => other_session_and_link, case_other_session_and_link;
    "a ticket nobody made changes nothing" => unknown_ticket_changes_nothing, case_unknown_ticket_changes_nothing;
    "bad forms and a ticket already there are refused" => bad_forms_and_duplicates, case_bad_forms_and_duplicates;
    "each kind one before its end and at its end" => ends_of_life, case_ends_of_life;
    "the ninth ticket for one address, and the others" => ninth_for_one_address, case_ninth_for_one_address;
    "sixty-four sign-ins evict the oldest" => sixty_four_evict_the_oldest, case_sixty_four_evict_the_oldest;
    "five hundred and twelve of all kinds, and not one more" => all_kinds_together_have_an_end, case_all_kinds_together_have_an_end;
    "a second ticket for a session or a link replaces the first" => replacement, case_replacement;
    "session_ended and link_ended take only their own" => session_and_link_ended, case_session_and_link_ended;
    "a now that goes back in each function" => backward_now, case_backward_now;
    "twenty thousand steps against a small model" => twenty_thousand_steps, case_twenty_thousand_steps;
    "a dead ticket can be made again, and the largest moment" => time_edges, case_time_edges;
    "debug says only how many tickets it remembers" => debug_count_only, case_debug_count_only
}
