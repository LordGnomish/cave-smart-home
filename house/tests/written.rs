use house::written::{Key, Person, Session, Written};

const HANDLE: &str = "AAAAAAAAAAAAAAAAAAAAAA";
const MAX_MOMENT: u64 = 9_007_199_254_740_991;
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const EXAMPLE: &str = concat!(
    "{\"form\":\"house-book-2\",\"latest\":5000,\"new_owner_key\":null,\"people\":[",
    "\n{\"id\":\"person-1\",\"name\":\"Alex\",\"handle\":\"AAAAAAAAAAAAAAAAAAAAAA\",",
    "\"owner\":true,\"rooms\":null,\"keys\":[{\"id\":\"q83v\",\"made\":1000,",
    "\"passkey\":\"abc\"},{\"id\":\"q80\",\"made\":2000,\"passkey\":\"def\"}]},",
    "\n{\"id\":\"person-2\",\"name\":\"Robin\",\"handle\":\"_____________________w\",",
    "\"owner\":false,\"rooms\":[\"room-1\",\"room-2\"],\"keys\":[]}",
    "\n],\"sessions\":[",
    "\n{\"mark\":\"000000000000000000000000000000000000000000000000000000000000000a\",",
    "\"person\":\"person-1\",\"key\":\"q83v\",\"began\":1000,",
    "\"last_used\":2000,\"last_yes\":1500}\n]}"
);

type Fields = Vec<(&'static str, String)>;

fn mark(number: usize) -> String {
    format!("{number:064x}")
}

fn base() -> Written {
    Written {
        latest: 5000,
        new_owner_key: None,
        people: vec![Person {
            id: "person-1".into(),
            name: "Alex".into(),
            handle: [0; 16],
            owner: true,
            rooms: Some(vec!["room-1".into()]),
            keys: vec![Key { id: "q83v".into(), made: 1000, passkey: "abc".into() }],
        }],
        sessions: vec![Session {
            mark: mark(10),
            person: "person-1".into(),
            key: "q83v".into(),
            began: 1000,
            last_used: 2000,
            last_yes: 1500,
        }],
    }
}

fn example() -> Written {
    let mut book = base();
    book.people[0].rooms = None;
    book.people[0].keys.push(Key { id: "q80".into(), made: 2000, passkey: "def".into() });
    book.people.push(Person {
        id: "person-2".into(),
        name: "Robin".into(),
        handle: [255; 16],
        owner: false,
        rooms: Some(vec!["room-1".into(), "room-2".into()]),
        keys: vec![],
    });
    book
}

fn person_at(index: usize, owner: bool) -> Person {
    Person {
        id: format!("person-{}", index + 2),
        name: "Alex".into(),
        handle: ((index + 1) as u128).to_be_bytes(),
        owner,
        rooms: None,
        keys: vec![],
    }
}

fn key_at(index: usize) -> Key {
    Key { id: base64url(&(index as u128).to_be_bytes()), made: 0, passkey: "abc".into() }
}

fn base64url(bytes: &[u8]) -> String {
    let mut result = String::new();
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = if chunk.len() > 1 { chunk[1] } else { 0 };
        let c = if chunk.len() > 2 { chunk[2] } else { 0 };
        result.push(ALPHABET[(a >> 2) as usize] as char);
        result.push(ALPHABET[(((a & 3) << 4) | (b >> 4)) as usize] as char);
        if chunk.len() > 1 {
            result.push(ALPHABET[(((b & 15) << 2) | (c >> 6)) as usize] as char);
        }
        if chunk.len() > 2 {
            result.push(ALPHABET[(c & 63) as usize] as char);
        }
    }
    result
}

fn read_ok(text: &str, case: &str) -> Written {
    match Written::read(text) {
        Ok(book) => book,
        Err(error) => panic!("{case}: unexpected refusal: {error}"),
    }
}

fn accept(book: &Written, case: &str) {
    let text = book.write();
    let decoded = read_ok(&text, case);
    assert!(&decoded == book, "{case}: values changed");
    assert_eq!(decoded.write(), text, "{case}: second write changed the text");
}

