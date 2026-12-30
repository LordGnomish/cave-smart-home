//! What the owner does with the people and their keys, and what ends with it.

use crate::rig::*;

#[test]
fn invite_checks_chance_people_keys_and_link_limits() {
    let mut existing = Rig::new();
    let main = existing.main.clone();
    let reply = existing.ok("existing invite", "invite", &invite_body(Some(OTHER)), Some(&main));
    assert_eq!(reply.body, invited(OTHER, &word(chance_row(1))), "existing invite did not use the next chance word");
    let mut new = Rig::new();
    let main = new.main.clone();
    let reply = new.ok("new invite", "invite", &invite_body(None), Some(&main));
    let id = person_id(chance_row(1)[..8].try_into().unwrap());
    let link = word(chance_row(2));
    assert_eq!(reply.body, invited(&id, &link), "new id or link did not come from chance");
    assert_eq!(new.ok("look at new invite", "look", &look_body(&link), None).body, "{\"name\":\"Robin\"}");
    new.no("unknown invite id", "invite", &invite_body(Some(UNKNOWN)), Some(&main), (403, No::NoPerson));
    let mut eight = Rig::new();
    for tag in 0..7 {
        eight.add_key(1, tag);
    }
    let main = eight.main.clone();
    eight.no("eight keys", "invite", &invite_body(Some(OTHER)), Some(&main), (503, No::TooMany));
    let mut full = Rig::new();
    for number in 3..17 {
        full.add_person(number);
    }
    let main = full.main.clone();
    full.no("sixteen people", "invite", &invite_body(None), Some(&main), (503, No::TooMany));
    let mut links = Rig::new();
    for number in 3..7 {
        links.add_person(number);
    }
    for person in [OTHER.to_owned(), person_at(3), person_at(4), person_at(5)] {
        invited_link(&mut links, &person);
    }
    let main = links.main.clone();
    links.no("fifth link", "invite", &invite_body(Some(&person_at(6))), Some(&main), (503, No::TooMany));
}

#[test]
fn inviting_same_person_twice_kills_first_link() {
    let mut rig = Rig::new();
    let first = invited_link(&mut rig, OTHER);
    let second = invited_link(&mut rig, OTHER);
    rig.no("replaced link", "look", &look_body(&first), None, (403, No::NoLink));
    assert_eq!(rig.ok("replacement link", "look", &look_body(&second), None).body, "{\"name\":\"Robin\"}");
}

#[test]
fn accept_checks_digits_session_and_can_be_repeated() {
    let mut rig = Rig::new();
    let main = rig.main.clone();
    let extra = rig.extra.clone();
    let (link, digits) = waiting_link(&mut rig, 1);
    let wrong = if digits == "000000" { "000001" } else { "000000" };
    let body = json!({"person": OTHER, "digits": wrong}).to_string();
    rig.no("wrong digits", "accept", &body, Some(&main), (403, No::NoLink));
    rig.no("wrong digits kill link", "look", &look_body(&link), None, (403, No::NoLink));
    let (link, digits) = waiting_link(&mut rig, 2);
    let body = json!({"person": OTHER, "digits": digits}).to_string();
    rig.no("other owner session accepts", "accept", &body, Some(&extra), (403, No::NoLink));
    let waiting = rig.ok("link still waits", "wait", &look_body(&link), None);
    assert_eq!(parse(&waiting.body)["accepted"], Value::Bool(false));
    assert_eq!(rig.ok("first accept", "accept", &body, Some(&main)).body, "{}");
    assert_eq!(rig.ok("second accept", "accept", &body, Some(&main)).body, "{}");
}

