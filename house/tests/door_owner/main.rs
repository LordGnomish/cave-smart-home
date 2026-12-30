//! Who may ask what at the door, and what the house says about the people.

#[path = "../device/mod.rs"]
mod device;
mod people;
mod rig;

use rig::*;

#[test]
fn sixteen_questions_check_sessions_and_owner() {
    let mut rig = Rig::new();
    for &(name, body) in &QUESTIONS {
        let reply = rig.expect("no session", name, body, None, true, openless(name));
        if name == "sign-out" {
            assert!(reply.cookie == Cookie::Goes, "sign-out clears an absent cookie too");
        }
    }
    let unknown = session_word(200);
    for &(name, body) in &QUESTIONS {
        rig.expect("unknown session", name, body, Some(&unknown), true, openless(name));
    }
    let main = rig.main.clone();
    for &(name, body) in &QUESTIONS {
        rig.restore();
        rig.expire_main();
        let expected = if needs_session(name) { (401, Some(No::SignedOut)) } else { openless(name) };
        rig.expect("expired session", name, body, Some(&main), true, expected);
        assert!(
            rig.book.written().sessions.iter().all(|session| session.mark != mark(&main)),
            "{name}: expired session remains"
        );
    }
    rig.restore();
    let other = rig.other.clone();
    for &(name, body) in &QUESTIONS[7..] {
        let expected = match name {
            "me" | "to-yes" => (200, None),
            "yes" => (403, Some(No::NoTicket)),
            _ => (403, Some(No::NotTheOwner)),
        };
        rig.expect("non-owner", name, body, Some(&other), true, expected);
    }
    rig.restore();
    rig.set_main_yes(300_000);
    for &(name, body) in &QUESTIONS[10..] {
        let expected = match name {
            "people" | "refuse" | "take-key" | "end" => (200, None),
            "invite" => (403, Some(No::NoPerson)),
            _ => (403, Some(No::NoLink)),
        };
        rig.expect("yes at boundary", name, body, Some(&main), true, expected);
    }
    rig.set_main_yes(300_001);
    for &(name, body) in &QUESTIONS[10..] {
        rig.no("yes beyond boundary", name, body, Some(&main), (403, No::NotTheOwner));
    }
}

#[test]
fn reason_order_is_form_origin_session_owner() {
    let mut rig = Rig::new();
    let body = invite_body(Some(UNKNOWN));
    rig.expect("form first", "invite", "{}", None, false, (400, Some(No::Form)));
    rig.expect("origin second", "invite", &body, None, false, (403, Some(No::NotFromUs)));
    rig.no("session third", "invite", &body, None, (401, No::SignedOut));
    let other = rig.other.clone();
    rig.no("owner before person", "invite", &body, Some(&other), (403, No::NotTheOwner));
}

#[test]
fn expired_session_is_removed_once() {
    let mut rig = Rig::new();
    rig.expire_main();
    let main = rig.main.clone();
    let first = rig.no("first expired question", "me", "{}", Some(&main), (401, No::SignedOut));
    assert!(first.keeps, "removing the session must be persisted");
    assert!(rig.book.written().sessions.iter().all(|session| session.mark != mark(&main)), "session still present");
    let second = rig.no("second expired question", "me", "{}", Some(&main), (401, No::SignedOut));
    assert!(!second.keeps, "the second question changed nothing");
}

#[test]
fn open_session_is_used_even_for_a_no() {
    let mut rig = Rig::new();
    rig.clock += 1_000;
    rig.stopwatch += 1_000;
    let main = rig.main.clone();
    let body = json!({"person": OTHER, "digits": "000000"}).to_string();
    rig.no("open session on a no", "accept", &body, Some(&main), (403, No::NoLink));
    assert_eq!(session_ref(rig.book.written(), &main).last_used, rig.clock, "last_used was not written");
    let used = session_ref(rig.book.written(), &main).last_used;
    rig.expect("foreign page is no use", "accept", &body, Some(&main), false, (403, Some(No::NotFromUs)));
    assert_eq!(session_ref(rig.book.written(), &main).last_used, used, "foreign page used the session");
}

