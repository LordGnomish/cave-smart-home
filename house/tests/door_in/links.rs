//! What a link, a ticket and an address can do at the door, and when they end.

use crate::lab::*;

#[test]
fn link_forms_states_and_expiry_are_enforced() {
    let mut first = Lab::new();
    let link = machine_word();
    assert!(first.door.first(&first.book, &door_says::mark(&link), first.stopwatch));
    let body = json!({ "link": link, "name": null }).to_string();
    first.no("missing first name", "to-bring", &body, None, 400, No::Form);

    let mut home = owner();
    let (_, link) = home.lab.invite(&home.session, None, "States");
    let body = json!({ "link": link, "name": "Extra" }).to_string();
    home.lab.no("extra invitation name", "to-bring", &body, None, 400, No::Form);
    home.lab.no("wait before key", "wait", &json!({ "link": link }).to_string(), None, 403, No::NoLink);

    let unknown = door_says::word([249; 32]);
    for (name, body) in [
        ("look", json!({ "link": unknown }).to_string()),
        ("to-bring", json!({ "link": unknown, "name": null }).to_string()),
        ("wait", json!({ "link": unknown }).to_string()),
    ] {
        home.lab.no("unknown link", name, &body, None, 403, No::NoLink);
    }
    let device = make_device(18, "unknown-link-key");
    let reply = home.lab.try_bring(&unknown, &unknown, &device);
    check(&reply, "unknown bring link", 403, Some(""), &Cookie::Stays, false, Some(No::NoTicket));

    let offer = home.lab.offer(&link, None, &make_device(19, "state-key"));
    home.lab.bring(&link, &offer);
    home.lab.no("look after key", "look", &json!({ "link": link }).to_string(), None, 403, No::NoLink);
    let body = json!({ "link": link, "name": null }).to_string();
    home.lab.no("offer after key", "to-bring", &body, None, 403, No::NoLink);

    let mut old = owner();
    let (_, link) = old.lab.invite(&old.session, None, "Old");
    let offer = old.lab.offer(&link, None, &make_device(20, "old-key"));
    old.lab.advance(300_000);
    old.lab.no("old look", "look", &json!({ "link": link }).to_string(), None, 403, No::NoLink);
    let body = json!({ "link": link, "name": null }).to_string();
    old.lab.no("old offer", "to-bring", &body, None, 403, No::NoLink);
    no_shape(&old.lab.try_bring(&link, &offer.ticket, &offer.device), "old bring", 403);
    old.lab.no("old wait", "wait", &json!({ "link": link }).to_string(), None, 403, No::NoLink);
}

#[test]
fn bring_rejects_bad_tickets_and_known_keys() {
    let mut owner = owner();
    let (_, a) = owner.lab.invite(&owner.session, None, "A");
    let (_, b) = owner.lab.invite(&owner.session, None, "B");
    let (_, c) = owner.lab.invite(&owner.session, None, "C");
    let a_offer = owner.lab.offer(&a, None, &make_device(21, "a-key"));
    let b_offer = owner.lab.offer(&b, None, &make_device(22, "b-key"));
    let reply = owner.lab.try_bring(&a, &b_offer.ticket, &a_offer.device);
    check(&reply, "ticket of another link", 403, Some(""), &Cookie::Stays, false, Some(No::NoTicket));
    owner.lab.bring(&a, &a_offer);
    let reply = owner.lab.try_bring(&a, &a_offer.ticket, &a_offer.device);
    check(&reply, "used key ticket", 403, Some(""), &Cookie::Stays, false, Some(No::NoTicket));

    let book_offer = owner.lab.offer(&c, None, &owner.device);
    let reply = owner.lab.try_bring(&c, &book_offer.ticket, &book_offer.device);
    no_shape(&reply, "key already in book", 403);
    assert!(matches!(reply.why, Some(No::Passkey(house::passkey::Why::KnownAlready))), "book key reason");
    let other_offer = owner.lab.offer(&b, None, &a_offer.device);
    let reply = owner.lab.try_bring(&b, &other_offer.ticket, &other_offer.device);
    no_shape(&reply, "key already in another link", 403);
    assert!(matches!(reply.why, Some(No::Passkey(house::passkey::Why::KnownAlready))), "link key reason");
}

#[test]
fn bring_counts_wrong_tries_and_kills_link_on_fifth() {
    let mut owner = owner();
    let (_, four) = owner.lab.invite(&owner.session, None, "Four");
    let base = make_device(23, "retry-key");
    for attempt in 1..=4 {
        owner.lab.bad_bring(&four, &base, &format!("wrong try {attempt}"));
    }
    let offer = owner.lab.offer(&four, None, &base);
    assert!(owner.lab.bring(&four, &offer)["digits"].is_string(), "right try after four failed");

    let (_, five) = owner.lab.invite(&owner.session, None, "Five");
    for attempt in 1..=5 {
        owner.lab.bad_bring(&five, &base, &format!("fatal try {attempt}"));
    }
    owner.lab.no("fifth try ended link", "look", &json!({ "link": five }).to_string(), None, 403, No::NoLink);
}

