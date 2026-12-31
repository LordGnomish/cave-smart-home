//! Books for the tests of `house::book_2`, and the small things in them.
#![allow(dead_code)] // Each file of tests takes another part of it.

use house::written::{Key, Person, Session, Written};

pub const T0: u64 = 1_000_000_000_000;

pub fn mark(n: u8) -> String {
    format!("{n:064x}")
}

pub const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

// The id of a passkey: base64url of the 8 bytes of n, without padding, 11 signs.
pub fn key_id(n: u64) -> String {
    let mut out = String::with_capacity(11);
    for chunk in n.to_be_bytes().chunks(3) {
        let w = u32::from(chunk[0]) << 16
            | u32::from(chunk.get(1).copied().unwrap_or(0)) << 8
            | u32::from(chunk.get(2).copied().unwrap_or(0));
        out.push(B64[(w >> 18) as usize & 63] as char);
        out.push(B64[(w >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(B64[(w >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(B64[w as usize & 63] as char);
        }
    }
    out
}

pub fn a_key(id: &str, made: u64, passkey: &str) -> Key {
    Key { id: id.into(), made, passkey: passkey.into() }
}

pub fn a_person(id: &str, name: &str, handle: u8, owner: bool, keys: Vec<Key>) -> Person {
    Person { id: id.into(), name: name.into(), handle: [handle; 16], owner, rooms: None, keys }
}

pub fn a_session(mark: &str, person: &str, key: &str, began: u64, used: u64, yes: u64) -> Session {
    Session { mark: mark.into(), person: person.into(), key: key.into(), began, last_used: used, last_yes: yes }
}

/// A book that the house would read. No test begins with another one, unless it says so.
pub fn a_written(latest: u64, people: Vec<Person>, sessions: Vec<Session>) -> Written {
    let written = Written { latest, new_owner_key: None, people, sessions };
    if let Err(why) = Written::read(&written.write()) {
        panic!("the house would refuse this book: {why}");
    }
    written
}

pub fn base_written() -> Written {
    a_written(
        T0,
        vec![
            a_person("ada", "ada", 1, true, vec![a_key(&key_id(1), T0 - 10, "a1")]),
            a_person("bert", "bert", 2, false, vec![a_key(&key_id(2), T0 - 10, "b1")]),
        ],
        vec![a_session(&mark(1), "ada", &key_id(1), T0 - 5, T0 - 5, T0 - 5)],
    )
}

pub fn a_bad(is: fn(&str) -> bool) -> String {
    for text in ["", " ", "with a space", "\u{1}x", &"x".repeat(300)] {
        if !is(text) {
            return String::from(text);
        }
    }
    panic!("no text was refused")
}
