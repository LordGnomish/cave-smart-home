mod device;

use device::{Device, HANDLE, HOST, ORIGIN, UP, b64, decode, parse, ready};
use house::passkey::{Handle, Key, Passkeys, Why};
use house::question::Address;
use serde_json::Value;
use std::collections::HashSet;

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
