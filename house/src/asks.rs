//! What is asked at the door of a home: from a name and a body to one of sixteen questions. It says exactly what was
//! asked, or that the question has another form, and decides nothing about it.

use crate::forms::{are_digits, is_key_id, is_mark, is_word};
use crate::home::{is_id, is_name};
use decisions::json::{self, Kind, Value};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::{fmt, iter};

const LIMITS: json::Limits =
    json::Limits { bytes: 8192, deep: 8, values: 256, in_a_list: 32, keys: 32, in_a_text: 8192 };

/// One question with everything that came with it. `signed` and `made` are JSON objects, just as they stood in the body,
/// because the library that checks a passkey reads them by itself.
#[derive(Clone, PartialEq, Eq)]
pub enum Asks {
    ToSignIn,
    SignIn { ticket: String, signed: String },
    SignOut,
    Look { link: String },
    ToBring { link: String, name: Option<String> },
    Bring { link: String, ticket: String, made: String },
    Wait { link: String },
    Me,
    ToYes,
    Yes { ticket: String, signed: String },
    People,
    Invite { person: Option<String>, name: String },
    Accept { person: String, digits: String },
    Refuse { person: String },
    TakeKey { person: String, key: String },
    End { session: String },
}

/// Only the name of the question. What came with it opens a door, or says something about a person.
impl fmt::Debug for Asks {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Asks::ToSignIn => "to-sign-in",
            Asks::SignIn { .. } => "sign-in",
            Asks::SignOut => "sign-out",
            Asks::Look { .. } => "look",
            Asks::ToBring { .. } => "to-bring",
            Asks::Bring { .. } => "bring",
            Asks::Wait { .. } => "wait",
            Asks::Me => "me",
            Asks::ToYes => "to-yes",
            Asks::Yes { .. } => "yes",
            Asks::People => "people",
            Asks::Invite { .. } => "invite",
            Asks::Accept { .. } => "accept",
            Asks::Refuse { .. } => "refuse",
            Asks::TakeKey { .. } => "take-key",
            Asks::End { .. } => "end",
        })
    }
}

/// What was asked, or nothing when the question has another form. The name is the last part of the address.
pub fn read(name: &str, body: &[u8]) -> Option<Asks> {
    let document = json::read(body, LIMITS).ok()?;
    let (root, _) = json::first(&document)?;
    if !matches!(root.entry.kind, Kind::Object) {
        return None;
    }
    // Each question stands here with the number of its fields. Our reader takes no field twice, so a body with this
    // number and with all of them has no other one.
    let asks = match (name, how_many_fields(root)) {
        ("to-sign-in", 0) => Asks::ToSignIn,
        ("sign-in", 2) => {
            Asks::SignIn { ticket: text(root, "ticket", is_word)?, signed: object(pieces(body)?.signed)? }
        }
        ("sign-out", 0) => Asks::SignOut,
        ("look", 1) => Asks::Look { link: text(root, "link", is_word)? },
        ("to-bring", 2) => {
            Asks::ToBring { link: text(root, "link", is_word)?, name: text_or_null(root, "name", is_name)? }
        }
        ("bring", 3) => Asks::Bring {
            link: text(root, "link", is_word)?,
            ticket: text(root, "ticket", is_word)?,
            made: object(pieces(body)?.made)?,
        },
        ("wait", 1) => Asks::Wait { link: text(root, "link", is_word)? },
        ("me", 0) => Asks::Me,
        ("to-yes", 0) => Asks::ToYes,
        ("yes", 2) => Asks::Yes { ticket: text(root, "ticket", is_word)?, signed: object(pieces(body)?.signed)? },
        ("people", 0) => Asks::People,
        ("invite", 2) => {
            Asks::Invite { person: text_or_null(root, "person", is_id)?, name: text(root, "name", is_name)? }
        }
        ("accept", 2) => {
            Asks::Accept { person: text(root, "person", is_id)?, digits: text(root, "digits", are_digits)? }
        }
        ("refuse", 1) => Asks::Refuse { person: text(root, "person", is_id)? },
        ("take-key", 2) => Asks::TakeKey { person: text(root, "person", is_id)?, key: text(root, "key", is_key_id)? },
        ("end", 1) => Asks::End { session: text(root, "session", is_mark)? },
        _ => return None,
    };
    Some(asks)
}