#[test]
fn sessionless_questions_check_form_before_origin() {
    let mut lab = Lab::new();
    let word = door_says::word([248; 32]);
    let cases = [
        ("to-sign-in", json!({}).to_string()),
        ("sign-in", json!({ "ticket": word, "signed": {} }).to_string()),
        ("sign-out", json!({}).to_string()),
        ("look", json!({ "link": word }).to_string()),
        ("to-bring", json!({ "link": word, "name": null }).to_string()),
        ("bring", json!({ "link": word, "ticket": word, "made": {} }).to_string()),
        ("wait", json!({ "link": word }).to_string()),
    ];
    for (name, body) in cases {
        let reply = lab.ask_at(name, "null", None, false, ASKER);
        check(&reply, name, 400, Some(""), &Cookie::Stays, false, Some(No::Form));
        let reply = lab.ask_at(name, &body, None, false, ASKER);
        check(&reply, name, 403, Some(""), &Cookie::Stays, false, Some(No::NotFromUs));
    }
}

#[test]
fn sign_out_with_without_and_unknown_session() {
    let mut owner = owner();
    let before = owner.lab.book.written().clone();
    for (case, session) in [("unknown", Some(machine_word())), ("without", None)] {
        let reply = owner.lab.ask_at("sign-out", "{}", session.as_deref(), true, ASKER);
        check(&reply, case, 200, Some("{}"), &Cookie::Goes, false, None);
        unchanged(&owner.lab, &before, case);
    }
    let reply = owner.lab.ask_at("sign-out", "{}", Some(&owner.session), true, ASKER);
    check(&reply, "with session", 200, Some("{}"), &Cookie::Goes, true, None);
    assert!(owner.lab.book.written().sessions.is_empty(), "session survived sign-out");
}

#[test]
fn ticket_and_knock_limits_are_per_address() {
    let mut tickets = Lab::new();
    for number in 1..=8 {
        tickets.ok("eight tickets", "to-sign-in", "{}", None);
        assert_eq!(tickets.book.written().people.len(), 0, "ticket {number} changed the book");
    }
    tickets.no("ninth ticket", "to-sign-in", "{}", None, 503, No::TooMany);
    let reply = tickets.ask_at("to-sign-in", "{}", None, true, OTHER);
    check(&reply, "other address ticket", 200, None, &Cookie::Stays, false, None);

    let mut knocks = Lab::new();
    for _ in 0..10 {
        assert!(knocks.door.lets(ASKER, knocks.stopwatch), "reserve ran out early");
    }
    assert!(!knocks.door.lets(ASKER, knocks.stopwatch), "eleventh question worked");
    knocks.advance(499);
    assert!(!knocks.door.lets(ASKER, knocks.stopwatch), "question returned too early");
    knocks.advance(1);
    assert!(knocks.door.lets(ASKER, knocks.stopwatch), "question did not return");
    for _ in 0..10 {
        assert!(knocks.door.lets(OTHER, knocks.stopwatch), "other address reserve");
    }
    for _ in 0..10 {
        assert!(knocks.door.lets(THIRD, knocks.stopwatch), "a third address");
    }
    // 31 questions got through. The common reserve began with 30 and got five more in half a second.
    for _ in 0..4 {
        assert!(knocks.door.lets("203.0.113.4", knocks.stopwatch), "common reserve ran out early");
    }
    assert!(!knocks.door.lets("203.0.113.5", knocks.stopwatch), "more than the common reserve");
}

#[test]
fn no_replies_have_empty_body_staying_cookie_and_reason() {
    let mut lab = Lab::new();
    let link = door_says::word([247; 32]);
    let reply = lab.ask_at("look", &json!({ "link": link }).to_string(), None, true, ASKER);
    check(&reply, "no", 403, Some(""), &Cookie::Stays, false, Some(No::NoLink));
    let reply = lab.ask_at("sign-out", "{}", None, true, ASKER);
    check(&reply, "yes", 200, Some("{}"), &Cookie::Goes, false, None);
}

#[test]
fn debug_of_door_and_cookie_hides_details() {
    let lab = Lab::new();
    assert_eq!(format!("{:?}", lab.door), "Door { .. }", "Door debug");
    let word = machine_word();
    let debug = format!("{:?}", Cookie::Is(word.clone()));
    assert!(!debug.contains(&word), "cookie debug exposed its word");
}