fn refuse(text: &str, place: &str, case: &str) -> String {
    let error = match Written::read(text) {
        Err(error) => error,
        Ok(_) => panic!("{case}: invalid book was accepted"),
    };
    assert!(error.starts_with(place), "{case}: wrong place: {error}");
    assert!(!error.contains('\n'), "{case}: error is not one line: {error}");
    const FIELD_NAMES: &[&str] = &[
        "form",
        "latest",
        "new_owner_key",
        "people",
        "sessions",
        "id",
        "name",
        "handle",
        "owner",
        "rooms",
        "keys",
        "made",
        "passkey",
        "mark",
        "person",
        "key",
        "began",
        "last_used",
        "last_yes",
    ];
    for word in text.split('"').skip(1).step_by(2) {
        if word.len() < 3 || word == "house-book-2" || FIELD_NAMES.contains(&word) {
            continue;
        }
        assert!(!error.contains(word), "{case}: error quotes a text value: {error}");
    }
    error
}

fn invalid(book: &Written, place: &str, case: &str) {
    refuse(&book.write(), place, case);
}

fn replaced(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "test replacement is absent: {from}");
    text.replacen(from, to, 1)
}

fn quoted(text: &str) -> String {
    format!("\"{text}\"")
}

fn object(fields: &Fields) -> String {
    let body = fields.iter().map(|(name, value)| format!("\"{name}\":{value}")).collect::<Vec<_>>().join(",");
    format!("{{{body}}}")
}

fn key_fields() -> Fields {
    vec![("id", quoted("q83v")), ("made", "1000".into()), ("passkey", quoted("abc"))]
}

fn person_fields() -> Fields {
    vec![
        ("id", quoted("person-1")),
        ("name", quoted("Alex")),
        ("handle", quoted(HANDLE)),
        ("owner", "true".into()),
        ("rooms", "[\"room-1\"]".into()),
        ("keys", format!("[{}]", object(&key_fields()))),
    ]
}

fn session_fields() -> Fields {
    vec![
        ("mark", quoted(&mark(10))),
        ("person", quoted("person-1")),
        ("key", quoted("q83v")),
        ("began", "1000".into()),
        ("last_used", "2000".into()),
        ("last_yes", "1500".into()),
    ]
}

fn book_json(people: String, sessions: String) -> String {
    object(&vec![
        ("form", quoted("house-book-2")),
        ("latest", "5000".into()),
        ("new_owner_key", "null".into()),
        ("people", people),
        ("sessions", sessions),
    ])
}

fn root_fields() -> Fields {
    vec![
        ("form", quoted("house-book-2")),
        ("latest", "5000".into()),
        ("new_owner_key", "null".into()),
        ("people", format!("[{}]", object(&person_fields()))),
        ("sessions", format!("[{}]", object(&session_fields()))),
    ]
}

fn fields_for(kind: usize) -> Fields {
    match kind {
        0 => root_fields(),
        1 => person_fields(),
        2 => key_fields(),
        _ => session_fields(),
    }
}

fn assemble(kind: usize, fields: &Fields) -> String {
    match kind {
        0 => object(fields),
        1 => book_json(format!("[{}]", object(fields)), format!("[{}]", object(&session_fields()))),
        2 => {
            let mut person = person_fields();
            person[5].1 = format!("[{}]", object(fields));
            book_json(format!("[{}]", object(&person)), format!("[{}]", object(&session_fields())))
        }
        _ => book_json(format!("[{}]", object(&person_fields())), format!("[{}]", object(fields))),
    }
}

#[test]
fn example_write_and_read() {
    let expected = example();
    assert_eq!(expected.write(), EXAMPLE, "example write");
    let decoded = read_ok(EXAMPLE, "example read");
    assert!(decoded == expected, "example values");
    assert_eq!(decoded.write(), EXAMPLE, "example second write");
}

#[test]
fn object_fields_missing_duplicate_wrong_kind_and_extra() {
    let kind_names = ["book", "person", "key", "session"];
    let parents = ["the book", "people[0]", "people[0].keys[0]", "sessions[0]"];
    for kind in 0..4 {
        let names = fields_for(kind).iter().map(|(name, _)| *name).collect::<Vec<_>>();
        for field in names {
            for mutation in 0..4 {
                let mut fields = fields_for(kind);
                let index = fields.iter().position(|(name, _)| *name == field).unwrap();
                let case = format!("{} {field} mutation {mutation}", kind_names[kind]);
                let mut place = parents[kind];
                match mutation {
                    0 => {
                        fields.remove(index);
                    }
                    1 => {
                        fields.insert(index, fields[index].clone());
                        place = "the book";
                    }
                    2 => {
                        fields[index].1 =
                            if field == "new_owner_key" || field == "rooms" { "false".into() } else { "null".into() };
                        if kind == 0 && field != "form" {
                            place = match field {
                                "latest" => "latest",
                                "new_owner_key" => "new_owner_key",
                                "people" => "people",
                                _ => "sessions",
                            };
                        }
                    }
                    _ => fields.push(("surplus", "null".into())),
                }
                refuse(&assemble(kind, &fields), place, &case);
            }
        }
    }
}