#[test]
fn refuse_ends_open_waiting_accepted_and_missing_links() {
    let mut rig = Rig::new();
    let main = rig.main.clone();
    let body = json!({"person": OTHER}).to_string();
    let link = invited_link(&mut rig, OTHER);
    rig.ok("refuse open", "refuse", &body, Some(&main));
    rig.no("open link gone", "look", &look_body(&link), None, (403, No::NoLink));
    let (link, _) = waiting_link(&mut rig, 1);
    rig.ok("refuse waiting", "refuse", &body, Some(&main));
    rig.no("waiting link gone", "look", &look_body(&link), None, (403, No::NoLink));
    let (link, digits) = waiting_link(&mut rig, 2);
    let accept = json!({"person": OTHER, "digits": digits}).to_string();
    rig.ok("accept before refuse", "accept", &accept, Some(&main));
    rig.ok("refuse accepted", "refuse", &body, Some(&main));
    rig.no("accepted link gone", "look", &look_body(&link), None, (403, No::NoLink));
    rig.ok("refuse nobody", "refuse", &body, Some(&main));
    // The owner sits at another device now. His no counts for the link of the first one, too.
    let (link, extra) = (invited_link(&mut rig, OTHER), rig.extra.clone());
    rig.ok("refuse from another session", "refuse", &body, Some(&extra));
    rig.no("link of another session gone", "look", &look_body(&link), None, (403, No::NoLink));
}

#[test]
fn take_key_removes_its_sessions_and_protects_last_owner_key() {
    let mut rig = Rig::new();
    let (second_id, _) = rig.add_key(1, 1);
    let first_id = rig.book.written().people[1].keys[0].id.clone();
    let second_word = session_word(54);
    let other_session = session(&second_word, OTHER, &second_id, NOW - 20_000, NOW - 10_000);
    rig.edit(|written| written.sessions.push(other_session));
    let main = rig.main.clone();
    let body = json!({"person": OTHER, "key": first_id}).to_string();
    rig.ok("take other key", "take-key", &body, Some(&main));
    let written = rig.book.written();
    assert!(written.sessions.iter().all(|session| session.key != first_id), "a session with the removed key survived");
    assert!(
        written.sessions.iter().any(|session| session.mark == mark(&second_word)),
        "session with another key was removed"
    );
    assert!(written.sessions.iter().any(|session| session.mark == mark(&main)), "owner session was removed");
    let absent = json!({"person": OTHER, "key": "q83v"}).to_string();
    let reply = rig.ok("absent key", "take-key", &absent, Some(&main));
    assert!(!reply.keeps, "absent key changed the book");
    let mut last = Rig::new();
    let main = last.main.clone();
    let owner_key = last.book.written().people[0].keys[0].id.clone();
    let body = json!({"person": OWNER, "key": owner_key}).to_string();
    last.no("last owner key", "take-key", &body, Some(&main), (403, No::LastKey));
    assert_eq!(last.book.written().people[0].keys.len(), 1, "last key was removed");
    let (second_id, _) = last.add_key(0, 2);
    let body = json!({"person": OWNER, "key": second_id}).to_string();
    last.ok("last but one owner key", "take-key", &body, Some(&main));
    assert_eq!(last.book.written().people[0].keys.len(), 1, "wrong owner key count");
}

#[test]
fn end_handles_other_own_and_missing_sessions() {
    let mut rig = Rig::new();
    let main = rig.main.clone();
    let other_mark = mark(&rig.other);
    let body = json!({"session": other_mark}).to_string();
    let reply = rig.ok("end other", "end", &body, Some(&main));
    assert!(reply.keeps, "removed session was not persisted");
    assert!(rig.book.written().sessions.iter().all(|session| session.mark != other_mark), "other session remains");
    let missing = json!({"session": "f".repeat(64)}).to_string();
    let reply = rig.ok("end missing", "end", &missing, Some(&main));
    assert!(!reply.keeps, "missing session changed the book");
    let own = json!({"session": mark(&main)}).to_string();
    let reply = rig.ok("end own", "end", &own, Some(&main));
    assert!(reply.keeps, "own session was not persisted");
    assert!(reply.cookie == Cookie::Stays, "end changed the browser cookie");
}