#[test]
fn me_is_exact_for_owner_and_other() {
    let mut rig = Rig::new();
    let main = rig.main.clone();
    for (age, seconds) in [(0, 0), (1, 1), (1001, 2)] {
        rig.set_main_yes(age);
        let now = rig.clock;
        rig.edit(|written| written.new_owner_key = Some(now - DAY));
        let reply = rig.ok("owner me", "me", "{}", Some(&main));
        assert_eq!(
            reply.body,
            format!(
                "{{\"person\":\"{OWNER}\",\"name\":\"Alex\",\"owner\":true,\"yes\":{seconds},\"new_owner_key\":86400}}"
            ),
            "age {age}"
        );
    }
    let now = rig.clock;
    rig.edit(|written| written.new_owner_key = Some(now - 30 * DAY));
    let reply = rig.ok("old owner key", "me", "{}", Some(&main));
    assert!(reply.body.ends_with("\"new_owner_key\":null}"), "thirty days must be null: {}", reply.body);
    let other = rig.other.clone();
    rig.edit(|written| written.new_owner_key = None);
    rig.set_yes(&other, 1001);
    let reply = rig.ok("other me", "me", "{}", Some(&other));
    assert_eq!(
        reply.body,
        format!("{{\"person\":\"{OTHER}\",\"name\":\"Robin\",\"owner\":false,\"yes\":2,\"new_owner_key\":null}}")
    );
}

#[test]
fn to_yes_and_yes_use_the_persons_keys() {
    let mut rig = Rig::new();
    let (second_id, second_device) = rig.add_key(0, 1);
    let main = rig.main.clone();
    let (_, options) = yes_parts(&mut rig, &main);
    let ids: Vec<_> =
        options["allowCredentials"].as_array().unwrap().iter().map(|key| key["id"].as_str().unwrap()).collect();
    let first_id = rig.book.written().people[0].keys[0].id.clone();
    assert_eq!(ids, vec![first_id.as_str(), second_id.as_str()], "options must name exactly both owner keys");
    let other_before = session_ref(rig.book.written(), &rig.other.clone()).clone();
    let extra_before = session_ref(rig.book.written(), &rig.extra.clone()).clone();
    rig.clock += 1_000;
    rig.stopwatch += 1_000;
    let mut first_device = rig.devices[0].clone();
    first_device.count = 7;
    assert_eq!(do_yes(&mut rig, &main, &first_device).body, "{}");
    assert_eq!(session_ref(rig.book.written(), &main).last_yes, rig.clock, "yes did not renew this session");
    assert!(session_ref(rig.book.written(), &rig.other.clone()) == &other_before, "another session changed");
    assert!(session_ref(rig.book.written(), &rig.extra.clone()) == &extra_before, "another owner session changed");
    let stored = &rig.book.written().people[0].keys[0].passkey;
    assert_eq!(Key::read(stored).unwrap().count(), 7, "authenticator count was not stored");
    rig.clock += 1_000;
    rig.stopwatch += 1_000;
    let mut second_device = second_device;
    second_device.count = 9;
    do_yes(&mut rig, &main, &second_device);
    assert_eq!(session_ref(rig.book.written(), &main).last_yes, rig.clock, "second key did not renew yes");
    let stored = &rig.book.written().people[0].keys[1].passkey;
    assert_eq!(Key::read(stored).unwrap().count(), 9, "second key count was not stored");
    assert!(
        session_ref(rig.book.written(), &rig.other.clone()) == &other_before,
        "other session changed on second yes"
    );
}