#[test]
fn reader_refusal_reasons_and_form() {
    let error = refuse("not json", "the book", "NoJson");
    assert!(error.contains("NoJson"), "NoJson reason: {error}");
    let mut large = base().write();
    large.push_str(&" ".repeat(1_048_576));
    let error = refuse(&large, "the book", "TooMuch");
    assert!(error.contains("TooMuch"), "TooMuch reason: {error}");
    let twice = replaced(&base().write(), "\"latest\":5000", "\"latest\":5000,\"latest\":5000");
    let error = refuse(&twice, "the book", "KeyTwice");
    assert!(error.contains("KeyTwice"), "KeyTwice reason: {error}");
    let form = replaced(&base().write(), "house-book-2", "house-book-1");
    refuse(&form, "the book", "wrong form");
}

#[test]
fn limits_are_exact() {
    for count in [16, 17] {
        let mut book = Written {
            latest: 0,
            new_owner_key: None,
            people: (0..count).map(|i| person_at(i, i == 0)).collect(),
            sessions: vec![],
        };
        if count == 16 {
            accept(&book, "16 people");
        } else {
            invalid(&book, "people", "17 people");
        }
        book.people.clear();
    }
    for count in [64, 65] {
        let mut book = base();
        book.people[0].rooms = Some((0..count).map(|i| format!("room-{i}")).collect());
        if count == 64 { accept(&book, "64 rooms") } else { invalid(&book, "people[0]", "65 rooms") }
    }
    for count in [8, 9] {
        let mut book = base();
        book.sessions.clear();
        book.people[0].keys = (0..count).map(key_at).collect();
        if count == 8 { accept(&book, "8 keys") } else { invalid(&book, "people[0]", "9 keys") }
    }
    for count in [16, 17] {
        let mut book = base();
        book.sessions = (0..count)
            .map(|i| Session {
                mark: mark(i),
                person: "person-1".into(),
                key: "q83v".into(),
                began: 1000,
                last_used: 2000,
                last_yes: 1500,
            })
            .collect();
        if count == 16 { accept(&book, "16 sessions") } else { invalid(&book, "sessions", "17 sessions") }
    }
    let mut book = base();
    book.people.push(person_at(0, false));
    book.people[1].keys.push(key_at(90));
    book.sessions = (0..17)
        .map(|i| Session {
            mark: mark(i),
            person: if i < 16 { "person-1".into() } else { "person-2".into() },
            key: if i < 16 { "q83v".into() } else { book.people[1].keys[0].id.clone() },
            began: 1000,
            last_used: 2000,
            last_yes: 1500,
        })
        .collect();
    accept(&book, "17 sessions shared by two people");
    for length in [2048, 2049] {
        let mut book = base();
        book.people[0].keys[0].passkey = "p".repeat(length);
        if length == 2048 {
            accept(&book, "2048 passkey signs")
        } else {
            invalid(&book, "the book", "2049 passkey signs")
        }
    }
    for bytes in [128, 129] {
        let mut book = base();
        let id = base64url(&vec![7; bytes]);
        book.people[0].keys[0].id = id.clone();
        book.sessions[0].key = id;
        if bytes == 128 {
            accept(&book, "128 key id bytes")
        } else {
            invalid(&book, "people[0].keys[0]", "129 key id bytes")
        }
    }
    let mut book = base();
    book.latest = MAX_MOMENT;
    accept(&book, "largest moment");
    book.latest = MAX_MOMENT + 1;
    invalid(&book, "latest", "moment above largest");
}

