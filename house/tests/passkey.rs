mod device;

use device::{BE, BS, Cose, Device, HANDLE, HOST, ORIGIN, UP, UV, b64, decode, parse, ready};
use house::passkey::{Handle, Key, Passkeys, Why};
use house::question::Address;
use serde_json::Value;
use std::collections::HashSet;

const OTHER_HANDLE: Handle = [4; 16];

/// One thing in an answer that is not right, and a word for it.
type Change = (&'static str, fn(&mut Device));

fn passkeys() -> Passkeys {
    Passkeys::new(&Address::new(ORIGIN).unwrap()).unwrap()
}

fn bring(device: &Device, others: &[Key]) -> Result<Key, Why> {
    let passkeys = passkeys();
    let (text, state) = passkeys.to_bring(HANDLE, "Alice", others).unwrap();
    let answer = ready(device, &parse(&text)).registration();
    passkeys.brings(state, &answer)
}

fn make_key() -> Key {
    bring(&Device::default(), &[]).unwrap()
}

#[derive(Clone, Copy, Debug)]
enum Way {
    Sign,
    Yes,
}

fn try_way(way: Way, device: &Device, key: &Key, handle: Handle) -> Result<Key, Why> {
    let passkeys = passkeys();
    match way {
        Way::Sign => {
            let (text, state) = passkeys.to_sign_in().unwrap();
            let answer = ready(device, &parse(&text)).authentication();
            passkeys.signs_in(state, &answer, handle, key)
        }
        Way::Yes => {
            let (text, state) = passkeys.to_yes(std::slice::from_ref(key)).unwrap();
            let answer = ready(device, &parse(&text)).authentication();
            passkeys.says_yes(state, &answer, handle, key)
        }
    }
}

fn without_field(text: &str, nested: bool, field: &str) -> String {
    let mut value = parse(text);
    let target = if nested { &mut value["response"] } else { &mut value };
    target.as_object_mut().unwrap().remove(field);
    value.to_string()
}

fn remember_challenge(options: &Value, seen: &mut HashSet<String>, case: &str) {
    let challenge = options["challenge"].as_str().unwrap().to_owned();
    assert!(decode(&challenge).len() >= 16, "{case}: short challenge");
    assert!(seen.insert(challenge), "{case}: repeated challenge");
}

#[test]
fn whole_way_with_growing_and_zero_counts() {
    let key = make_key();
    assert_eq!(key.id(), b64(b"first-key"));
    assert!(!key.id().contains('='));
    assert_eq!(key.count(), 0);
    let key = try_way(Way::Sign, &Device { count: 4, ..Device::default() }, &key, HANDLE).unwrap();
    assert_eq!(key.count(), 4);
    let key = try_way(Way::Yes, &Device { count: 5, ..Device::default() }, &key, HANDLE).unwrap();
    assert_eq!(key.count(), 5);

    let zero = make_key();
    let zero = try_way(Way::Sign, &Device::default(), &zero, HANDLE).unwrap();
    let zero = try_way(Way::Yes, &Device::default(), &zero, HANDLE).unwrap();
    assert_eq!(zero.count(), 0);
}

#[test]
fn creation_options_have_the_house_and_the_other_keys() {
    let first = make_key();
    let second = bring(&Device { id: b"second-key".to_vec(), ..Device::default() }, &[]).unwrap();
    let others = [first.clone(), second.clone()];
    let (text, _) = passkeys().to_bring(HANDLE, "Alice", &others).unwrap();
    let options = parse(&text);
    assert_eq!(options["rp"]["id"], HOST);
    assert_eq!(options["rp"]["name"], "Home");
    assert_eq!(options["user"]["id"], b64(&HANDLE));
    assert_eq!(options["user"]["name"], "Alice");
    assert_eq!(options["user"]["displayName"], "Alice");
    assert_eq!(options["attestation"], "none");
    let selection = &options["authenticatorSelection"];
    assert_eq!(selection["residentKey"], "required");
    assert_eq!(selection["requireResidentKey"], true);
    assert_eq!(selection["userVerification"], "required");
    let parameters = options["pubKeyCredParams"].as_array().unwrap();
    assert_eq!(parameters.len(), 1);
    assert_eq!(parameters[0]["type"], "public-key");
    assert_eq!(parameters[0]["alg"], -7);
    let excluded = options["excludeCredentials"].as_array().unwrap();
    let ids: Vec<_> = excluded.iter().map(|entry| entry["id"].as_str().unwrap()).collect();
    assert_eq!(ids, vec![first.id(), second.id()]);
    assert!(excluded.iter().all(|entry| entry["type"] == "public-key"));
}

#[test]
fn request_options_name_keys_and_use_fresh_challenges() {
    let keys = [make_key(), bring(&Device { id: b"second-key".to_vec(), ..Device::default() }, &[]).unwrap()];
    let passkeys = passkeys();
    let (sign_text, _) = passkeys.to_sign_in().unwrap();
    let sign = parse(&sign_text);
    assert_eq!(sign["userVerification"], "required");
    assert!(sign.get("allowCredentials").is_none_or(|value| value.as_array().unwrap().is_empty()));

    let (yes_text, _) = passkeys.to_yes(&keys).unwrap();
    let yes = parse(&yes_text);
    assert_eq!(yes["userVerification"], "required");
    let allowed = yes["allowCredentials"].as_array().unwrap();
    let ids: Vec<_> = allowed.iter().map(|entry| entry["id"].as_str().unwrap()).collect();
    assert_eq!(ids, vec![keys[0].id(), keys[1].id()]);
    assert!(allowed.iter().all(|entry| entry["type"] == "public-key"));
    let error = passkeys.to_yes(&[]).err().unwrap();
    assert!(matches!(error, Why::Library | Why::OtherKey));

    let mut seen = HashSet::new();
    for _ in 0..110 {
        let (text, _) = passkeys.to_sign_in().unwrap();
        remember_challenge(&parse(&text), &mut seen, "sign in");
        let (text, _) = passkeys.to_yes(std::slice::from_ref(&keys[0])).unwrap();
        remember_challenge(&parse(&text), &mut seen, "yes");
    }
}

#[test]
fn changed_parts_are_refused_for_creation_and_signatures() {
    let key = make_key();
    let changes: [Change; 6] = [
        ("another challenge", |d| d.challenge = b64(&[9; 32])),
        ("another client type", |d| d.client_type = "not-webauthn".to_owned()),
        ("another credential type", |d| d.credential_type = "wrong".to_owned()),
        ("another site in authenticator data", |d| d.rp_id = "other.example".to_owned()),
        ("UP missing", |d| d.flags &= !UP),
        ("id and rawId differ", |d| d.raw_id = Some(b"other-id".to_vec())),
    ];
    for (name, change) in changes {
        let mut device = Device::default();
        change(&mut device);
        assert!(bring(&device, &[]).is_err(), "creation case {name}");
        for way in [Way::Sign, Way::Yes] {
            assert!(try_way(way, &device, &key, HANDLE).is_err(), "signature case {name}, {way:?}");
        }
    }

    let no_uv = Device { flags: UP, ..Device::default() };
    assert_eq!(bring(&no_uv, &[]).err(), Some(Why::NotSure), "creation UV missing");
    for way in [Way::Sign, Way::Yes] {
        assert_eq!(try_way(way, &no_uv, &key, HANDLE).err(), Some(Why::NotSure), "UV missing, {way:?}");
    }

    let hurts: [Change; 2] = [
        ("one signature bit", |d| d.hurt_signature = true),
        ("authenticator data changed after signing", |d| d.hurt_authenticator_data = true),
    ];
    for (name, change) in hurts {
        let mut device = Device::default();
        change(&mut device);
        for way in [Way::Sign, Way::Yes] {
            assert!(try_way(way, &device, &key, HANDLE).is_err(), "{name}, {way:?}");
        }
    }

    let origins = [
        ("another origin", "https://other.example"),
        ("slash", "https://home.example.com:8443/"),
        ("http", "http://home.example.com:8443"),
        ("another port", "https://home.example.com:9443"),
        ("name in front", "https://www.home.example.com:8443"),
    ];
    for (name, origin) in origins {
        let device = Device { origin: origin.to_owned(), ..Device::default() };
        assert_eq!(bring(&device, &[]).err(), Some(Why::OtherAddress), "creation origin {name}");
        for way in [Way::Sign, Way::Yes] {
            assert_eq!(try_way(way, &device, &key, HANDLE).err(), Some(Why::OtherAddress), "origin {name}, {way:?}");
        }
    }
}

#[test]
fn embedded_pages_are_refused_and_cross_origin_false_is_accepted() {
    let key = make_key();
    let cases: [Change; 2] = [
        ("crossOrigin true", |d| d.cross_origin = Some(true)),
        ("topOrigin", |d| d.top_origin = Some(ORIGIN.to_owned())),
    ];
    for (name, change) in cases {
        let mut device = Device::default();
        change(&mut device);
        assert_eq!(bring(&device, &[]).err(), Some(Why::InsideOfAnotherPage), "creation {name}");
        for way in [Way::Sign, Way::Yes] {
            assert_eq!(try_way(way, &device, &key, HANDLE).err(), Some(Why::InsideOfAnotherPage), "{name}, {way:?}");
        }
    }
    let device = Device { cross_origin: Some(false), ..Device::default() };
    let made = bring(&device, &[]).unwrap();
    for way in [Way::Sign, Way::Yes] {
        let signed = Device { cross_origin: Some(false), count: 1, ..Device::default() };
        assert!(try_way(way, &signed, &made, HANDLE).is_ok(), "crossOrigin false, {way:?}");
    }
}

#[test]
fn handle_person_and_key_must_match() {
    let key = make_key();
    for (name, handle) in [("missing", None), ("15 bytes", Some(vec![0; 15])), ("17 bytes", Some(vec![0; 17]))] {
        let device = Device { handle, challenge: b64(&[4; 32]), ..Device::default() };
        assert_eq!(passkeys().who(&device.authentication()).err(), Some(Why::NoHandle), "who: {name}");
        for way in [Way::Sign, Way::Yes] {
            assert_eq!(try_way(way, &device, &key, HANDLE).err(), Some(Why::NoHandle), "{name}, {way:?}");
        }
    }

    let unchecked = Device {
        challenge: b64(&[4; 32]),
        origin: "https://other.example".to_owned(),
        hurt_signature: true,
        ..Device::default()
    }
    .authentication();
    assert_eq!(passkeys().who(&unchecked).unwrap(), (HANDLE, key.id().to_owned()));

    let other_person = Device { handle: Some(OTHER_HANDLE.to_vec()), ..Device::default() };
    let other_key = bring(&Device { id: b"other-key".to_vec(), ..Device::default() }, &[]).unwrap();
    let other_public = bring(&Device { seed: [8; 32], ..Device::default() }, &[]).unwrap();
    assert_eq!(other_public.id(), key.id());
    for way in [Way::Sign, Way::Yes] {
        assert_eq!(try_way(way, &other_person, &key, HANDLE).err(), Some(Why::OtherPerson), "response handle, {way:?}");
        assert_eq!(
            try_way(way, &Device::default(), &key, OTHER_HANDLE).err(),
            Some(Why::OtherPerson),
            "passed handle, {way:?}"
        );
        assert_eq!(
            try_way(way, &Device::default(), &other_key, HANDLE).err(),
            Some(Why::OtherKey),
            "other key, {way:?}"
        );
        assert!(try_way(way, &Device::default(), &other_public, HANDLE).is_err(), "other public half, {way:?}");
    }
}

#[test]
fn a_state_only_accepts_its_own_answer() {
    let passkeys = passkeys();
    let (first, _) = passkeys.to_bring(HANDLE, "Alice", &[]).unwrap();
    let (_, wrong) = passkeys.to_bring(HANDLE, "Alice", &[]).unwrap();
    let answer = ready(&Device::default(), &parse(&first)).registration();
    assert!(passkeys.brings(wrong, &answer).is_err(), "another creation state");

    let key = make_key();
    let (first, _) = passkeys.to_sign_in().unwrap();
    let (_, wrong) = passkeys.to_sign_in().unwrap();
    let answer = ready(&Device::default(), &parse(&first)).authentication();
    assert!(passkeys.signs_in(wrong, &answer, HANDLE, &key).is_err(), "another sign-in state");

    let (first, _) = passkeys.to_yes(std::slice::from_ref(&key)).unwrap();
    let (_, wrong) = passkeys.to_yes(std::slice::from_ref(&key)).unwrap();
    let answer = ready(&Device::default(), &parse(&first)).authentication();
    assert!(passkeys.says_yes(wrong, &answer, HANDLE, &key).is_err(), "another yes state");
}

#[test]
fn counter_rules_for_sign_in_and_yes() {
    let zero = make_key();
    let five = try_way(Way::Sign, &Device { count: 5, ..Device::default() }, &zero, HANDLE).unwrap();
    let cases = [(0, 0, Some(0)), (0, 5, Some(5)), (5, 6, Some(6)), (5, 5, None), (5, 4, None), (5, 0, None)];
    for (stored, incoming, expected) in cases {
        let old = if stored == 0 { &zero } else { &five };
        for way in [Way::Sign, Way::Yes] {
            let result = try_way(way, &Device { count: incoming, ..Device::default() }, old, HANDLE);
            match expected {
                Some(count) => assert_eq!(result.unwrap().count(), count, "counts {stored}/{incoming}, {way:?}"),
                None => assert_eq!(result.err(), Some(Why::CountDoesNotGrow), "counts {stored}/{incoming}, {way:?}"),
            }
        }
        assert_eq!(old.count(), stored, "stored key changed for {stored}/{incoming}");
    }
}

#[test]
fn creation_algorithm_id_length_and_known_id_are_checked() {
    for (name, cose) in [("RS256", Cose::Rs256), ("ES384", Cose::Es384)] {
        let device = Device { cose, ..Device::default() };
        assert_eq!(bring(&device, &[]).err(), Some(Why::Library), "algorithm {name}");
    }
    for length in [0_usize, 129] {
        let device = Device { id: vec![4; length], ..Device::default() };
        assert_eq!(bring(&device, &[]).err(), Some(Why::Library), "id length {length}");
    }
    for length in [1_usize, 128] {
        let device = Device { id: vec![4; length], ..Device::default() };
        let key = bring(&device, &[]).unwrap();
        assert_eq!(decode(key.id()).len(), length, "accepted id length {length}");
    }
    let existing = make_key();
    assert_eq!(bring(&Device::default(), &[existing]).err(), Some(Why::KnownAlready), "known id");
}

#[test]
fn key_text_round_trip_and_bad_key_texts() {
    let key = make_key();
    let saved = key.write();
    assert!(parse(&saved).is_object());
    assert!(!saved.ends_with('\n') && !saved.ends_with('\r'));
    assert_eq!(format!("{key:?}"), "Key { .. }");
    assert_eq!(key.clone().write(), saved);
    let restored = Key::read(&saved).unwrap();
    assert_eq!(restored.write(), saved);
    let opened = try_way(Way::Sign, &Device { count: 1, ..Device::default() }, &restored, HANDLE).unwrap();
    assert_eq!(opened.count(), 1);

    let mut bytes = saved.as_bytes().to_vec();
    let at = bytes.len() / 2;
    bytes[at] = if bytes[at] == b'z' { b'y' } else { b'z' };
    let changed = String::from_utf8(bytes).unwrap();
    for (name, text) in [
        ("one byte changed", changed),
        ("empty", String::new()),
        ("null", "null".to_owned()),
        ("list", "[]".to_owned()),
        ("other JSON", r#"{"other":true}"#.to_owned()),
    ] {
        if let Some(candidate) = Key::read(&text) {
            let device = Device { count: 2, ..Device::default() };
            assert!(try_way(Way::Sign, &device, &candidate, HANDLE).is_err(), "bad key text: {name}");
        }
    }
}

#[test]
fn bad_response_texts_and_missing_fields_never_stop_the_program() {
    let passkeys = passkeys();
    let key = make_key();
    let bad = [
        ("not JSON", "not json".to_owned()),
        ("empty", String::new()),
        ("null", "null".to_owned()),
        ("list", "[]".to_owned()),
        ("8192 brackets", "[".repeat(8192)),
        ("long field", format!(r#"{{"id":"{}"}}"#, "x".repeat(8000))),
    ];
    for (name, text) in bad {
        assert!(passkeys.who(&text).is_err(), "who: {name}");
        let (_, state) = passkeys.to_bring(HANDLE, "Alice", &[]).unwrap();
        assert!(passkeys.brings(state, &text).is_err(), "creation: {name}");
        let (_, state) = passkeys.to_sign_in().unwrap();
        assert!(passkeys.signs_in(state, &text, HANDLE, &key).is_err(), "sign in: {name}");
        let (_, state) = passkeys.to_yes(std::slice::from_ref(&key)).unwrap();
        assert!(passkeys.says_yes(state, &text, HANDLE, &key).is_err(), "yes: {name}");
    }

    // clientExtensionResults may be missing. The library takes that, and nothing here looks at it.
    let creation_fields = [
        ("id", false),
        ("rawId", false),
        ("response", false),
        ("type", false),
        ("clientDataJSON", true),
        ("attestationObject", true),
    ];
    for (field, nested) in creation_fields {
        let (text, state) = passkeys.to_bring(HANDLE, "Alice", &[]).unwrap();
        let answer = ready(&Device::default(), &parse(&text)).registration();
        let answer = without_field(&answer, nested, field);
        assert!(passkeys.brings(state, &answer).is_err(), "creation missing {field}");
    }
    let authentication_fields = [
        ("id", false),
        ("rawId", false),
        ("response", false),
        ("type", false),
        ("clientDataJSON", true),
        ("authenticatorData", true),
        ("signature", true),
        ("userHandle", true),
    ];
    for (field, nested) in authentication_fields {
        let (text, state) = passkeys.to_sign_in().unwrap();
        let answer = ready(&Device::default(), &parse(&text)).authentication();
        let answer = without_field(&answer, nested, field);
        assert!(passkeys.signs_in(state, &answer, HANDLE, &key).is_err(), "signature missing {field}");
    }
}

#[test]
fn backup_flags_determine_syncs_and_invalid_backup_is_refused() {
    for (name, flags, expected) in
        [("BE without BS", UP | UV | BE, true), ("BE with BS", UP | UV | BE | BS, true), ("neither", UP | UV, false)]
    {
        let key = bring(&Device { flags, ..Device::default() }, &[]).unwrap();
        assert_eq!(key.syncs(), expected, "{name}");
    }
    let invalid = Device { flags: UP | UV | BS, ..Device::default() };
    assert!(bring(&invalid, &[]).is_err(), "BS without BE");
}
