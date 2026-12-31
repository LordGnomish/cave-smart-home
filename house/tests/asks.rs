use house::asks::{Asks, read};
use serde_json::Value;
use std::panic::catch_unwind;

const QUESTIONS: [&str; 16] = [
    "to-sign-in",
    "sign-in",
    "sign-out",
    "look",
    "to-bring",
    "bring",
    "wait",
    "me",
    "to-yes",
    "yes",
    "people",
    "invite",
    "accept",
    "refuse",
    "take-key",
    "end",
];
const BASE64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
type Fields = Vec<(&'static str, String)>;

fn ticket() -> String {
    "A".repeat(43)
}
fn link() -> String {
    "B".repeat(43)
}
fn person() -> String {
    "a".repeat(64)
}
fn session() -> String {
    "a".repeat(64)
}
fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap()
}

fn valid_fields(question: &str) -> Fields {
    match question {
        "to-sign-in" | "sign-out" | "me" | "to-yes" | "people" => vec![],
        "sign-in" | "yes" => vec![("ticket", quoted(&ticket())), ("signed", "{}".into())],
        "look" | "wait" => vec![("link", quoted(&link()))],
        "to-bring" => vec![("link", quoted(&link())), ("name", quoted("Ada"))],
        "bring" => vec![("link", quoted(&link())), ("ticket", quoted(&ticket())), ("made", "{}".into())],
        "invite" => vec![("person", quoted(&person())), ("name", quoted("Ada"))],
        "accept" => vec![("person", quoted(&person())), ("digits", quoted("012345"))],
        "refuse" => vec![("person", quoted(&person()))],
        "take-key" => vec![("person", quoted(&person())), ("key", quoted("AQ"))],
        "end" => vec![("session", quoted(&session()))],
        _ => unreachable!(),
    }
}

fn object(fields: &Fields, spaced: bool) -> String {
    let mut parts = Vec::new();
    for (key, value) in fields {
        if spaced {
            parts.push(format!(" \"{key}\" : {value} "));
        } else {
            parts.push(format!("\"{key}\":{value}"));
        }
    }
    if spaced { format!("{{\n{}\n}}", parts.join(",")) } else { format!("{{{}}}", parts.join(",")) }
}

fn expected(question: &str) -> Asks {
    match question {
        "to-sign-in" => Asks::ToSignIn,
        "sign-in" => Asks::SignIn { ticket: ticket(), signed: "{}".into() },
        "sign-out" => Asks::SignOut,
        "look" => Asks::Look { link: link() },
        "to-bring" => Asks::ToBring { link: link(), name: Some("Ada".into()) },
        "bring" => Asks::Bring { link: link(), ticket: ticket(), made: "{}".into() },
        "wait" => Asks::Wait { link: link() },
        "me" => Asks::Me,
        "to-yes" => Asks::ToYes,
        "yes" => Asks::Yes { ticket: ticket(), signed: "{}".into() },
        "people" => Asks::People,
        "invite" => Asks::Invite { person: Some(person()), name: "Ada".into() },
        "accept" => Asks::Accept { person: person(), digits: "012345".into() },
        "refuse" => Asks::Refuse { person: person() },
        "take-key" => Asks::TakeKey { person: person(), key: "AQ".into() },
        "end" => Asks::End { session: session() },
        _ => unreachable!(),
    }
}

fn with_value(question: &str, field: &str, value: String) -> String {
    let mut fields = valid_fields(question);
    let place = fields.iter_mut().find(|item| item.0 == field).unwrap();
    place.1 = value;
    object(&fields, false)
}

fn assert_right(word: &str, question: &str, body: &str, want: Asks) {
    let Some(got) = read(question, body.as_bytes()) else {
        panic!("case {word}: wrongly refused");
    };
    assert!(got == want, "case {word}: wrong value");
    assert!(format!("{got:?}") == question, "case {word}: wrong Debug");
}

