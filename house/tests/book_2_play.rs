//! A play by chance for `house::book_2`, against a small and slow model of its description.

mod books;

use books::{a_bad, base_written, key_id, mark};
use decisions::answer::{self, Decision, Question};
use house::book_2::{Book, New, Signed, Took};
use house::home::{is_id, is_name};
use house::written::{Key, Person, Session, Written};
use std::collections::BTreeMap;

const DAY: u64 = 86_400_000;
const MAX_MOMENT: u64 = 9_007_199_254_740_991;

fn valid_mark(mark: &str) -> bool {
    mark.len() == 64 && mark.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn valid_pass(passkey: &str) -> bool {
    !passkey.is_empty() && passkey.len() <= 2048 && passkey.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

fn valid_key_id(id: &str) -> bool {
    let b = id.as_bytes();
    if !(2..=171).contains(&b.len()) || !b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-' || *c == b'_') {
        return false;
    }
    match b.len() % 4 {
        1 => false,
        2 => matches!(b.last(), Some(b'A') | Some(b'Q') | Some(b'g') | Some(b'w')),
        3 => matches!(
            b.last(),
            Some(
                b'A' | b'E'
                    | b'I'
                    | b'M'
                    | b'Q'
                    | b'U'
                    | b'Y'
                    | b'c'
                    | b'g'
                    | b'k'
                    | b'o'
                    | b's'
                    | b'w'
                    | b'0'
                    | b'4'
                    | b'8'
            )
        ),
        _ => true,
    }
}

/// Whether this key can come into the book.
fn takes_form(w: &Written, person: &str, name: Option<&str>, key: &str, passkey: &str) -> bool {
    if !is_id(person) || !valid_key_id(key) || !valid_pass(passkey) {
        return false;
    }
    name.is_none_or(is_name) && !w.people.iter().any(|p| p.keys.iter().any(|k| k.id == key))
}

fn set_passkey(w: &mut Written, person: &str, key: &str, passkey: &str) {
    for p in w.people.iter_mut().filter(|p| p.id == person) {
        for k in p.keys.iter_mut().filter(|k| k.id == key) {
            k.passkey = passkey.into();
        }
    }
}

struct Model {
    w: Written,
    sure: bool,
}

impl Model {
    fn now(&self) -> Option<u64> {
        self.sure.then_some(self.w.latest)
    }

    fn moment(&self, s: &Session) -> answer::Moment {
        let p = self.w.people.iter().find(|p| p.id == s.person);
        answer::Moment {
            time: self.w.latest,
            session: Some(answer::Session { began: s.began, last_used: s.last_used, closed: false }),
            key_taken_away: p.is_none_or(|p| !p.keys.iter().any(|k| k.id == s.key)),
            from_us: true,
            is_owner: p.is_some_and(|p| p.owner),
            last_yes: Some(s.last_yes),
        }
    }

    fn time(&mut self, machine: Option<u64>) -> Option<u64> {
        let right = machine.filter(|m| *m <= MAX_MOMENT && self.w.latest.saturating_sub(*m) <= 300_000);
        self.sure = right.is_some();
        if let Some(m) = right {
            self.w.latest = self.w.latest.max(m);
        }
        right.map(|_| self.w.latest)
    }

    fn begins(&mut self, mark: &str, person: &str, key: &str, passkey: &str, before: Option<&str>) -> bool {
        let Some(now) = self.now() else { return false };
        if !valid_mark(mark) || !valid_pass(passkey) || self.w.sessions.iter().any(|s| s.mark == mark) {
            return false;
        }
        if !self.w.people.iter().any(|p| p.id == person && p.keys.iter().any(|k| k.id == key)) {
            return false;
        }
        if let Some(b) = before {
            self.w.sessions.retain(|s| s.mark != b);
        }
        self.w.sessions.push(Session {
            mark: mark.into(),
            person: person.into(),
            key: key.into(),
            began: now,
            last_used: now,
            last_yes: now,
        });
        set_passkey(&mut self.w, person, key, passkey);
        if self.w.sessions.iter().filter(|s| s.person == person).count() > 16 {
            let mut victim: Option<usize> = None;
            for (i, s) in self.w.sessions.iter().enumerate() {
                if s.person == person && s.mark != mark && victim.is_none_or(|v| s.began < self.w.sessions[v].began) {
                    victim = Some(i);
                }
            }
            self.w.sessions.remove(victim.unwrap());
        }
        true
    }

    fn adds(&mut self, person: &str, name: Option<&str>, handle: [u8; 16], key: &str, passkey: &str) -> bool {
        let Some(now) = self.now() else { return false };
        if !takes_form(&self.w, person, name, key, passkey) {
            return false;
        }
        match self.w.people.iter().position(|p| p.id == person) {
            Some(i) => {
                let p = &mut self.w.people[i];
                if p.handle != handle || p.keys.len() >= 8 {
                    return false;
                }
                p.keys.push(Key { id: key.into(), made: now, passkey: passkey.into() });
                if let Some(n) = name {
                    p.name = n.into();
                }
            }
            None => {
                let Some(n) = name else { return false };
                if self.w.people.len() >= 16 || self.w.people.iter().any(|p| p.handle == handle) {
                    return false;
                }
                let owner = self.w.people.is_empty();
                self.w.people.push(Person {
                    id: person.into(),
                    name: n.into(),
                    handle,
                    owner,
                    rooms: None,
                    keys: vec![Key { id: key.into(), made: now, passkey: passkey.into() }],
                });
            }
        }
        true
    }

    fn owner_again(&mut self, person: &str, name: Option<&str>, handle: [u8; 16], key: &str, passkey: &str) -> bool {
        let Some(now) = self.now() else { return false };
        if !takes_form(&self.w, person, name, key, passkey) {
            return false;
        }
        let Some(i) = self.w.people.iter().position(|p| p.id == person) else { return false };
        if !self.w.people[i].owner || self.w.people[i].handle != handle {
            return false;
        }
        let p = &mut self.w.people[i];
        p.keys = vec![Key { id: key.into(), made: now, passkey: passkey.into() }];
        if let Some(n) = name {
            p.name = n.into();
        }
        self.w.sessions.clear();
        self.w.new_owner_key = Some(now);
        true
    }

    fn takes_key(&mut self, person: &str, key: &str) -> Option<Took> {
        self.now()?;
        let Some(i) = self.w.people.iter().position(|p| p.id == person) else { return Some(Took::NotThere) };
        if !self.w.people[i].keys.iter().any(|k| k.id == key) {
            return Some(Took::NotThere);
        }
        if self.w.people[i].owner && self.w.people[i].keys.len() == 1 {
            return Some(Took::LastOfTheOwner);
        }
        self.w.people[i].keys.retain(|k| k.id != key);
        self.w.sessions.retain(|s| s.key != key);
        Some(Took::Taken)
    }

    fn said_yes(&mut self, mark: &str, key: &str, passkey: &str) -> bool {
        let Some(now) = self.now() else { return false };
        let Some(s) = self.w.sessions.iter().find(|s| s.mark == mark).cloned() else { return false };
        let has_key = self.w.people.iter().any(|p| p.id == s.person && p.keys.iter().any(|k| k.id == key));
        let is_open = answer::may_answer(Some(Question::Home), self.moment(&s)) == Decision::Answer;
        if !has_key || !is_open || !valid_pass(passkey) {
            return false;
        }
        set_passkey(&mut self.w, &s.person, key, passkey);
        for s in self.w.sessions.iter_mut().filter(|s| s.mark == mark) {
            (s.last_yes, s.last_used) = (now, now);
        }
        true
    }

    fn ends(&mut self, mark: &str) -> bool {
        let before = self.w.sessions.len();
        if self.sure {
            self.w.sessions.retain(|s| s.mark != mark);
        }
        self.w.sessions.len() < before
    }

    fn writes_down(&mut self, mark: &str) -> bool {
        if !self.sure {
            return false;
        }
        let Some(s) = self.w.sessions.iter().find(|s| s.mark == mark).cloned() else { return false };
        let Some(written) = answer::what_is_written_down(self.moment(&s)) else { return false };
        if written.closed {
            self.w.sessions.retain(|x| x.mark != mark);
            return true;
        }
        for x in &mut self.w.sessions {
            if x.mark == mark {
                x.last_used = written.last_used.max(x.last_used).min(self.w.latest);
            }
        }
        false
    }
}

struct Rand(u64);

impl Rand {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn pick_person(m: &Model, rng: &mut Rand) -> String {
    if m.w.people.is_empty() || rng.below(6) == 0 {
        return format!("person-{}", rng.below(20));
    }
    m.w.people[rng.below(m.w.people.len() as u64) as usize].id.clone()
}

fn pick_key(m: &Model, rng: &mut Rand, bad: bool) -> String {
    if bad && rng.below(4) == 0 {
        return match rng.below(4) {
            0 => String::from("A"),
            1 => String::from("AB"),
            2 => "A".repeat(172),
            _ => String::from("AAAAA"),
        };
    }
    let all: Vec<&str> = m.w.people.iter().flat_map(|p| p.keys.iter().map(|k| k.id.as_str())).collect();
    if !all.is_empty() && rng.below(3) > 0 {
        String::from(all[rng.below(all.len() as u64) as usize])
    } else {
        key_id(9000 + rng.below(100))
    }
}

fn pick_mark(m: &Model, rng: &mut Rand) -> String {
    match rng.below(20) {
        0 => String::from("short"),
        1 => "g".repeat(64),
        2 => "a".repeat(63),
        3..12 if !m.w.sessions.is_empty() => m.w.sessions[rng.below(m.w.sessions.len() as u64) as usize].mark.clone(),
        _ => mark(rng.below(200) as u8),
    }
}

fn pick_pass(rng: &mut Rand) -> String {
    match rng.below(12) {
        0 => String::new(),
        1 => "x".repeat(2049),
        2 => String::from("p\u{7f}"),
        _ => format!("pass-{}", rng.below(1000)),
    }
}

/// Mostly a key that fits this person, and now and then something about it is wrong.
fn pick_new(m: &Model, rng: &mut Rand, fresh: &mut u64, person: &str) -> (Option<String>, [u8; 16], String, String) {
    let is_known = m.w.people.iter().find(|p| p.id == person);
    let name = match rng.below(10) {
        0..4 if is_known.is_some() => None,
        0 => None,
        1 => Some(a_bad(is_name)),
        _ => Some(["ada", "bert", "carl", "dora", "emil", "fina"][rng.below(6) as usize].to_owned()),
    };
    let handle = match is_known {
        Some(p) if rng.below(8) > 0 => p.handle,
        _ if rng.below(8) == 0 => m.w.people[rng.below(m.w.people.len() as u64) as usize].handle,
        _ => rng.next().to_be_bytes().repeat(2).try_into().unwrap(),
    };
    *fresh += 1;
    let key = if rng.below(8) == 0 { pick_key(m, rng, true) } else { key_id(*fresh) };
    (name, handle, key, pick_pass(rng))
}

#[test]
fn ten_thousand_steps_against_the_model() {
    let start = base_written();
    let mut book = Book::new(start.clone());
    let mut model = Model { w: start, sure: false };
    let mut rng = Rand(0x2545_F491_4F6C_DD1D);
    let mut fresh = 1000u64;
    // How often something has worked. A play in which almost nothing works shows nothing.
    let mut worked: BTreeMap<&str, u32> = BTreeMap::new();
    for step in 0..10_000u64 {
        let (mark, person) = (pick_mark(&model, &mut rng), pick_person(&model, &mut rng));
        // Mostly the key is one of the person whom it is about.
        let his: Vec<String> =
            model.w.people.iter().filter(|p| p.id == person).flat_map(|p| &p.keys).map(|k| k.id.clone()).collect();
        let key = match his.len() as u64 {
            count @ 1.. if rng.below(4) > 0 => his[rng.below(count) as usize].clone(),
            _ => pick_key(&model, &mut rng, true),
        };
        let passkey = pick_pass(&mut rng);
        let (what, is_same, has_worked) = match rng.below(100) {
            0..12 => {
                let machine = match rng.below(10) {
                    0 => None,
                    1 => Some(model.w.latest.saturating_sub(300_001 + rng.below(10_000))),
                    2 => Some(model.w.latest),
                    3 => Some(model.w.latest + 31 * DAY),
                    _ => Some(model.w.latest + rng.below(2 * DAY)),
                };
                let (a, b) = (book.time(machine), model.time(machine));
                ("time", a == b, a.is_some())
            }
            12..35 => {
                let before = match rng.below(4) {
                    0 => Some(pick_mark(&model, &mut rng)),
                    1 => Some(mark.clone()),
                    _ => None,
                };
                let signed = Signed { mark: &mark, person: &person, key: &key, passkey: &passkey };
                let a = book.begins(signed, before.as_deref());
                ("begins", a == model.begins(&mark, &person, &key, &passkey, before.as_deref()), a)
            }
            35..60 => {
                let is_again = rng.below(12) == 0;
                // The machine mostly asks for the owner, and for somebody else it is always a no.
                let owner = model.w.people.iter().find(|p| p.owner).map(|p| p.id.clone());
                let person = owner.filter(|_| is_again && rng.below(4) > 0).unwrap_or(person);
                let (name, handle, key, passkey) = pick_new(&model, &mut rng, &mut fresh, &person);
                let new = New { person: &person, name: name.as_deref(), handle, key: &key, passkey: &passkey };
                if is_again {
                    let a = book.owner_again(new);
                    ("owner_again", a == model.owner_again(&person, name.as_deref(), handle, &key, &passkey), a)
                } else {
                    let a = book.adds(new);
                    ("adds", a == model.adds(&person, name.as_deref(), handle, &key, &passkey), a)
                }
            }
            60..70 => {
                let a = book.takes_key(&person, &key);
                ("takes_key", a == model.takes_key(&person, &key), a == Some(Took::Taken))
            }
            70..80 => {
                // The key belongs to the person of the session, or it is any key at all.
                let of_session = model.w.sessions.iter().find(|s| s.mark == mark).map(|s| s.key.clone());
                let key = of_session.filter(|_| rng.below(4) > 0).unwrap_or(key);
                let a = book.said_yes(&book.finds(Some(&mark), true), &key, &passkey);
                ("said_yes", a == model.said_yes(&mark, &key, &passkey), a)
            }
            80..85 => {
                let a = book.ends(&mark);
                ("ends", a == model.ends(&mark), a)
            }
            _ => {
                let a = book.writes_down(&book.finds(Some(&mark), true));
                ("writes_down", a == model.writes_down(&mark), a)
            }
        };
        assert!(is_same, "step {step}: {what} gave {has_worked}, and the model says something else");
        *worked.entry(what).or_default() += u32::from(has_worked);
        assert!(book.written() == &model.w, "step {step}: the book and the model differ after {what}");
        let w = book.written();
        assert!(w.people.iter().filter(|p| p.owner).count() == 1, "step {step}: owners after {what}");
        if step % 10 == 0 {
            // What the house writes down it can read again. So no step leads to a book that the next start refuses.
            assert!(Written::read(&w.write()).as_ref() == Ok(w), "step {step}: the text of the book");
        }
    }
    assert!(worked.len() == 8 && worked.values().all(|often| *often >= 20), "too seldom: {worked:?}");
}
