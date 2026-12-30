//! A play by chance for `house::link`, against a small and slow model of its description.

use house::heard::Moment;
use house::link::{Asked, Links, No, Open, Waits, Whom};
use std::collections::BTreeMap;
use std::collections::HashSet;

// The strings that are handed in, and their forms.
fn mark(n: u64) -> String {
    format!("{:064x}", n)
}
fn key(n: u64) -> String {
    format!("key-{:032x}", n)
}
fn person(n: u64) -> String {
    format!("{:064x}", 0xabcd + n)
}
fn name(n: u64) -> String {
    ["mira", "olga", "peter", "anna"][(n as usize) % 4].to_owned()
}
fn digits(n: u64) -> String {
    format!("{:06}", n % 1_000_000)
}
fn session(n: u64) -> String {
    mark(0x5e55_0000 + n)
}

fn is_mark(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}
fn is_key(s: &str) -> bool {
    (2..=171).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
fn is_digits(s: &str) -> bool {
    s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit())
}

// A small rule of chance, and no other crate.
struct Chance(u64);
impl Chance {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 11
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn bad_mark(c: &mut Chance) -> String {
    match c.below(4) {
        0 => String::new(),
        1 => "g".repeat(64),
        2 => "a".repeat(63),
        _ => "A".repeat(64),
    }
}
fn bad_key(c: &mut Chance) -> String {
    match c.below(4) {
        0 => "k".to_owned(),
        1 => "key!".to_owned(),
        2 => "k".repeat(172),
        _ => key(c.below(6)),
    }
}
fn bad_digits(c: &mut Chance) -> String {
    match c.below(4) {
        0 => "12345".to_owned(),
        1 => "1234567".to_owned(),
        2 => "12345a".to_owned(),
        _ => digits(c.below(3)),
    }
}
fn pick_mark(c: &mut Chance) -> String {
    if c.below(8) == 0 { bad_mark(c) } else { mark(c.below(8)) }
}
fn pick_session(c: &mut Chance) -> String {
    if c.below(10) == 0 { "not-a-mark".to_owned() } else { session(c.below(3)) }
}

// A small and simple model of the same rules, to play against.
#[derive(Clone)]
struct MLink {
    mark: String,
    whom: Whom,
    name: Option<String>,
    session: Option<String>,
    key: Option<String>,
    thing: u64,
    digits: Option<String>,
    state: u8,
    wrong: u8,
    dead_at: Moment,
}

impl MLink {
    fn open(mark: &str, whom: Whom, name: Option<String>, session: Option<String>, dead_at: Moment) -> Self {
        Self {
            mark: mark.to_owned(),
            whom,
            name,
            session,
            key: None,
            thing: 0,
            digits: None,
            state: 0,
            wrong: 0,
            dead_at,
        }
    }
}

fn whom_id(w: &Whom) -> Option<&str> {
    match w {
        Whom::Owner(s) | Whom::Person(s) | Whom::New(s) => Some(s),
        Whom::First => None,
    }
}

struct Model {
    links: Vec<MLink>,
    last: Moment,
}

impl Model {
    fn new() -> Self {
        Self { links: Vec::new(), last: 0 }
    }

    fn write_now(&mut self, now: Moment) -> Moment {
        self.last = self.last.max(now);
        self.links.retain(|l| self.last < l.dead_at);
        self.last
    }

    fn peek(&self, mark: &str, now: Moment) -> (Option<Open>, Option<Waits>) {
        let now = self.last.max(now);
        let Some(l) = self.links.iter().find(|l| now < l.dead_at && l.mark == mark) else { return (None, None) };
        let open = (l.state == 0).then(|| Open { whom: l.whom.clone(), name: l.name.clone() });
        let waits = (l.state >= 1).then(|| Waits { digits: l.digits.clone(), accepted: l.state == 2 });
        (open, waits)
    }

    fn shape(&self, mark: &str, now: Moment) -> Option<(bool, bool)> {
        let now = self.last.max(now);
        self.links
            .iter()
            .find(|l| now < l.dead_at && l.mark == mark)
            .map(|l| (matches!(l.whom, Whom::First), l.session.is_some()))
    }

    fn makes(&mut self, mark: &str, whom: Whom, name: &str, session: &str, now: Moment) -> Result<(), No> {
        let now = self.write_now(now);
        let ok_whom = matches!(whom, Whom::Person(_) | Whom::New(_));
        if !is_mark(mark) || !ok_whom || !is_mark(session) || self.links.iter().any(|l| l.mark == mark) {
            return Err(No::Form);
        }
        let id = whom_id(&whom).unwrap_or_default().to_owned();
        if self.links.iter().filter(|l| whom_id(&l.whom) != Some(id.as_str())).count() >= 4 {
            return Err(No::Many);
        }
        self.links.retain(|l| whom_id(&l.whom) != Some(id.as_str()));
        let dead_at = now.saturating_add(300_000);
        self.links.push(MLink::open(mark, whom, Some(name.to_owned()), Some(session.to_owned()), dead_at));
        Ok(())
    }