fn assert_wrong(word: &str, question: &str, body: &[u8]) {
    assert!(read(question, body).is_none(), "case {word}: wrongly accepted");
}

fn wrong_value(word: &str, question: &str, field: &str, value: String) {
    let body = with_value(question, field, value);
    assert_wrong(word, question, body.as_bytes());
}

fn base64url(bytes: &[u8]) -> String {
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        text.push(BASE64URL[(a >> 2) as usize] as char);
        text.push(BASE64URL[(((a & 3) << 4) | (b >> 4)) as usize] as char);
        if chunk.len() > 1 {
            text.push(BASE64URL[(((b & 15) << 2) | (c >> 6)) as usize] as char);
        }
        if chunk.len() > 2 {
            text.push(BASE64URL[(c & 63) as usize] as char);
        }
    }
    text
}

fn noncanonical_last_signs(text: &str) -> Vec<String> {
    let mask = match text.len() % 4 {
        2 => 0x30,
        3 => 0x3c,
        _ => return vec![],
    };
    let last = text.as_bytes()[text.len() - 1];
    let index = BASE64URL.iter().position(|sign| *sign == last).unwrap() as u8;
    let mut result = Vec::new();
    for other in 0..64u8 {
        if other != index && (other & mask) == (index & mask) {
            let mut changed = text[..text.len() - 1].to_string();
            changed.push(BASE64URL[other as usize] as char);
            result.push(changed);
        }
    }
    result
}

fn same_text(json: &Value, field: &str, text: &str) -> bool {
    json.get(field).and_then(Value::as_str) == Some(text)
}

fn same_raw(json: &Value, field: &str, raw: &str) -> bool {
    match (json.get(field), serde_json::from_str::<Value>(raw)) {
        (Some(want), Ok(got)) => &got == want,
        _ => false,
    }
}

fn same_optional(json: &Value, field: &str, text: &Option<String>) -> bool {
    match text {
        Some(text) => same_text(json, field, text),
        None => json.get(field).is_some_and(|value| value.is_null()),
    }
}

fn same_values(question: &str, ask: &Asks, json: &Value) -> bool {
    if format!("{ask:?}") != question {
        return false;
    }
    match ask {
        Asks::ToSignIn | Asks::SignOut | Asks::Me | Asks::ToYes | Asks::People => true,
        Asks::SignIn { ticket, signed } | Asks::Yes { ticket, signed } => {
            same_text(json, "ticket", ticket) && same_raw(json, "signed", signed)
        }
        Asks::Look { link } | Asks::Wait { link } => same_text(json, "link", link),
        Asks::ToBring { link, name } => same_text(json, "link", link) && same_optional(json, "name", name),
        Asks::Bring { link, ticket, made } => {
            same_text(json, "link", link) && same_text(json, "ticket", ticket) && same_raw(json, "made", made)
        }
        Asks::Invite { person, name } => same_optional(json, "person", person) && same_text(json, "name", name),
        Asks::Accept { person, digits } => same_text(json, "person", person) && same_text(json, "digits", digits),
        Asks::Refuse { person } => same_text(json, "person", person),
        Asks::TakeKey { person, key } => same_text(json, "person", person) && same_text(json, "key", key),
        Asks::End { session } => same_text(json, "session", session),
    }
}

#[test]
fn all_questions_accept_both_orders_and_white_space() {
    fn needs_clone_and_eq<T: Clone + Eq>() {}
    needs_clone_and_eq::<Asks>();
    for question in QUESTIONS {
        let fields = valid_fields(question);
        let mut reversed = fields.clone();
        reversed.reverse();
        let bodies = [("forward", object(&fields, false)), ("reverse and white space", object(&reversed, true))];
        for (order, body) in bodies {
            assert_right(&format!("{question} {order}"), question, &body, expected(question));
        }
    }
    let body = with_value("to-bring", "name", "null".into());
    assert_right("to-bring null name", "to-bring", &body, Asks::ToBring { link: link(), name: None });
    let body = with_value("invite", "person", "null".into());
    assert_right("invite null person", "invite", &body, Asks::Invite { person: None, name: "Ada".into() });
}