#[test]
fn moments_on_boundaries_and_number_syntax() {
    // The key was made, the session began, its last yes, its last use, and the last moment of the house. Two of them can
    // be the same, and none of them comes before the one in front of it.
    for (word, moments, is_right) in [
        ("all of them at once", [1000, 1000, 1000, 1000, 1000], true),
        ("one after the other", [1000, 2000, 3000, 4000, 5000], true),
        ("it began before its key was made", [2001, 2000, 3000, 4000, 5000], false),
        ("a yes before it began", [1000, 2000, 1999, 4000, 5000], false),
        ("the last use before the last yes", [1000, 2000, 3000, 2999, 5000], false),
        ("the last use at the last moment", [1000, 2000, 3000, 5000, 5000], true),
        ("the last use after the last moment", [1000, 2000, 3000, 5001, 5000], false),
        ("everything after the last moment", [1000, 5001, 5001, 5001, 5000], false),
    ] {
        let [made, began, last_yes, last_used, latest] = moments;
        let mut book = base();
        book.latest = latest;
        book.people[0].keys[0].made = made;
        let session = &mut book.sessions[0];
        (session.began, session.last_yes, session.last_used) = (began, last_yes, last_used);
        if is_right { accept(&book, word) } else { invalid(&book, "sessions[0]", word) }
    }
    let mut book = base();
    book.new_owner_key = Some(5000);
    accept(&book, "new owner key equals latest");
    book.new_owner_key = Some(5001);
    invalid(&book, "new_owner_key", "new owner key after latest");
    let mut book = base();
    book.sessions.clear();
    book.people[0].keys[0].made = 5000;
    accept(&book, "made equals latest");
    book.people[0].keys[0].made = 5001;
    invalid(&book, "people[0].keys[0]", "made after latest");
    let cases = [
        ("latest digits", "\"latest\":5000", "\"latest\":-1", "latest"),
        ("owner key digits", "\"new_owner_key\":null", "\"new_owner_key\":1.0", "new_owner_key"),
        ("made digits", "\"made\":1000", "\"made\":1e3", "people[0].keys[0]"),
        ("began digits", "\"began\":1000", "\"began\":-1", "sessions[0]"),
        ("used digits", "\"last_used\":2000", "\"last_used\":1.5", "sessions[0]"),
        ("yes digits", "\"last_yes\":1500", "\"last_yes\":9007199254740992", "sessions[0]"),
    ];
    for (case, from, to, place) in cases {
        refuse(&replaced(&base().write(), from, to), place, case);
    }
}

#[test]
fn duplicates_and_people_values() {
    let mut book = base();
    book.people[0].id.clear();
    invalid(&book, "people[0]", "empty person id");
    let mut book = base();
    book.people[0].name.clear();
    invalid(&book, "people[0]", "empty name");
    for length in [60, 61] {
        let mut book = base();
        book.people[0].name = "n".repeat(length);
        if length == 60 { accept(&book, "60 name letters") } else { invalid(&book, "people[0]", "61 name letters") }
    }
    let mut book = base();
    book.people[0].rooms = Some(vec!["".into()]);
    invalid(&book, "people[0]", "empty room id");
    let mut book = base();
    book.people.push(person_at(0, false));
    book.people[1].id = "person-1".into();
    invalid(&book, "people[1]", "person id twice");
    let mut book = base();
    book.people.push(person_at(0, false));
    book.people[1].handle = [0; 16];
    invalid(&book, "people[1]", "handle twice");
    let mut book = base();
    book.people[0].rooms.as_mut().unwrap().push("room-1".into());
    invalid(&book, "people[0]", "room twice for one person");
    let mut book = base();
    book.people.push(person_at(0, false));
    book.people[1].rooms = Some(vec!["room-1".into()]);
    accept(&book, "same room for two people");
    let mut book = base();
    let same = book.people[0].keys[0].clone();
    book.people[0].keys.push(same);
    book.sessions.clear();
    invalid(&book, "people[0].keys[1]", "key id twice for one person");
    let mut book = base();
    book.people.push(person_at(0, false));
    let same = book.people[0].keys[0].clone();
    book.people[1].keys.push(same);
    invalid(&book, "people[1].keys[0]", "key id twice for two people");
    let mut book = base();
    book.sessions.push(book.sessions[0].clone());
    invalid(&book, "sessions[1]", "session mark twice");
}