    fn machine(&mut self, mark: &str, whom: Whom, name: Option<&str>, now: Moment) -> Result<(), No> {
        let now = self.write_now(now);
        let ok = match &whom {
            Whom::First => name.is_none(),
            Whom::Owner(_) => name.is_some(),
            _ => false,
        };
        if !is_mark(mark) || !ok || self.links.iter().any(|l| l.mark == mark) {
            return Err(No::Form);
        }
        self.links.clear();
        let dead_at = now.saturating_add(600_000);
        self.links.push(MLink::open(mark, whom, name.map(|s| s.to_owned()), None, dead_at));
        Ok(())
    }

    fn went_wrong(&mut self, mark: &str, now: Moment) {
        self.write_now(now);
        if let Some(i) = self.links.iter().position(|l| l.mark == mark && l.state == 0) {
            self.links[i].wrong += 1;
            if self.links[i].wrong >= 5 {
                self.links.remove(i);
            }
        }
    }

    fn brings(
        &mut self,
        mark: &str,
        key: &str,
        thing: u64,
        name: Option<&str>,
        digits: Option<&str>,
        now: Moment,
    ) -> Result<(), No> {
        let now = self.write_now(now);
        if !is_mark(mark) || !is_key(key) || digits.is_some_and(|d| !is_digits(d)) {
            return Err(No::Form);
        }
        if self.links.iter().any(|l| l.key.as_deref() == Some(key)) {
            return Err(No::Form);
        }
        let Some(i) = self.links.iter().position(|l| l.mark == mark) else { return Err(No::Dead) };
        let (is_first, was_asked_for) = (self.links[i].whom == Whom::First, self.links[i].session.is_some());
        // When more than one no is true, the form comes first.
        if name.is_some() != is_first || digits.is_some() != was_asked_for {
            return Err(No::Form);
        }
        if self.links[i].state != 0 {
            return Err(No::Dead);
        }
        let l = &mut self.links[i];
        l.key = Some(key.to_owned());
        l.thing = thing;
        if let Some(n) = name {
            l.name = Some(n.to_owned());
        }
        l.digits = digits.map(|d| d.to_owned());
        l.state = if l.session.is_some() { 1 } else { 2 };
        l.dead_at = now.saturating_add(120_000);
        Ok(())
    }

    fn accepts(&mut self, session: &str, person: &str, digits: &str, now: Moment) -> Result<(), No> {
        let now = self.write_now(now);
        if !is_mark(session) || !is_digits(digits) {
            return Err(No::Form);
        }
        let Some(i) =
            self.links.iter().position(|l| l.session.as_deref() == Some(session) && whom_id(&l.whom) == Some(person))
        else {
            return Err(No::Dead);
        };
        if self.links[i].state == 0 {
            return Err(No::Dead);
        }
        let same = self.links[i].digits.as_deref() == Some(digits);
        if self.links[i].state == 2 {
            return if same {
                Ok(())
            } else {
                self.links.remove(i);
                Err(No::Dead)
            };
        }
        if !same {
            self.links.remove(i);
            return Err(No::Dead);
        }
        self.links[i].state = 2;
        self.links[i].dead_at = now.saturating_add(120_000);
        Ok(())
    }

    fn end(&mut self, session: &str) {
        self.links.retain(|l| l.session.as_deref() != Some(session));
    }

    fn refuse(&mut self, person: &str) {
        self.links.retain(|l| l.session.is_none() || whom_id(&l.whom) != Some(person));
    }

    fn asked_by(&self, session: &str, now: Moment) -> Vec<Asked> {
        let now = self.last.max(now);
        self.links
            .iter()
            .filter(|l| now < l.dead_at && l.session.as_deref() == Some(session))
            .map(|l| Asked {
                whom: l.whom.clone(),
                name: l.name.clone(),
                waits: if l.state == 0 {
                    None
                } else {
                    Some(Waits { digits: l.digits.clone(), accepted: l.state == 2 })
                },
            })
            .collect()
    }

    fn thing(&self, key: &str, now: Moment) -> Option<u64> {
        let now = self.last.max(now);
        self.links.iter().find(|l| now < l.dead_at && l.key.as_deref() == Some(key) && l.state == 2).map(|l| l.thing)
    }