#[test]
fn yes_refuses_wrong_keys_tickets_and_signatures() {
    let mut rig = Rig::new();
    rig.set_main_yes(10_000);
    let old_yes = session_ref(rig.book.written(), &rig.main.clone()).last_yes;
    let main = rig.main.clone();
    let extra = rig.extra.clone();
    let (device, of_another) = (rig.devices[0].clone(), rig.devices[1].clone());
    refused_yes(&mut rig, &main, &main, &of_another, No::NoKey);
    let mut wrong_handle = rig.devices[0].clone();
    wrong_handle.handle = Some(vec![2; 16]);
    refused_yes(&mut rig, &main, &main, &wrong_handle, No::NoKey);
    refused_yes(&mut rig, &extra, &main, &device, No::NoTicket);
    let (_, signed) = authentication(&mut rig, &main, &device);
    let sign_in = rig.ok("sign-in ticket", "to-sign-in", "{}", None);
    let sign_in_ticket = parse(&sign_in.body)["ticket"].as_str().unwrap().to_owned();
    rig.no("sign-in ticket for yes", "yes", &yes_body(&sign_in_ticket, &signed), Some(&main), (403, No::NoTicket));
    let (ticket, signed) = authentication(&mut rig, &main, &device);
    rig.stopwatch += 120_000;
    rig.no("old yes ticket", "yes", &yes_body(&ticket, &signed), Some(&main), (403, No::NoTicket));
    let mut hurt = rig.devices[0].clone();
    hurt.hurt_signature = true;
    let (ticket, signed) = authentication(&mut rig, &main, &hurt);
    let reply = rig.ask("hurt signature", "yes", &yes_body(&ticket, &signed), Some(&main), true);
    assert_eq!(reply.status, 403, "hurt signature status");
    assert!(matches!(reply.why, Some(No::Passkey(_))), "hurt signature reason: {:?}", reply.why);
    assert_eq!(session_ref(rig.book.written(), &main).last_yes, old_yes, "a refused yes changed last_yes");
    let (ticket, signed) = authentication(&mut rig, &main, &device);
    let body = yes_body(&ticket, &signed);
    rig.ok("first use of ticket", "yes", &body, Some(&main));
    let accepted_yes = session_ref(rig.book.written(), &main).last_yes;
    rig.clock += 1_000;
    rig.stopwatch += 1_000;
    rig.no("used yes ticket", "yes", &body, Some(&main), (403, No::NoTicket));
    assert_eq!(session_ref(rig.book.written(), &main).last_yes, accepted_yes, "used ticket changed last_yes");
}

#[test]
fn owner_can_renew_an_old_yes() {
    let mut rig = Rig::new();
    rig.set_main_yes(300_001);
    let (main, device) = (rig.main.clone(), rig.devices[0].clone());
    rig.no("old owner yes", "people", "{}", Some(&main), (403, No::NotTheOwner));
    do_yes(&mut rig, &main, &device);
    rig.ok("renewed owner yes", "people", "{}", Some(&main));
}

#[test]
fn people_is_exact_and_links_are_private_to_session() {
    let mut rig = Rig::new();
    let main = rig.main.clone();
    let extra = rig.extra.clone();
    let link = invited_link(&mut rig, OTHER);
    assert_eq!(rig.ok("open link people", "people", "{}", Some(&main)).body, expected_people(&rig, true, None));
    let digits = bring_waiting(&mut rig, &link, 9);
    assert_eq!(
        rig.ok("waiting people", "people", "{}", Some(&main)).body,
        expected_people(&rig, true, Some((&digits, false)))
    );
    let accept = json!({"person": OTHER, "digits": digits}).to_string();
    assert_eq!(rig.ok("accept for people", "accept", &accept, Some(&main)).body, "{}");
    assert_eq!(
        rig.ok("accepted people", "people", "{}", Some(&main)).body,
        expected_people(&rig, true, Some((&digits, true)))
    );
    assert_eq!(
        rig.ok("other owner session", "people", "{}", Some(&extra)).body,
        expected_people(&rig, false, None),
        "another session saw the link"
    );
}