#[test]
fn every_field_is_required_unique_typed_and_closed() {
    for question in QUESTIONS {
        let base = valid_fields(question);
        let mut more = base.clone();
        more.push(("extra", "0".into()));
        assert_wrong(&format!("{question} one field more"), question, object(&more, false).as_bytes());
        for (index, (field, _)) in base.iter().enumerate() {
            let mut missing = base.clone();
            missing.remove(index);
            assert_wrong(&format!("{question} {field} missing"), question, object(&missing, false).as_bytes());
            let mut twice = base.clone();
            let repeated = base[index].clone();
            twice.insert(index, repeated);
            assert_wrong(&format!("{question} {field} twice"), question, object(&twice, false).as_bytes());
            let mut kind = base.clone();
            kind[index].1 = "[]".into();
            assert_wrong(&format!("{question} {field} another kind"), question, object(&kind, false).as_bytes());
            let optional = (question == "to-bring" && *field == "name") || (question == "invite" && *field == "person");
            if !optional {
                let mut null = base.clone();
                null[index].1 = "null".into();
                assert_wrong(&format!("{question} {field} null"), question, object(&null, false).as_bytes());
            }
        }
    }
}

#[test]
fn question_names_must_match_exactly() {
    let body = object(&valid_fields("sign-in"), false);
    for (word, name) in [
        ("large letter", "Sign-in"),
        ("slash in front", "/sign-in"),
        ("slash behind", "sign-in/"),
        ("slashes around", "/sign-in/"),
        ("empty", ""),
        ("nearly right", "sign-inn"),
    ] {
        assert_wrong(word, name, body.as_bytes());
    }
}