/// Only the fields of the object itself, and not what is inside of them.
fn how_many_fields(object: Value<'_>) -> usize {
    iter::successors(json::first(object.inside), |(_, rest)| json::first(rest)).count()
}

/// The text of a field, when it has the right form.
fn text(root: Value<'_>, field: &str, is_right: fn(&str) -> bool) -> Option<String> {
    root.key(field)?.text().filter(|text| is_right(text)).map(str::to_owned)
}

/// The same for a field that may be null, which is `Some(None)`.
fn text_or_null(root: Value<'_>, field: &str, is_right: fn(&str) -> bool) -> Option<Option<String>> {
    if matches!(root.key(field)?.entry.kind, Kind::Null) {
        return Some(None);
    }
    text(root, field, is_right).map(Some)
}

/// Our reader does not keep how a value was written, so serde cuts these two out of the body.
#[derive(Deserialize)]
struct Pieces {
    signed: Option<Box<RawValue>>,
    made: Option<Box<RawValue>>,
}

fn pieces(body: &[u8]) -> Option<Pieces> {
    serde_json::from_slice(body).ok()
}

/// An object, byte for byte from its { to its }. Every other value is nothing.
fn object(piece: Option<Box<RawValue>>) -> Option<String> {
    piece.map(|piece| piece.get().to_owned()).filter(|piece| piece.starts_with('{'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORD: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNO-_";

    #[test]
    fn debug_says_only_the_name_of_the_question() {
        for (name, body) in [
            ("to-sign-in", "{}"),
            ("sign-in", r#"{"ticket":"WORD","signed":{"a":1}}"#),
            ("sign-out", "{}"),
            ("look", r#"{"link":"WORD"}"#),
            ("to-bring", r#"{"link":"WORD","name":"Alex"}"#),
            ("bring", r#"{"link":"WORD","ticket":"WORD","made":{"a":1}}"#),
            ("wait", r#"{"link":"WORD"}"#),
            ("me", "{}"),
            ("to-yes", "{}"),
            ("yes", r#"{"ticket":"WORD","signed":{"a":1}}"#),
            ("people", "{}"),
            ("invite", r#"{"person":"person-1","name":"Alex"}"#),
            ("accept", r#"{"person":"person-1","digits":"123456"}"#),
            ("refuse", r#"{"person":"person-1"}"#),
            ("take-key", r#"{"person":"person-1","key":"q83v"}"#),
            ("end", r#"{"session":"MARK"}"#),
        ] {
            let body = body.replace("WORD", WORD).replace("MARK", &"a".repeat(64));
            let asks = read(name, body.as_bytes()).expect(name);
            assert_eq!(format!("{asks:?}"), name);
            assert_eq!(format!("{asks:#?}"), name);
        }
    }

    #[test]
    fn signed_and_made_come_back_byte_for_byte() {
        let piece = "{ \"a\\u0062\\/\" :\t[1.0, -0.50e+2 ],\r\n\"\u{e4}\":\"\\\"}\u{1f511}\" }";
        let word = || WORD.to_owned();
        let body = format!("{{\"signed\" : {piece} ,\"ticket\":\"{WORD}\"}}");
        let signed = || piece.to_owned();
        assert!(read("sign-in", body.as_bytes()) == Some(Asks::SignIn { ticket: word(), signed: signed() }));
        assert!(read("yes", body.as_bytes()) == Some(Asks::Yes { ticket: word(), signed: signed() }));
        let body = format!("{{\"link\":\"{WORD}\",\"ticket\":\"{WORD}\",\"made\":\n{piece}\n}}");
        let brought = Asks::Bring { link: word(), ticket: word(), made: piece.to_owned() };
        assert!(read("bring", body.as_bytes()) == Some(brought));
    }

    #[test]
    fn a_body_has_8192_bytes_and_no_more() {
        for (length, is_right) in [(8192, true), (8193, false)] {
            let start = format!("{{\"ticket\":\"{WORD}\",\"signed\":{{\"a\":\"");
            let body = format!("{start}{}\"}}}}", "x".repeat(length - start.len() - 3));
            assert_eq!(body.len(), length);
            assert_eq!(read("sign-in", body.as_bytes()).is_some(), is_right, "{length}");
        }
    }
}