#[test]
fn key_id_shapes_and_handle_endings() {
    for length in (1..=12).chain(170..=172) {
        let mut book = base();
        let id = "A".repeat(length);
        book.people[0].keys[0].id = id.clone();
        book.sessions[0].key = id;
        let right = (2..=171).contains(&length) && length % 4 != 1;
        let case = format!("key id length {length}");
        if right { accept(&book, &case) } else { invalid(&book, "people[0].keys[0]", &case) }
    }
    for &last in ALPHABET {
        for remainder in [2, 3] {
            let mut book = base();
            let id = format!("{}{}", "A".repeat(remainder + 3), last as char);
            book.people[0].keys[0].id = id.clone();
            book.sessions[0].key = id;
            let allowed = if remainder == 2 { "AQgw" } else { "AEIMQUYcgkosw048" };
            let case = format!("key id remainder {remainder}, last {last}");
            if allowed.contains(last as char) {
                accept(&book, &case);
            } else {
                invalid(&book, "people[0].keys[0]", &case);
            }
        }
    }
    for id in ["", "=", "AA=", "AA+A", "AA/A", "éé"] {
        let mut book = base();
        book.people[0].keys[0].id = id.into();
        book.sessions[0].key = id.into();
        invalid(&book, "people[0].keys[0]", "key id alphabet or padding");
    }
    for &last in ALPHABET {
        let handle = format!("{}{}", "A".repeat(21), last as char);
        let text = replaced(&base().write(), HANDLE, &handle);
        let case = format!("handle last {last}");
        if "AQgw".contains(last as char) {
            read_ok(&text, &case);
        } else {
            refuse(&text, "people[0]", &case);
        }
    }
    for handle in ["A".repeat(21), "A".repeat(23), format!("{}=", "A".repeat(21))] {
        let text = replaced(&base().write(), HANDLE, &handle);
        refuse(&text, "people[0]", "handle length or alphabet");
    }
}

#[test]
fn owner_count_and_empty_book() {
    let empty = Written { latest: 0, new_owner_key: None, people: vec![], sessions: vec![] };
    assert_eq!(
        empty.write(),
        "{\"form\":\"house-book-2\",\"latest\":0,\"new_owner_key\":null,\"people\":[\n\n],\"sessions\":[\n\n]}",
        "empty arrays"
    );
    accept(&empty, "nobody at all");
    let mut book = base();
    book.people[0].owner = false;
    invalid(&book, "people", "no owner");
    let mut book = base();
    book.people.push(person_at(0, true));
    invalid(&book, "people", "two owners");
}

#[test]
fn session_links_and_marks() {
    let mut book = base();
    book.sessions[0].person = "person-missing".into();
    invalid(&book, "sessions[0]", "session person is absent");
    let mut book = base();
    book.people.push(person_at(0, false));
    book.sessions[0].person = "person-2".into();
    invalid(&book, "sessions[0]", "session uses key of another person");
    let mut book = base();
    book.sessions[0].key = "unknown-key".into();
    invalid(&book, "sessions[0]", "session key is absent");
    let good = "0123456789abcdef".repeat(4);
    let mut book = base();
    book.sessions[0].mark = good;
    accept(&book, "all mark digits");
    for bad in ["a".repeat(63), "a".repeat(65), "A".repeat(64), "g".repeat(64), "12345678".into()] {
        let mut book = base();
        book.sessions[0].mark = bad;
        invalid(&book, "sessions[0]", "bad session mark");
    }
}