#[test]
fn malformed_bodies_are_refused() {
    for (word, body) in [
        ("empty", &b""[..]),
        ("list", &b"[]"[..]),
        ("text", &b"\"text\""[..]),
        ("null", &b"null"[..]),
        ("two objects", &b"{} {}"[..]),
    ] {
        assert_wrong(word, "to-sign-in", body);
    }
    let look = object(&valid_fields("look"), false);
    let mut comma = look.clone();
    comma.pop();
    comma.push_str(",}");
    assert_wrong("comma at end", "look", comma.as_bytes());
    let mut cut = look;
    cut.pop();
    assert_wrong("cut off", "look", cut.as_bytes());
    for (word, byte) in [("not UTF-8", 0xff), ("zero sign", 0)] {
        let body = with_value("sign-in", "signed", r#"{"x":"?"}"#.into());
        let mut bytes = body.into_bytes();
        let at = bytes.iter().position(|sign| *sign == b'?').unwrap();
        bytes[at] = byte;
        assert_wrong(word, "sign-in", &bytes);
    }
}

#[test]
fn ticket_and_link_alphabet_and_length_are_checked() {
    fn marked(sign: char) -> String {
        let mut text = "A".repeat(42);
        text.push(sign);
        text
    }
    let candidates = [
        ("42 signs", "A".repeat(42)),
        ("44 signs", "A".repeat(44)),
        ("plus", marked('+')),
        ("slash", marked('/')),
        ("equals", marked('=')),
        ("space", marked(' ')),
        ("Turkish letter", marked('İ')),
    ];
    let targets: [(&str, &[&str]); 2] =
        [("ticket", &["sign-in", "bring", "yes"]), ("link", &["look", "to-bring", "bring", "wait"])];
    for (field, questions) in targets {
        for question in questions {
            for (word, text) in &candidates {
                wrong_value(&format!("{question} {field} {word}"), question, field, quoted(text));
            }
        }
    }
}

#[test]
fn session_and_digits_have_their_exact_formats() {
    for (word, text) in [
        ("63 signs", "a".repeat(63)),
        ("65 signs", "a".repeat(65)),
        ("large letter", format!("A{}", "a".repeat(63))),
        ("not hexadecimal", format!("g{}", "a".repeat(63))),
    ] {
        wrong_value(&format!("session {word}"), "end", "session", quoted(&text));
    }
    for (word, text) in [
        ("5 signs", "01234"),
        ("7 signs", "0123456"),
        ("letter", "01234a"),
        ("space", "01234 "),
        ("other script", "١٢٣٤٥٦"),
    ] {
        wrong_value(&format!("digits {word}"), "accept", "digits", quoted(text));
    }
    wrong_value("digits as number", "accept", "digits", "123456".into());
}

#[test]
fn person_uses_the_home_id_rules() {
    let invalid = [
        ("65 signs", "a".repeat(65)),
        ("large letter", format!("A{}", "a".repeat(63))),
        ("point in front", format!(".{}", "a".repeat(63))),
        ("empty", String::new()),
    ];
    for question in ["invite", "accept", "refuse", "take-key"] {
        for (word, text) in &invalid {
            wrong_value(&format!("{question} person {word}"), question, "person", quoted(text));
        }
    }
}

#[test]
fn name_uses_the_home_name_rules() {
    for question in ["to-bring", "invite"] {
        for (word, name) in [("60 signs", "n".repeat(60)), ("Turkish letters", "Işık".into())] {
            let body = with_value(question, "name", quoted(&name));
            let want = if question == "to-bring" {
                Asks::ToBring { link: link(), name: Some(name) }
            } else {
                Asks::Invite { person: Some(person()), name }
            };
            assert_right(&format!("{question} name {word}"), question, &body, want);
        }
        for (word, name) in [
            ("61 signs", "n".repeat(61)),
            ("space in front", " Ada".into()),
            ("space behind", "Ada ".into()),
            ("line end", "Ada\n".into()),
            ("invisible sign", "Ad\u{200b}a".into()),
            ("empty", String::new()),
        ] {
            wrong_value(&format!("{question} name {word}"), question, "name", quoted(&name));
        }
    }
}

#[test]
fn passkey_ids_are_canonical_unpadded_base64url() {
    for length in 1..=129usize {
        let bytes: Vec<u8> = (0..length).map(|n| ((n * 37 + 11) % 256) as u8).collect();
        let key = base64url(&bytes);
        let body = with_value("take-key", "key", quoted(&key));
        if length <= 128 {
            assert_right(
                &format!("key {length} bytes"),
                "take-key",
                &body,
                Asks::TakeKey { person: person(), key: key.clone() },
            );
        } else {
            assert_wrong("key 129 bytes", "take-key", body.as_bytes());
        }
        for other in noncanonical_last_signs(&key) {
            wrong_value(&format!("key {length} bytes noncanonical {other}"), "take-key", "key", quoted(&other));
        }
    }
    for (word, key) in
        [("empty", ""), ("1 sign", "A"), ("5 signs", "AAAAA"), ("9 signs", "AAAAAAAAA"), ("padding", "AQ==")]
    {
        wrong_value(word, "take-key", "key", quoted(key));
    }
}

#[test]
fn signed_and_made_must_be_objects() {
    let targets: [(&str, &[&str]); 2] = [("signed", &["sign-in", "yes"]), ("made", &["bring"])];
    for (field, questions) in targets {
        for question in questions {
            for value in ["null", "\"text\"", "7", "[]"] {
                wrong_value(&format!("{question} {field} {value}"), question, field, value.into());
            }
            let body = with_value(question, field, "{}".into());
            assert_right(&format!("{question} {field} empty object"), question, &body, expected(question));
        }
    }
}

#[test]
fn duplicate_names_deep_in_raw_objects_are_refused() {
    let duplicate = r#"{"deep":[{"same":1,"same":2}]}"#;
    wrong_value("duplicate deep in signed", "sign-in", "signed", duplicate.into());
    wrong_value("duplicate deep in made", "bring", "made", duplicate.into());
}

/// serde cuts `signed` and `made` out of a body that our reader has looked at, so both have to mean the same fields.
#[test]
fn a_name_with_escapes_is_the_same_name_for_both_readers() {
    let escaped = |text: &str| text.chars().map(|sign| format!("\\u{:04x}", u32::from(sign))).collect::<String>();
    for question in QUESTIONS {
        let fields = valid_fields(question);
        let plain = object(&fields, false);
        for (field, value) in &fields {
            let one = plain.replacen(&format!("\"{field}\":"), &format!("\"{}\":", escaped(field)), 1);
            assert!(one != plain);
            assert_right(&format!("{question}: {field} with escapes"), question, &one, expected(question));
            let two = format!("{},\"{}\":{value}}}", &plain[..plain.len() - 1], escaped(field));
            assert_wrong(&format!("{question}: {field} twice, once with escapes"), question, two.as_bytes());
        }
    }
    let twice = r#"{"deep":[{"same":1,"\u0073ame":2}]}"#;
    wrong_value("twice deep in signed", "sign-in", "signed", twice.into());
    wrong_value("twice deep in made", "bring", "made", twice.into());
}

#[test]
fn raw_objects_keep_their_exact_bytes() {
    let first = r#"{ "text" : "} {", "n" : 1 }"#;
    let body = format!("{{ \n \"signed\" : \t {first} \r\n , \"ticket\" : {} }}", quoted(&ticket()));
    assert_right(
        "signed first with surrounding white space",
        "sign-in",
        &body,
        Asks::SignIn { ticket: ticket(), signed: first.into() },
    );
    let last = "{\n \"deep\" : { \"ok\" : true }\n}";
    let body = format!("{{\n \"ticket\" : {}, \"signed\" : \n {last} \t\n}}", quoted(&ticket()));
    assert_right(
        "signed last with surrounding white space",
        "sign-in",
        &body,
        Asks::SignIn { ticket: ticket(), signed: last.into() },
    );
    let made = "{ \"list\" : [1, 2, 3] }";
    let body =
        format!("{{ \"made\" : \t {made} \n, \"link\" : {}, \"ticket\" : {} }}", quoted(&link()), quoted(&ticket()));
    assert_right(
        "made with surrounding white space",
        "bring",
        &body,
        Asks::Bring { link: link(), ticket: ticket(), made: made.into() },
    );
}

struct Chance(u64);

impl Chance {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0
    }
    fn pick(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }
}