    fn counts(&mut self, key: &str, now: Moment) -> Option<(Whom, Option<String>, u64, Option<String>)> {
        self.write_now(now);
        let i = self.links.iter().position(|l| l.key.as_deref() == Some(key) && l.state == 2)?;
        let l = self.links.remove(i);
        Some((l.whom, l.name, l.thing, l.session))
    }
}

#[test]
fn chance_play_twenty_thousand_steps() {
    let mut links = Links::<u64>::new();
    let mut model = Model::new();
    let mut chance = Chance(0x9e37_79b9_7f4a_7c15);
    let mut seen: HashSet<u64> = HashSet::new();
    let mut clock: Moment = 0;
    // How often something has worked. A play in which almost nothing works shows nothing.
    let mut worked: BTreeMap<&str, u32> = BTreeMap::new();
    let mut count = |what: &'static str, is_so: bool| *worked.entry(what).or_default() += u32::from(is_so);
    for step in 0..20_000u64 {
        clock += chance.below(10_000);
        // Now and then somebody hands in an old moment.
        let now = if chance.below(10) == 0 { clock.saturating_sub(chance.below(200_000)) } else { clock };
        // Mostly it is about a link that is there and in the right state, and now and then about anything at all.
        let op = chance.below(100);
        let state = match op {
            22..50 => 0,
            50..72 => 1,
            _ => 2,
        };
        let fitting: Vec<MLink> = model.links.iter().filter(|l| l.state == state).cloned().collect();
        let one = (!fitting.is_empty() && chance.below(5) > 0)
            .then(|| fitting[chance.below(fitting.len() as u64) as usize].clone());
        let m = one.as_ref().map_or_else(|| pick_mark(&mut chance), |l| l.mark.clone());
        let s = one.as_ref().and_then(|l| l.session.clone()).unwrap_or_else(|| pick_session(&mut chance));
        let p = one.as_ref().and_then(|l| whom_id(&l.whom)).map_or_else(|| person(chance.below(6)), str::to_owned);
        match op {
            0..20 => {
                let (m, s, p) = (pick_mark(&mut chance), pick_session(&mut chance), person(chance.below(9)));
                let whom = if chance.below(2) == 0 { Whom::New(p) } else { Whom::Person(p) };
                let n = name(chance.below(4));
                let made = links.makes(&m, whom.clone(), &n, &s, now);
                assert!(made == model.makes(&m, whom, &n, &s, now), "step {step} makes {m}");
                count("makes", made.is_ok());
                count("makes, but there are four", made == Err(No::Many));
            }
            20..22 => {
                let m = pick_mark(&mut chance);
                let (whom, n) = match chance.below(2) {
                    0 => (Whom::First, None),
                    _ => (Whom::Owner(person(chance.below(6))), Some(name(chance.below(4)))),
                };
                let made = links.makes_at_the_machine(&m, whom.clone(), n.as_deref(), now);
                assert!(made == model.machine(&m, whom, n.as_deref(), now), "step {step} machine {m}");
                count("makes at the machine", made.is_ok());
            }
            22..45 => {
                let k = if chance.below(8) == 0 { bad_key(&mut chance) } else { key(chance.below(12)) };
                let (first, asked_for) = model.shape(&m, now).unwrap_or_default();
                // Once in ten times what comes with the key does not fit the link.
                let fits = chance.below(10) > 0;
                let nm = (first == fits).then(|| name(0));
                let dg = (asked_for == fits).then(|| digits(chance.below(3)));
                let brought = links.brings(&m, &k, step, nm.as_deref(), dg.as_deref(), now);
                let expected = model.brings(&m, &k, step, nm.as_deref(), dg.as_deref(), now);
                assert_eq!(brought, expected, "step {step} brings {m}");
                count("brings", brought.is_ok());
            }
            45..50 => {
                let was_open = model.peek(&m, now).0.is_some();
                for _ in 0..=chance.below(5) {
                    links.went_wrong(&m, now);
                    model.went_wrong(&m, now);
                }
                let is_open = model.peek(&m, now).0.is_some();
                assert!(links.looks(&m, now).is_some() == is_open, "step {step} went_wrong {m}");
                count("a fifth wrong try", was_open && !is_open);
            }
            50..68 => {
                let right = one.as_ref().and_then(|l| l.digits.clone()).filter(|_| chance.below(6) > 0);
                let d = right.unwrap_or_else(|| bad_digits(&mut chance));
                let accepted = links.accepts(&s, &p, &d, now);
                assert!(accepted == model.accepts(&s, &p, &d, now), "step {step} accepts");
                count("accepts", accepted.is_ok());
            }
            68..70 => {
                links.refuses(&p);
                model.refuse(&p);
            }
            70..72 => {
                links.session_ended(&s);
                model.end(&s);
            }
            _ => {
                let k = one.as_ref().and_then(|l| l.key.clone()).unwrap_or_else(|| bad_key(&mut chance));
                assert!(links.thing(&k, now).copied() == model.thing(&k, now), "step {step} thing {k}");
                let a = links.counts(&k, now).map(|b| (b.whom, b.name, b.thing, b.session));
                assert!(a == model.counts(&k, now), "step {step} counts {k}");
                if let Some((_, _, t, _)) = a {
                    assert!(seen.insert(t), "step {step}: the thing {t} is counted twice");
                    count("counts", true);
                }
            }
        }
        // After each step both say the same about everything.
        for m in (0..8).map(mark) {
            assert!((links.looks(&m, now), links.waits(&m, now)) == model.peek(&m, now), "step {step}: {m}");
        }
        for s in (0..3).map(session) {
            assert!(links.asked_by(&s, now) == model.asked_by(&s, now), "step {step}: asked by {s}");
        }
        for k in (0..12).map(key) {
            assert!(links.thing(&k, now).copied() == model.thing(&k, now), "step {step}: {k}");
        }
    }
    assert!(worked.len() == 7 && worked.values().all(|often| *often >= 30), "too seldom: {worked:?}");
}