#[test]
fn names_and_passkeys_round_trip() {
    for name in ["A\"lex", "A\\lex", "Renée", "李", "Ωmega"] {
        let mut book = base();
        book.people[0].name = name.into();
        accept(&book, &format!("name {name}"));
    }
    let mut book = base();
    book.people[0].name = "A\"B\\C".into();
    let text = book.write();
    assert!(text.contains(r#""name":"A\"B\\C""#), "name escaping: {text}");
    let mut book = base();
    book.people[0].keys[0].passkey = (32_u8..=126).map(char::from).collect();
    accept(&book, "every printable ASCII passkey sign");
    for (case, passkey) in
        [("empty passkey", "".into()), ("DEL passkey", "\u{7f}".into()), ("non-ASCII passkey", "é".into())]
    {
        let mut book = base();
        book.people[0].keys[0].passkey = passkey;
        invalid(&book, "people[0].keys[0]", case);
    }
}

#[test]
fn whitespace_and_field_order() {
    let mut keys = key_fields();
    keys.reverse();
    let mut person = person_fields();
    person[5].1 = format!("[{}]", object(&keys));
    person.reverse();
    let mut session = session_fields();
    session.reverse();
    let mut root = root_fields();
    root[3].1 = format!("[{}]", object(&person));
    root[4].1 = format!("[{}]", object(&session));
    root.reverse();
    let text = object(&root).replace(',', " , \n ").replace(':', " \t: ").replace('{', " { ").replace('}', " } ");
    let decoded = read_ok(&text, "white space and field order");
    assert!(decoded == base(), "reordered book values");
    assert_eq!(decoded.write(), base().write(), "reordered book canonical write");
}

#[test]
fn only_people_drops_keys_and_sessions() {
    let mut book = base();
    book.new_owner_key = Some(4000);
    book.people.push(person_at(0, false));
    let expected = Written {
        latest: book.latest,
        new_owner_key: None,
        people: book
            .people
            .iter()
            .map(|person| Person {
                id: person.id.clone(),
                name: person.name.clone(),
                handle: person.handle,
                owner: person.owner,
                rooms: person.rooms.clone(),
                keys: vec![],
            })
            .collect(),
        sessions: vec![],
    };
    let reduced = book.only_people();
    assert!(reduced == expected, "only_people values");
    accept(&reduced, "only_people can be read again");
}

fn next_random(state: &mut u64) -> u64 {
    *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    *state
}

fn random_book(seed: u64) -> Written {
    let mut random = seed + 1;
    let latest = next_random(&mut random) % 5000;
    let people_count = (next_random(&mut random) % 4) as usize;
    let owner = (next_random(&mut random) % people_count.max(1) as u64) as usize;
    let names = ["Alex", "A\"lex", "A\\lex", "Renée", "李"];
    let mut people = vec![];
    let mut sessions = vec![];
    let mut key_serial = 0;
    let mut session_serial = 0;
    for index in 0..people_count {
        let id = format!("person-{index}");
        let name = names[(next_random(&mut random) as usize) % names.len()].into();
        let mut handle = [0_u8; 16];
        handle[..8].copy_from_slice(&(index as u64 + 1).to_be_bytes());
        for byte in &mut handle[8..] {
            *byte = next_random(&mut random) as u8;
        }
        let rooms = if next_random(&mut random) % 2 == 0 {
            None
        } else {
            Some((0..next_random(&mut random) % 3).map(|room| format!("room-{room}")).collect())
        };
        let mut keys = vec![];
        for _ in 0..next_random(&mut random) % 4 {
            key_serial += 1;
            let mut key = key_at(key_serial);
            key.made = next_random(&mut random) % (latest + 1);
            let length = (next_random(&mut random) % 24 + 1) as usize;
            key.passkey = (0..length).map(|_| ((next_random(&mut random) % 95) as u8 + 32) as char).collect();
            keys.push(key);
        }
        let session_count = if keys.is_empty() { 0 } else { next_random(&mut random) % 3 };
        for _ in 0..session_count {
            let Key { id: key, made, .. } = keys[(next_random(&mut random) as usize) % keys.len()].clone();
            let mut later = |than: u64| than + next_random(&mut random) % (latest - than + 1);
            let began = later(made);
            let last_yes = later(began);
            let last_used = later(last_yes);
            sessions.push(Session { mark: mark(session_serial), person: id.clone(), key, began, last_used, last_yes });
            session_serial += 1;
        }
        people.push(Person { id, name, handle, owner: index == owner, rooms, keys });
    }
    let new_owner_key =
        if next_random(&mut random) % 3 == 0 { Some(next_random(&mut random) % (latest + 1)) } else { None };
    Written { latest, new_owner_key, people, sessions }
}

#[test]
fn thousand_random_books_round_trip() {
    for seed in 0..1000 {
        accept(&random_book(seed), &format!("random book {seed}"));
    }
}

#[test]
fn the_bytes_of_a_handle_stand_from_left_to_right() {
    let mut book = base();
    book.people[0].handle = std::array::from_fn(|place| place as u8);
    let text = book.write();
    assert!(text.contains(r#""handle":"AAECAwQFBgcICQoLDA0ODw""#), "{text}");
    accept(&book, "sixteen different bytes");
}

#[test]
fn public_traits_and_debug_names() {
    fn traits<T: Clone + Eq>() {}
    traits::<Written>();
    traits::<Person>();
    traits::<Key>();
    traits::<Session>();
    let book = example();
    let cloned = book.clone();
    assert!(cloned == book, "clone equality");
    assert_eq!(format!("{book:?}"), "Written { .. }");
    assert_eq!(format!("{:?}", book.people[0]), "Person { .. }");
    assert_eq!(format!("{:?}", book.people[0].keys[0]), "Key { .. }");
    assert_eq!(format!("{:?}", book.sessions[0]), "Session { .. }");
}