#[test]
fn five_thousand_deterministic_mutations_are_survived() {
    let bases: Vec<(&str, String)> =
        QUESTIONS.into_iter().map(|question| (question, object(&valid_fields(question), false))).collect();
    let mut chance = Chance(0x6a09e667f3bcc909);
    for case in 0..5000 {
        let base = chance.pick(bases.len());
        let question = bases[base].0;
        let mut body = bases[base].1.as_bytes().to_vec();
        match chance.pick(3) {
            0 => {
                let at = chance.pick(body.len());
                let change = 1 + (chance.next() % 255) as u8;
                body[at] = body[at].wrapping_add(change);
            }
            1 => {
                let at = chance.pick(body.len());
                body.remove(at);
            }
            _ => {
                let at = chance.pick(body.len() + 1);
                body.insert(at, chance.next() as u8);
            }
        }
        let outcome = catch_unwind(|| read(question, &body));
        assert!(outcome.is_ok(), "case chance {case}: read panicked");
        if let Some(ask) = outcome.unwrap() {
            let json = serde_json::from_slice::<Value>(&body)
                .unwrap_or_else(|_| panic!("case chance {case}: accepted invalid JSON"));
            assert!(same_values(question, &ask, &json), "case chance {case}: returned values differ from serde_json");
        }
    }
}
