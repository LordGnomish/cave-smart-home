//! Tests for `house::link`, written from the card description alone.

use house::heard::Moment;
use house::link::{Asked, Links, No, Open, Waits, Whom};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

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

// A T that counts its drops, so a dead link is seen to drop its T. It has no Debug.
struct Tok(Arc<AtomicU64>);
impl Drop for Tok {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

fn whole_way(whom: Whom, machine: bool) {
    let mut links = Links::<u64>::new();
    let (m, k, s, p, d, nm) = (mark(1), key(1), session(1), person(1), digits(1), name(0));
    let made = if machine {
        let n = if matches!(whom, Whom::Owner(_)) { Some(nm.as_str()) } else { None };
        links.makes_at_the_machine(&m, whom.clone(), n, 1000)
    } else {
        links.makes(&m, whom.clone(), &nm, &s, 1000)
    };
    assert_eq!(made, Ok(()), "make");
    let open_name = if !machine || matches!(whom, Whom::Owner(_)) { Some(nm.clone()) } else { None };
    assert_eq!(links.looks(&m, 1000), Some(Open { whom: whom.clone(), name: open_name.clone() }), "looks while open");
    assert_eq!(links.waits(&m, 1000), None, "waits while open");
    links.went_wrong(&m, 1001);
    assert!(links.looks(&m, 1002).is_some(), "one wrong try keeps it open");
    if machine {
        assert!(links.asked_by(&s, 1000).is_empty(), "a link from the machine is in no list");
    } else {
        assert_eq!(
            links.asked_by(&s, 1000),
            vec![Asked { whom: whom.clone(), name: open_name, waits: None }],
            "asked_by while open"
        );
    }
    assert!(links.thing(&k, 1000).is_none() && links.counts(&k, 1000).is_none(), "thing and counts before brings");
    let bn = if matches!(whom, Whom::First) { Some(nm.as_str()) } else { None };
    let bd = if machine { None } else { Some(d.as_str()) };
    assert_eq!(links.brings(&m, &k, 42, bn, bd, 2000), Ok(()), "brings");
    let w = Waits { digits: if machine { None } else { Some(d.clone()) }, accepted: machine };
    assert_eq!(links.waits(&m, 2000), Some(w.clone()), "waits after brings");
    assert_eq!(links.looks(&m, 2000), None, "looks after brings");
    if !machine {
        assert_eq!(
            links.asked_by(&s, 2000),
            vec![Asked { whom: whom.clone(), name: Some(nm.clone()), waits: Some(w) }],
            "asked_by while waiting"
        );
        assert_eq!(links.accepts(&s, &p, &d, 3000), Ok(()), "accepts");
        assert_eq!(links.waits(&m, 3000), Some(Waits { digits: Some(d.clone()), accepted: true }), "accepted");
        assert_eq!(links.accepts(&s, &p, &d, 3100), Ok(()), "the same digits again are Ok");
    }
    assert_eq!(links.thing(&k, 3000).copied(), Some(42), "thing while accepted");
    let b = links.counts(&k, 3000).expect("counts while accepted");
    assert!(b.whom == whom && b.name == Some(nm.clone()) && b.thing == 42, "brought fields");
    assert!(b.session == if machine { None } else { Some(s.clone()) }, "brought session");
    assert!(links.thing(&k, 3000).is_none() && links.counts(&k, 3000).is_none(), "thing and counts after counts");
    assert_eq!(links.looks(&m, 3000), None, "looks after counts");
    assert_eq!(links.waits(&m, 3000), None, "waits after counts");
    if !machine {
        assert!(links.asked_by(&s, 3000).is_empty(), "asked_by after counts");
    }
    assert_eq!(links.brings(&m, &key(2), 7, None, None, 3000), Err(No::Dead), "brings on a gone link");
}

#[test]
fn the_whole_way_of_each_kind_of_link() {
    whole_way(Whom::New(person(1)), false);
    whole_way(Whom::Person(person(1)), false);
    whole_way(Whom::First, true);
    whole_way(Whom::Owner(person(1)), true);
}

struct Ctx {
    links: Links<u64>,
    m: String,
    k: String,
    s: String,
    p: String,
    d: String,
}

fn setup(state: &str) -> Ctx {
    let mut links = Links::<u64>::new();
    let (m, k, s, p, d) = (mark(1), key(1), session(1), person(1), digits(1));
    if state != "not-there" {
        links.makes(&m, Whom::New(p.clone()), "mira", &s, 1000).unwrap();
    }
    if matches!(state, "waiting" | "accepted" | "done") {
        links.brings(&m, &k, 5, None, Some(&d), 2000).unwrap();
    }
    if matches!(state, "accepted" | "done") {
        links.accepts(&s, &p, &d, 3000).unwrap();
    }
    if state == "done" {
        links.counts(&k, 4000).unwrap();
    }
    if state == "dead" {
        for i in 0..5u64 {
            links.went_wrong(&m, 1000 + i);
        }
    }
    Ctx { links, m, k, s, p, d }
}

#[test]
fn state_table() {
    for state in ["not-there", "open", "waiting", "accepted", "done", "dead"] {
        let mut c = setup(state);
        let want_looks = if state == "open" {
            Some(Open { whom: Whom::New(c.p.clone()), name: Some("mira".to_owned()) })
        } else {
            None
        };
        let want_waits = match state {
            "waiting" => Some(Waits { digits: Some(c.d.clone()), accepted: false }),
            "accepted" => Some(Waits { digits: Some(c.d.clone()), accepted: true }),
            _ => None,
        };
        let want_asked = match state {
            "open" | "waiting" | "accepted" => {
                vec![Asked { whom: Whom::New(c.p.clone()), name: Some("mira".to_owned()), waits: want_waits.clone() }]
            }
            _ => vec![],
        };
        assert_eq!(c.links.looks(&c.m, 5000), want_looks, "state {state}: looks");
        assert_eq!(c.links.waits(&c.m, 5000), want_waits, "state {state}: waits");
        assert_eq!(
            c.links.thing(&c.k, 5000).copied(),
            if state == "accepted" { Some(5) } else { None },
            "state {state}: thing"
        );
        assert_eq!(c.links.asked_by(&c.s, 5000), want_asked, "state {state}: asked_by");
        let got = c.links.counts(&c.k, 5000);
        if state == "accepted" {
            let b = got.expect("counts while accepted");
            assert!(
                b.whom == Whom::New(c.p.clone())
                    && b.name == Some("mira".to_owned())
                    && b.thing == 5
                    && b.session == Some(c.s.clone()),
                "state accepted: counts fields"
            );
        } else {
            assert!(got.is_none(), "state {state}: counts");
        }
        let mut c = setup(state);
        assert_eq!(
            c.links.accepts(&c.s, &c.p, &c.d, 5000),
            match state {
                "waiting" | "accepted" => Ok(()),
                _ => Err(No::Dead),
            },
            "state {state}: accepts"
        );
        if state == "open" {
            assert!(c.links.looks(&c.m, 5000).is_some(), "state open: accepts leaves it open");
        }
        let mut c = setup(state);
        c.links.went_wrong(&c.m, 5000);
        match state {
            "open" => assert!(c.links.looks(&c.m, 5000).is_some(), "state open: one wrong try keeps it open"),
            "waiting" | "accepted" => assert!(
                c.links.waits(&c.m, 5000).is_some(),
                "state {state}: a wrong try on a waiting link does nothing"
            ),
            _ => assert!(
                c.links.looks(&c.m, 5000).is_none() && c.links.waits(&c.m, 5000).is_none(),
                "state {state}: a wrong try does nothing"
            ),
        }
        assert_eq!(
            c.links.brings(&c.m, &key(2), 9, None, Some(&c.d), 5000),
            if state == "open" { Ok(()) } else { Err(No::Dead) },
            "state {state}: brings"
        );
        let mut c = setup(state);
        c.links.refuses(&c.p);
        assert!(
            c.links.asked_by(&c.s, 5000).is_empty()
                && c.links.looks(&c.m, 5000).is_none()
                && c.links.waits(&c.m, 5000).is_none(),
            "state {state}: refuses ends it"
        );
        let mut c = setup(state);
        c.links.session_ended(&c.s);
        assert!(
            c.links.asked_by(&c.s, 5000).is_empty() && c.links.waits(&c.m, 5000).is_none(),
            "state {state}: session_ended ends it"
        );
    }
}

/// It is there one millisecond before its end, and not at its end any more.
fn lives_until(end: Moment, is_there: impl Fn(Moment) -> bool, what: &str) {
    assert!(is_there(end - 1), "{what}: there just before {end}");
    assert!(!is_there(end), "{what}: gone at {end}");
}

#[test]
fn times_and_largest_moment() {
    let (m, s, new) = (mark(1), session(1), Whom::New(person(1)));
    let mut l = Links::<u64>::new();
    l.makes(&m, new.clone(), "mira", &s, 1000).unwrap();
    lives_until(301_000, |now| l.looks(&m, now).is_some(), "an open link of the owner");
    lives_until(301_000, |now| !l.asked_by(&s, now).is_empty(), "the same link in the list of its session");

    let mut l = Links::<u64>::new();
    l.makes_at_the_machine(&m, Whom::First, None, 2000).unwrap();
    lives_until(602_000, |now| l.looks(&m, now).is_some(), "an open link from the machine");

    for (came, what) in [(10, "brought early"), (299_999, "brought in the last moment")] {
        let mut l = Links::<u64>::new();
        l.makes(&m, new.clone(), "mira", &s, 0).unwrap();
        l.brings(&m, &key(1), 1, None, Some("123456"), came).unwrap();
        lives_until(came + 120_000, |now| l.waits(&m, now).is_some(), what);
        l.accepts(&s, &person(1), "123456", came + 1000).unwrap();
        assert_eq!(l.accepts(&s, &person(1), "123456", came + 100_000), Ok(()), "{what}: the same digits twice");
        lives_until(came + 121_000, |now| l.waits(&m, now).is_some(), "accepted, and not longer after a second yes");
    }

    let mut l = Links::<u64>::new();
    l.makes_at_the_machine(&m, Whom::Owner(person(1)), Some("mira"), 0).unwrap();
    l.brings(&m, &key(2), 2, None, None, 5).unwrap();
    assert_eq!(l.waits(&m, 5), Some(Waits { digits: None, accepted: true }), "a machine link is accepted at once");
    lives_until(120_005, |now| l.waits(&m, now).is_some(), "an accepted link from the machine");

    let mut l = Links::<u64>::new();
    l.makes(&m, new, "mira", &s, Moment::MAX - 300_000).unwrap();
    lives_until(Moment::MAX, |now| l.looks(&m, now).is_some(), "a link that ends at the largest moment");
    for n in 2..4 {
        assert_eq!(l.makes(&mark(n), Whom::New(person(n)), "olga", &s, Moment::MAX), Ok(()), "nothing stops there");
        let _ = (l.looks(&mark(n), Moment::MAX), l.asked_by(&s, Moment::MAX));
    }
}

#[test]
fn wrong_tries() {
    let mut l = Links::<u64>::new();
    let m = mark(1);
    l.makes(&m, Whom::New(person(1)), "mira", &session(1), 1000).unwrap();
    for i in 0..4u64 {
        l.went_wrong(&m, 1000 + i);
    }
    assert!(l.looks(&m, 1005).is_some(), "four wrong tries: still open");
    l.brings(&m, &key(1), 1, None, Some("123456"), 1006).unwrap();
    l.went_wrong(&m, 1007);
    assert!(l.waits(&m, 1007).is_some(), "a wrong try on a waiting link does nothing");

    let mut l = Links::<u64>::new();
    let m = mark(2);
    l.makes(&m, Whom::New(person(2)), "olga", &session(1), 1000).unwrap();
    for i in 0..5u64 {
        l.went_wrong(&m, 1000 + i);
    }
    assert!(l.looks(&m, 1006).is_none(), "five wrong tries: dead");
    assert!(l.asked_by(&session(1), 1006).is_empty(), "a dead link is in no list");
    assert_eq!(
        l.makes(&mark(3), Whom::New(person(3)), "peter", &session(1), 1007),
        Ok(()),
        "the place of the dead link is free"
    );
}

#[test]
fn wrong_digits_and_same_digits() {
    let mut l = Links::<u64>::new();
    let (m, k, s, p) = (mark(1), key(1), session(1), person(1));
    l.makes(&m, Whom::New(p.clone()), "mira", &s, 1000).unwrap();
    l.brings(&m, &k, 7, None, Some("123456"), 2000).unwrap();
    assert_eq!(l.accepts(&s, &p, "654321", 3000), Err(No::Dead), "other digits while waiting");
    assert!(l.waits(&m, 3000).is_none() && l.looks(&m, 3000).is_none(), "dead for wait and looks");
    assert!(l.thing(&k, 3000).is_none() && l.counts(&k, 3000).is_none(), "dead for thing and counts");

    let mut l = Links::<u64>::new();
    l.makes(&m, Whom::New(p.clone()), "mira", &s, 1000).unwrap();
    l.brings(&m, &k, 8, None, Some("123456"), 2000).unwrap();
    l.accepts(&s, &p, "123456", 2500).unwrap();
    assert_eq!(l.thing(&k, 2600).copied(), Some(8), "thing while accepted");
    assert_eq!(l.accepts(&s, &p, "654321", 3000), Err(No::Dead), "other digits while accepted");
    assert!(
        l.thing(&k, 3000).is_none() && l.counts(&k, 3000).is_none() && l.waits(&m, 3000).is_none(),
        "dead for thing, counts and wait"
    );
}

#[test]
fn other_session_changes_nothing() {
    let mut l = Links::<u64>::new();
    let (m, k, sa, sb, p) = (mark(1), key(1), session(1), session(2), person(1));
    l.makes(&m, Whom::New(p.clone()), "mira", &sa, 1000).unwrap();
    l.brings(&m, &k, 9, None, Some("123456"), 2000).unwrap();
    assert_eq!(l.accepts(&sb, &p, "123456", 3000), Err(No::Dead), "another session cannot accept");
    l.session_ended(&sb);
    assert_eq!(
        l.waits(&m, 3000),
        Some(Waits { digits: Some("123456".to_owned()), accepted: false }),
        "nothing changed"
    );
    assert!(l.asked_by(&sb, 3000).is_empty(), "another session sees nothing");
    assert_eq!(l.accepts(&sa, &p, "123456", 3000), Ok(()), "the own session accepts");
    assert_eq!(l.waits(&m, 3000), Some(Waits { digits: Some("123456".to_owned()), accepted: true }), "accepted now");
    l.refuses(&p);
    assert!(l.waits(&m, 3000).is_none(), "a refuse ends it, whichever session of the owner says it");
    l.makes(&m, Whom::Person(p.clone()), "olga", &sa, 4000).unwrap();
    l.refuses(&p);
    assert!(l.looks(&m, 4000).is_none(), "an open link is refused too");
    l.makes_at_the_machine(&mark(9), Whom::Owner(p.clone()), Some("olga"), 4000).unwrap();
    l.refuses(&p);
    assert!(l.looks(&mark(9), 4000).is_some(), "a link from the machine is not refused");
    l.makes(&m, Whom::Person(p.clone()), "olga", &sa, 4000).unwrap();
    l.brings(&m, &key(2), 1, None, Some("222222"), 4100).unwrap();
    l.session_ended(&sa);
    assert!(
        l.waits(&m, 4200).is_none() && l.thing(&key(2), 4200).is_none(),
        "session_ended ends a waiting link and its thing"
    );
}

#[test]
fn four_links_and_many() {
    let mut l = Links::<u64>::new();
    let s = session(1);
    for i in 0..4u64 {
        assert_eq!(l.makes(&mark(i), Whom::New(person(i)), "mira", &s, 1000 + i), Ok(()), "link {i} is made");
    }
    assert_eq!(l.makes(&mark(9), Whom::New(person(9)), "mira", &s, 2000), Err(No::Many), "a fifth link is Many");
    for i in 0..4u64 {
        assert!(l.looks(&mark(i), 2000).is_some(), "the four are as before: {i}");
    }
    assert_eq!(
        l.makes(&mark(10), Whom::New(person(0)), "olga", &s, 2100),
        Ok(()),
        "a new link for the same id is no fifth"
    );
    assert!(l.looks(&mark(0), 2100).is_none() && l.looks(&mark(10), 2100).is_some(), "the old link for the id ended");
    assert_eq!(l.asked_by(&s, 2100).len(), 4, "still four links");
    assert_eq!(
        l.makes(&mark(11), Whom::Person(person(0)), "mira", &session(2), 2200),
        Ok(()),
        "the same id from another session"
    );
    assert!(l.looks(&mark(10), 2200).is_none(), "whoever asked for the old one, it ends");
    assert_eq!(l.asked_by(&session(2), 2200).len(), 1, "the other session sees its own");
    l.went_wrong(&mark(1), 301_002);
    assert_eq!(
        l.makes(&mark(12), Whom::New(person(12)), "peter", &s, 301_002),
        Ok(()),
        "a place is free again after one died"
    );
    assert!(l.looks(&mark(12), 301_002).is_some(), "the new link lives");
}

#[test]
fn machine_link_ends_all_others() {
    let dropped = Arc::new(AtomicU64::new(0));
    let mut l = Links::<Tok>::new();
    let s = session(1);
    l.makes_at_the_machine(&mark(0), Whom::First, None, 900).unwrap();
    l.makes(&mark(1), Whom::New(person(1)), "mira", &s, 1000).unwrap();
    l.brings(&mark(1), &key(1), Tok(dropped.clone()), None, Some("123456"), 2000).unwrap();
    l.makes(&mark(2), Whom::New(person(2)), "olga", &s, 1000).unwrap();
    l.brings(&mark(2), &key(2), Tok(dropped.clone()), None, Some("222222"), 2000).unwrap();
    l.accepts(&s, &person(2), "222222", 3000).unwrap();
    l.makes_at_the_machine(&mark(3), Whom::Owner(person(9)), Some("boss"), 4000).unwrap();
    assert!(l.looks(&mark(0), 4000).is_none(), "the older machine link ended");
    assert!(l.looks(&mark(1), 4000).is_none() && l.looks(&mark(2), 4000).is_none(), "the session links ended");
    assert!(l.waits(&mark(1), 4000).is_none() && l.waits(&mark(2), 4000).is_none(), "waiting and accepted are gone");
    assert!(
        l.thing(&key(1), 4000).is_none() && l.thing(&key(2), 4000).is_none() && l.counts(&key(2), 4000).is_none(),
        "things are gone"
    );
    assert!(l.asked_by(&s, 4000).is_empty(), "no list");
    assert!(l.looks(&mark(3), 4000).is_some(), "the new machine link is open");
    assert_eq!(dropped.load(Ordering::Relaxed), 2, "the T of the ended links is dropped");
    assert!(
        l.looks(&mark(3), 4000 + 599_999).is_some() && l.looks(&mark(3), 4000 + 600_000).is_none(),
        "it lives 600000"
    );

    let dropped = Arc::new(AtomicU64::new(0));
    let mut l = Links::<Tok>::new();
    l.makes_at_the_machine(&mark(5), Whom::Owner(person(1)), Some("mira"), 0).unwrap();
    l.brings(&mark(5), &key(5), Tok(dropped.clone()), None, None, 1).unwrap();
    l.went_wrong(&mark(9), 120_002);
    assert_eq!(dropped.load(Ordering::Relaxed), 1, "the T is dropped when the link dies by its time");
}

#[test]
fn forms_are_form_and_change_nothing() {
    let (s, form) = (session(1), Err(No::Form));
    let (new, person_1, owner) = (Whom::New(person(1)), Whom::Person(person(1)), Whom::Owner(person(1)));
    let (large, with_g) = ("A".repeat(64), "g".repeat(64));

    let mut l = Links::<u64>::new();
    l.makes(&mark(1), Whom::New(person(7)), "olga", &s, 1000).unwrap();
    for (what, m, whom, name, session) in [
        ("whom is the first", mark(2), Whom::First, "mira", &s),
        ("whom is the owner", mark(2), owner.clone(), "mira", &s),
        ("an empty mark", String::new(), new.clone(), "mira", &s),
        ("a mark with g", with_g, new.clone(), "mira", &s),
        ("a mark in large letters", large, new.clone(), "mira", &s),
        ("a mark that a living link has", mark(1), new.clone(), "mira", &s),
        ("an empty id", mark(2), Whom::New(String::new()), "mira", &s),
        ("an empty name", mark(2), new.clone(), "", &s),
        ("a session of another form", mark(2), new.clone(), "mira", &"short".to_owned()),
    ] {
        assert_eq!(l.makes(&m, whom, name, session, 1000), form, "makes: {what}");
        assert_eq!(l.asked_by(&s, 1000).len(), 1, "makes: {what}: nothing has changed");
    }
    for (what, m, whom, name) in [
        ("whom is somebody", mark(2), person_1, None),
        ("whom is somebody new", mark(2), new.clone(), Some("mira")),
        ("the first with a name", mark(2), Whom::First, Some("mira")),
        ("the owner without a name", mark(2), owner.clone(), None),
        ("an empty id", mark(2), Whom::Owner(String::new()), Some("mira")),
        ("an id with a space", mark(2), Whom::Owner("person 1".to_owned()), Some("mira")),
        ("an empty name", mark(2), owner.clone(), Some("")),
        ("a mark that a living link has", mark(1), Whom::First, None),
    ] {
        assert_eq!(l.makes_at_the_machine(&m, whom, name, 1000), form, "machine: {what}");
        assert_eq!(l.asked_by(&s, 1000).len(), 1, "machine: {what}: nothing has changed");
    }

    let (open, taken, m, digits) = (mark(3), key(9), mark(1), Some("123456"));
    l.makes(&open, Whom::New(person(3)), "mira", &s, 1000).unwrap();
    l.brings(&m, &taken, 1, None, Some("111111"), 2000).unwrap();
    for (what, m, key, name, digits) in [
        ("an empty mark", "", key(1), None, digits),
        ("a key of one sign", open.as_str(), "k".to_owned(), None, digits),
        ("a key that is too long", &open, "k".repeat(172), None, digits),
        ("a key with another sign", &open, "key!".to_owned(), None, digits),
        ("a key that a living link has", &open, taken.clone(), None, digits),
        ("a name for a link that has one", &open, key(1), Some("mira"), digits),
        ("no digits", &open, key(1), None, None),
        ("five digits", &open, key(1), None, Some("12345")),
        ("seven digits", &open, key(1), None, Some("1234567")),
        ("a letter among the digits", &open, key(1), None, Some("12345a")),
    ] {
        assert_eq!(l.brings(m, &key, 1, name, digits, 2000), form, "brings: {what}");
        assert!(l.looks(&open, 2000).is_some(), "brings: {what}: the link is still open");
    }
    assert_eq!(l.brings(&open, &key(1), 1, None, digits, 2000), Ok(()), "brings: all of it is right");
    for (what, session, person, digits) in [
        ("five digits", s.as_str(), person(3), "12345"),
        ("a letter among the digits", &s, person(3), "12345a"),
        ("an empty id", &s, String::new(), "123456"),
        ("a session of another form", "bad", person(3), "123456"),
    ] {
        assert_eq!(l.accepts(session, &person, digits, 3000), form, "accepts: {what}");
        assert_eq!(l.waits(&open, 3000).map(|waits| waits.accepted), Some(false), "accepts: {what}: it still waits");
    }
    assert_eq!(l.accepts(&s, &person(3), "123456", 3000), Ok(()), "accepts: all of it is right");

    let mut l = Links::<u64>::new();
    l.makes_at_the_machine(&m, Whom::First, None, 1000).unwrap();
    for (what, name, digits) in
        [("no name", None, None), ("an empty name", Some(""), None), ("digits", Some("mira"), Some("123456"))]
    {
        assert_eq!(l.brings(&m, &key(1), 1, name, digits, 2000), form, "the very first person: {what}");
    }
    assert_eq!(l.brings(&m, &key(1), 1, Some("mira"), None, 2000), Ok(()), "the very first person");
}

#[test]
fn asked_by_order_states_and_sessions() {
    let mut l = Links::<u64>::new();
    let (sa, sb) = (session(1), session(2));
    l.makes(&mark(1), Whom::New(person(1)), "mira", &sa, 1000).unwrap();
    l.makes(&mark(2), Whom::Person(person(2)), "olga", &sa, 2000).unwrap();
    l.makes(&mark(3), Whom::New(person(3)), "peter", &sb, 3000).unwrap();
    l.brings(&mark(1), &key(1), 1, None, Some("111111"), 4000).unwrap();
    l.brings(&mark(2), &key(2), 2, None, Some("222222"), 4000).unwrap();
    l.accepts(&sa, &person(2), "222222", 5000).unwrap();
    l.makes(&mark(4), Whom::New(person(4)), "anna", &sa, 6000).unwrap();
    assert_eq!(
        l.asked_by(&sa, 6000),
        vec![
            Asked {
                whom: Whom::New(person(1)),
                name: Some("mira".to_owned()),
                waits: Some(Waits { digits: Some("111111".to_owned()), accepted: false })
            },
            Asked {
                whom: Whom::Person(person(2)),
                name: Some("olga".to_owned()),
                waits: Some(Waits { digits: Some("222222".to_owned()), accepted: true })
            },
            Asked { whom: Whom::New(person(4)), name: Some("anna".to_owned()), waits: None },
        ],
        "the order of making and all three states"
    );
    assert_eq!(
        l.asked_by(&sb, 6000),
        vec![Asked { whom: Whom::New(person(3)), name: Some("peter".to_owned()), waits: None }],
        "only the own session's links"
    );
    l.makes_at_the_machine(&mark(9), Whom::First, None, 7000).unwrap();
    assert!(
        l.asked_by(&sa, 7000).is_empty() && l.asked_by(&sb, 7000).is_empty(),
        "a link from the machine stands in no list"
    );
}

#[test]
fn old_now_never_extends_a_link() {
    let mut l = Links::<u64>::new();
    let (m1, m2, s1, s2) = (mark(1), mark(2), session(1), session(2));
    l.makes(&m1, Whom::New(person(1)), "mira", &s1, 1000).unwrap();
    l.makes(&m2, Whom::New(person(2)), "olga", &s2, 400_000).unwrap();
    assert!(l.looks(&m1, 290_000).is_none(), "looks with an old now: dead at the clamped 400000");
    assert!(
        l.waits(&m1, 290_000).is_none() && l.asked_by(&s1, 290_000).is_empty(),
        "waits and asked_by with an old now"
    );
    assert_eq!(l.brings(&m1, &key(1), 1, None, Some("111111"), 290_000), Err(No::Dead), "brings with an old now");
    l.went_wrong(&m1, 290_000);
    assert!(l.looks(&m2, 690_000).is_some() && l.looks(&m2, 700_000).is_none(), "m2 lives 300000");
    l.makes(&mark(3), Whom::New(person(3)), "peter", &s1, 350_000).unwrap();
    assert!(l.looks(&mark(3), 699_999).is_some() && l.looks(&mark(3), 700_000).is_none(), "born at the clamped now");
    l.brings(&m2, &key(2), 2, None, Some("222222"), 400_100).unwrap();
    assert_eq!(l.accepts(&s2, &person(2), "222222", 300_000), Ok(()), "accepts with an old now");
    assert!(l.waits(&m2, 520_099).is_some() && l.waits(&m2, 520_100).is_none(), "accepted at the clamped now");
    assert_eq!(l.thing(&key(2), 100_000).copied(), Some(2), "thing with an old now");
    assert!(l.counts(&key(2), 100_000).is_some(), "counts with an old now");
}

#[test]
fn debug_shows_only_the_count() {
    let mut l = Links::<Tok>::new();
    l.makes(&mark(1), Whom::New(person(1)), "mira", &session(1), 1000).unwrap();
    l.makes(&mark(2), Whom::New(person(2)), "olga", &session(2), 1000).unwrap();
    l.brings(&mark(1), &key(1), Tok(Arc::new(AtomicU64::new(0))), None, Some("123456"), 2000).unwrap();
    let d = format!("{:?}", l);
    assert!(d.contains('2'), "the count of living links is in the debug: {d}");
    let (m1, p1) = (mark(1), person(1));
    for secret in [m1.as_str(), p1.as_str(), "mira", "key-", "123456"] {
        assert!(!d.contains(secret), "no {secret} in the debug: {d}");
    }
    for i in 0..5u64 {
        l.went_wrong(&mark(2), 3000 + i);
    }
    let d = format!("{:?}", l);
    assert!(d.contains('1') && !d.contains('2'), "the count after one death: {d}");
}
