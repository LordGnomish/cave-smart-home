//! How somebody gets into the home: the very first person, somebody new, one more device, and signing in.

#[path = "../device/mod.rs"]
mod device;
mod lab;
mod links;

use lab::*;

#[test]
fn first_person_at_machine() {
    let mut owner = owner();
    let book = owner.lab.book.written();
    assert_eq!(book.people.len(), 1, "first: people");
    assert_eq!(book.sessions.len(), 1, "first: sessions");
    let person = &book.people[0];
    assert!(person.owner, "first: not owner");
    assert_eq!(person.name, "Owner", "first: name");
    assert_eq!(person.keys.len(), 1, "first: keys");
    assert_eq!(person.keys[0].id, device::b64(&owner.device.id), "first: key");
    assert_eq!(book.sessions[0].person, person.id, "first: session person");
    assert_eq!(book.sessions[0].mark, door_says::mark(&owner.session), "first: session mark");
    let mark = door_says::mark(&machine_word());
    assert!(!owner.lab.door.first(&owner.lab.book, &mark, owner.lab.stopwatch), "second first worked");
}

#[test]
fn new_person_from_invitation() {
    let mut owner = owner();
    let (id, link) = owner.lab.invite(&owner.session, None, "Robin");
    let look = parse(&owner.lab.ok("look", "look", &json!({ "link": link }).to_string(), None));
    assert_eq!(look["name"], "Robin", "invitation name");
    let offer = owner.lab.offer(&link, None, &make_device(8, "new-key"));
    let digits = owner.lab.bring(&link, &offer)["digits"].as_str().unwrap().to_owned();
    let waiting = owner.lab.wait(&link);
    assert_eq!(waiting["digits"].as_str(), Some(digits.as_str()), "wait digits");
    assert_eq!(waiting["accepted"], false, "accepted before the owner agreed");
    let people = parse(&owner.lab.ok("people", "people", "{}", Some(&owner.session)));
    let shown = people["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["person"].as_str() == Some(id.as_str()))
        .unwrap();
    assert_eq!(shown["waits"]["digits"].as_str(), Some(digits.as_str()), "people digits");
    assert_eq!(shown["waits"]["accepted"], false, "people accepted");
    let mut pending =
        Pending { key: device::b64(&offer.device.id), person: id.clone(), link, device: offer.device, digits };
    owner.lab.accept(&owner.session, &pending);
    assert_eq!(owner.lab.wait(&pending.link)["accepted"], true, "accept was not visible");
    owner.lab.begin(&mut pending.device, None);
    let person = person(&owner.lab.book, &id);
    assert!(!person.owner, "new person is owner");
    assert!(person.rooms.is_none(), "new person cannot see all rooms");
    assert_eq!(person.name, "Robin", "new person's name");
    assert_eq!(person.keys.len(), 1, "new person's keys");
}

#[test]
fn another_device_for_existing_person() {
    let mut owner = owner();
    let id = owner.lab.book.written().people[0].id.clone();
    let old = person(&owner.lab.book, &id);
    let handle = old.handle;
    let old_keys: Vec<String> = old.keys.iter().map(|key| key.id.clone()).collect();
    let (_, link) = owner.lab.invite(&owner.session, Some(&id), "Renamed");
    let offer = owner.lab.offer(&link, None, &make_device(9, "second-key"));
    assert_eq!(device::decode(offer.options["user"]["id"].as_str().unwrap()), handle.to_vec(), "handle");
    let excluded = offer.options["excludeCredentials"].as_array().unwrap();
    assert_eq!(excluded.len(), old_keys.len(), "number of existing keys");
    for key in &old_keys {
        assert!(excluded.iter().any(|entry| entry["id"].as_str() == Some(key)), "missing {key}");
    }
    let digits = owner.lab.bring(&link, &offer)["digits"].as_str().unwrap().to_owned();
    let mut pending =
        Pending { person: id.clone(), link, key: device::b64(&offer.device.id), device: offer.device, digits };
    owner.lab.accept(&owner.session, &pending);
    owner.lab.begin(&mut pending.device, None);
    let person = person(&owner.lab.book, &id);
    assert_eq!(person.name, "Renamed", "invitation name was not used");
    assert_eq!(person.keys.len(), 2, "second key is missing");
    assert!(person.keys.iter().any(|key| key.id == pending.key), "new key id");
}

#[test]
fn owner_again_replaces_only_the_owner_key() {
    let mut owner = owner();
    let owner_id = owner.lab.book.written().people[0].id.clone();
    let other = add_person(&mut owner, "Other", 10, "other-key");
    let other_keys = person(&owner.lab.book, &other.person).keys.clone();
    let before = owner.lab.book.written().clone();
    let link = machine_word();
    let mark = door_says::mark(&link);
    assert!(owner.lab.door.owner_again(&owner.lab.book, &mark, owner.lab.stopwatch));
    let look = parse(&owner.lab.ok("owner look", "look", &json!({ "link": link }).to_string(), None));
    let name = if look["name"].is_null() { Some("Owner") } else { None };
    let offer = owner.lab.offer(&link, name, &make_device(11, "recovery-key"));
    assert!(owner.lab.bring(&link, &offer)["digits"].is_null(), "recovery digits");
    unchanged(&owner.lab, &before, "before recovery signature");
    let mut device = offer.device;
    let session = owner.lab.begin(&mut device, None);
    let book = owner.lab.book.written();
    assert_eq!(book.new_owner_key, Some(owner.lab.clock), "new_owner_key");
    assert_eq!(book.sessions.len(), 1, "old sessions survived");
    assert_eq!(book.sessions[0].mark, door_says::mark(&session), "recovery session");
    assert_eq!(book.sessions[0].person, owner_id, "recovery session person");
    let recovered = person(&owner.lab.book, &owner_id);
    assert_eq!(recovered.keys.len(), 1, "owner still has old keys");
    assert_eq!(recovered.keys[0].id, device::b64(&device.id), "recovery key");
    assert!(person(&owner.lab.book, &other.person).keys == other_keys, "other keys changed");
}

#[test]
fn digits_use_link_person_session_and_key() {
    let mut owner = owner();
    let pending = owner.lab.invited_key(&owner.session, "Digits", 12, "digits-key");
    let expected = door_says::digits(
        &door_says::mark(&pending.link),
        &pending.person,
        &door_says::mark(&owner.session),
        &pending.key,
    );
    assert_eq!(pending.digits, expected, "digits");
    assert_eq!(owner.lab.wait(&pending.link)["digits"].as_str(), Some(expected.as_str()), "wait digits");
}

#[test]
fn signing_in_rotates_cookie_and_replaces_browser_session() {
    let mut owner = owner();
    let first = owner.session.clone();
    let count = Key::read(&owner.lab.book.written().people[0].keys[0].passkey).unwrap().count();
    let second = owner.lab.begin(&mut owner.device, None);
    assert_ne!(first, second, "cookie word was reused");
    let grown = Key::read(&owner.lab.book.written().people[0].keys[0].passkey).unwrap().count();
    assert!(grown > count, "key count did not grow");
    let third = owner.lab.begin(&mut owner.device, Some(&second));
    assert_ne!(second, third, "cookie word was reused again");
    let sessions = &owner.lab.book.written().sessions;
    assert_eq!(sessions.len(), 2, "wrong number of sessions");
    assert!(sessions.iter().any(|s| s.mark == door_says::mark(&first)), "other browser was removed");
    assert!(!sessions.iter().any(|s| s.mark == door_says::mark(&second)), "old browser session survived");
    assert!(sessions.iter().any(|s| s.mark == door_says::mark(&third)), "new session is missing");
    for word in [&first, &second, &third] {
        assert!(!sessions.iter().any(|s| &s.mark == word), "session word is in the book");
    }
    let final_count = Key::read(&owner.lab.book.written().people[0].keys[0].passkey).unwrap().count();
    assert!(final_count > grown, "key count did not grow again");
}

#[test]
fn sign_in_tickets_are_single_use_bound_and_short_lived() {
    let mut owner = owner();
    let unknown = door_says::word([255; 32]);
    let body = json!({ "ticket": unknown, "signed": {} }).to_string();
    owner.lab.no("unknown", "sign-in", &body, None, 401, No::NoTicket);

    let (ticket, options) = owner.lab.sign_ticket(ASKER);
    let signed = Lab::signed(&mut owner.device, &options);
    // A phone can come with another address of its own the second time.
    began(&owner.lab.attempt(&ticket, &signed, None, OTHER), "other address");

    let (ticket, options) = owner.lab.sign_ticket(ASKER);
    let signed = Lab::signed(&mut owner.device, &options);
    began(&owner.lab.attempt(&ticket, &signed, None, ASKER), "first use");
    let reply = owner.lab.attempt(&ticket, &signed, None, ASKER);
    check(&reply, "used ticket", 401, Some(""), &Cookie::Stays, false, Some(No::NoTicket));

    let yes = parse(&owner.lab.ok("to-yes", "to-yes", "{}", Some(&owner.session)));
    let body = json!({ "ticket": yes["ticket"], "signed": {} }).to_string();
    owner.lab.no("yes ticket", "sign-in", &body, None, 401, No::NoTicket);
    let (_, link) = owner.lab.invite(&owner.session, None, "Ticket");
    let key_offer = owner.lab.offer(&link, None, &make_device(13, "ticket-key"));
    let body = json!({ "ticket": key_offer.ticket, "signed": {} }).to_string();
    owner.lab.no("key ticket", "sign-in", &body, None, 401, No::NoTicket);

    let (ticket, options) = owner.lab.sign_ticket(ASKER);
    let mut bad = owner.device.clone();
    bad.hurt_signature = true;
    let bad_signed = Lab::signed(&mut bad, &options);
    let good_signed = Lab::signed(&mut owner.device, &options);
    let before = owner.lab.book.written().clone();
    let reply = owner.lab.attempt(&ticket, &bad_signed, None, ASKER);
    no_shape(&reply, "bad signature", 401);
    assert!(matches!(reply.why, Some(No::Passkey(_))), "bad signature reason");
    let reply = owner.lab.attempt(&ticket, &good_signed, None, ASKER);
    check(&reply, "ticket survived bad signature", 401, Some(""), &Cookie::Stays, false, Some(No::NoTicket));
    unchanged(&owner.lab, &before, "bad signature");

    let (ticket, options) = owner.lab.sign_ticket(ASKER);
    let signed = Lab::signed(&mut owner.device, &options);
    owner.lab.advance(119_999);
    began(&owner.lab.attempt(&ticket, &signed, None, ASKER), "119999 milliseconds");
    let (ticket, options) = owner.lab.sign_ticket(ASKER);
    let signed = Lab::signed(&mut owner.device, &options);
    owner.lab.advance(120_000);
    let reply = owner.lab.attempt(&ticket, &signed, None, ASKER);
    check(&reply, "120000 milliseconds", 401, Some(""), &Cookie::Stays, false, Some(No::NoTicket));
}

#[test]
fn sign_in_rejects_unknown_mishandled_and_unaccepted_keys() {
    let mut owner = owner();
    let pending = owner.lab.invited_key(&owner.session, "Waiting", 14, "waiting-key");
    let before = owner.lab.book.written().clone();
    let mut unknown = make_device(15, "unknown-key");
    let reply = owner.lab.try_begin(&mut unknown);
    check(&reply, "unknown key", 401, Some(""), &Cookie::Stays, false, Some(No::NoKey));
    let mut wrong_handle = owner.device.clone();
    wrong_handle.handle = Some(vec![99; 16]);
    let reply = owner.lab.try_begin(&mut wrong_handle);
    check(&reply, "wrong handle", 401, Some(""), &Cookie::Stays, false, Some(No::NoKey));
    let mut unaccepted = pending.device;
    let reply = owner.lab.try_begin(&mut unaccepted);
    check(&reply, "unaccepted link key", 401, Some(""), &Cookie::Stays, false, Some(No::NoKey));
    unchanged(&owner.lab, &before, "unusable keys");
}

#[test]
fn first_signature_failure_preserves_link_then_key_joins_book() {
    let mut owner = owner();
    let mut pending = owner.lab.invited_key(&owner.session, "First", 16, "first-key");
    owner.lab.accept(&owner.session, &pending);
    let before = owner.lab.book.written().clone();
    let mut bad = pending.device.clone();
    bad.hurt_signature = true;
    let reply = owner.lab.try_begin(&mut bad);
    no_shape(&reply, "wrong first signature", 401);
    assert!(matches!(reply.why, Some(No::Passkey(_))), "wrong first signature reason");
    unchanged(&owner.lab, &before, "wrong first signature");
    let first = owner.lab.begin(&mut pending.device, None);
    assert!(person(&owner.lab.book, &pending.person).keys.iter().any(|key| key.id == pending.key));
    let second = owner.lab.begin(&mut pending.device, Some(&first));
    assert_ne!(first, second, "second signature did not begin a new session");
    let stored = &person(&owner.lab.book, &pending.person).keys[0];
    assert_eq!(Key::read(&stored.passkey).unwrap().count(), pending.device.count, "book key was not used");
}

#[test]
fn accepted_link_needs_live_owner_session_until_first_signature() {
    for case in ["signed-out", "ended", "refused", "old"] {
        let mut owner = owner();
        let pending = owner.lab.invited_key(&owner.session, case, 17, "accepted-key");
        owner.lab.accept(&owner.session, &pending);
        match case {
            "signed-out" => {
                let reply = owner.lab.ask_at("sign-out", "{}", Some(&owner.session), true, ASKER);
                check(&reply, case, 200, Some("{}"), &Cookie::Goes, true, None);
            }
            "ended" => {
                let body = json!({ "session": door_says::mark(&owner.session) }).to_string();
                let reply = owner.lab.ask_at("end", &body, Some(&owner.session), true, ASKER);
                check(&reply, case, 200, Some("{}"), &Cookie::Stays, true, None);
            }
            "refused" => {
                let body = json!({ "person": pending.person }).to_string();
                owner.lab.ok_empty(case, "refuse", &body, Some(&owner.session));
            }
            _ => owner.lab.advance(120_000),
        }
        let before = owner.lab.book.written().clone();
        let mut device = pending.device;
        no_shape(&owner.lab.try_begin(&mut device), case, 401);
        unchanged(&owner.lab, &before, case);
    }
}