#[test]
fn links_die_with_their_session() {
    let mut signed_out = Rig::new();
    let main = signed_out.main.clone();
    let link = invited_link(&mut signed_out, OTHER);
    let reply = signed_out.expect("sign-out link owner", "sign-out", "{}", Some(&main), true, (200, None));
    assert!(reply.cookie == Cookie::Goes, "sign-out did not clear cookie");
    signed_out.no("link after sign-out", "look", &look_body(&link), None, (403, No::NoLink));
    let mut ended = Rig::new();
    let main = ended.main.clone();
    let extra = ended.extra.clone();
    let link = invited_link(&mut ended, OTHER);
    let body = json!({"session": mark(&main)}).to_string();
    ended.ok("end link owner", "end", &body, Some(&extra));
    ended.no("link after end", "look", &look_body(&link), None, (403, No::NoLink));
    let mut taken = Rig::new();
    let (second_id, _) = taken.add_key(0, 1);
    let extra = taken.extra.clone();
    taken.edit(|written| session_mut(written, &extra).key = second_id);
    let link = invited_link(&mut taken, OTHER);
    let first_id = taken.book.written().people[0].keys[0].id.clone();
    let body = json!({"person": OWNER, "key": first_id}).to_string();
    taken.ok("take link owners key", "take-key", &body, Some(&extra));
    taken.no("link after take-key", "look", &look_body(&link), None, (403, No::NoLink));
    let mut expired = Rig::new();
    let main = expired.main.clone();
    let link = invited_link(&mut expired, OTHER);
    expired.expire_main();
    expired.no("expire link owner", "me", "{}", Some(&main), (401, No::SignedOut));
    expired.no("link after expiry", "look", &look_body(&link), None, (403, No::NoLink));
}

#[test]
fn keeps_tracks_changes_other_than_last_used() {
    let mut rig = Rig::new();
    rig.clock += 1_000;
    rig.stopwatch += 1_000;
    let main = rig.main.clone();
    let people = rig.ok("last_used alone", "people", "{}", Some(&main));
    assert!(!people.keeps, "last_used alone required a disk write");
    assert_eq!(session_ref(rig.book.written(), &main).last_used, rig.clock);
    let invite = rig.ok("link alone", "invite", &invite_body(Some(OTHER)), Some(&main));
    assert!(!invite.keeps, "a link is not book data");
    let body = json!({"session": mark(&rig.other)}).to_string();
    assert!(rig.ok("book change", "end", &body, Some(&main)).keeps, "removed session was not marked");
    assert!(!rig.ok("no book change", "end", &body, Some(&main)).keeps, "missing session was marked");
}

#[test]
fn five_thousand_questions_keep_the_book_valid() {
    let mut rig = Rig::new();
    let unknown = session_word(200);
    for index in 0_usize..5_000 {
        let &(name, fixed_body) = &QUESTIONS[index % QUESTIONS.len()];
        let mut body = if name == "invite" { invite_body(Some(OTHER)) } else { fixed_body.to_owned() };
        if index % 11 == 0 {
            body = "[]".to_owned();
        }
        let session = if name == "sign-out" {
            None
        } else {
            match index % 4 {
                0 => Some(rig.main.clone()),
                1 => Some(rig.other.clone()),
                2 => Some(unknown.clone()),
                _ => None,
            }
        };
        let had_open_session = session.as_ref().is_some_and(|word| {
            let mark = mark(word);
            rig.book.written().sessions.iter().any(|session| session.mark == mark)
        });
        let reply = rig.ask("five thousand", name, &body, session.as_deref(), index % 5 != 0);
        if needs_session(name) && reply.status == 200 {
            assert!(had_open_session, "{index}: {name} returned 200 without an open session");
        }
        let text = rig.book.written().write();
        let read = Written::read(&text).unwrap();
        assert!(&read == rig.book.written(), "{index}: book did not survive its own text");
        assert_eq!(read.people.iter().filter(|person| person.owner).count(), 1, "{index}: owner count changed");
    }
}
