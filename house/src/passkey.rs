//! Passkeys, as the standard Web Authentication Level 3 has them. The library `webauthn-rs` checks them. This module makes
//! what the browser is asked for, hands the answer to the library, and looks itself at what the library leaves out.
//! It decides nothing about people, links and sessions, and it does not know how old a question is.

use std::fmt;

use decisions::json as reader;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use webauthn_rs::prelude::{
    AuthenticationResult, COSEAlgorithm, COSEEC2Key, COSEKey, COSEKeyType, DiscoverableAuthentication, ECDSACurve,
    Passkey, PasskeyRegistration, PublicKeyCredential, RegisterPublicKeyCredential, Url, Uuid, Webauthn,
    WebauthnBuilder, WebauthnError,
};

use crate::question::Address;

/// The text of a key is never longer. A device can send certificates that nobody has asked for, and the library would keep
/// them in the key. Without them the text has less than 800 bytes.
const LONGEST_TEXT: usize = 1024;

/// What a browser writes about its page is one flat object. The standard can add keys to it later, so there is some room.
const CLIENT_DATA: reader::Limits =
    reader::Limits { bytes: 8192, deep: 4, values: 256, in_a_list: 64, keys: 64, in_a_text: 8192 };

/// What stands for a person on his devices: 16 bytes of chance that the house gives him once.
pub type Handle = [u8; 16];

/// Why it was a no. This is for the log of the house and never goes out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// The library has said no, or it is a key that this home does not take.
    Library,
    /// The text is not the JSON of the standard.
    Form,
    OtherAddress,
    InsideOfAnotherPage,
    NoHandle,
    OtherPerson,
    OtherKey,
    KnownAlready,
    NotSure,
    CountDoesNotGrow,
}

/// Asks for passkeys at our one address, and looks at the answers.
pub struct Passkeys {
    library: Webauthn,
    address: String,
}

/// What the book holds of one passkey.
#[derive(Clone)]
pub struct Key {
    passkey: Passkey,
    id: String,
    count: u32,
    syncs: bool,
    written: String,
}

/// What has to be remembered while somebody brings a new key. Like the other two it is used up by its one try.
pub struct ToBring {
    question: PasskeyRegistration,
    others: Vec<String>,
}

pub struct ToSignIn(DiscoverableAuthentication);

pub struct ToYes {
    question: ToSignIn,
    keys: Vec<String>,
}

macro_rules! says_only_its_name {
    ($($name:ident)*) => {$(
        impl fmt::Debug for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.debug_struct(stringify!($name)).finish_non_exhaustive()
            }
        }
    )*};
}

says_only_its_name!(Passkeys Key ToBring ToSignIn ToYes);

impl Passkeys {
    /// The name of the site is the name of the host in our address. A number instead of a name is refused.
    pub fn new(address: &Address) -> Result<Passkeys, Why> {
        let address = address.text().to_owned();
        let origin = Url::parse(&address).map_err(|_| Why::Library)?;
        let host = origin.host_str().ok_or(Why::Library)?;
        let library = WebauthnBuilder::new(host, &origin).and_then(|builder| builder.rp_name("Home").build());
        Ok(Passkeys { library: library.map_err(why)?, address })
    }

    /// The options for `navigator.credentials.create`, and what has to be remembered until the answer is there.
    pub fn to_bring(&self, handle: Handle, name: &str, others: &[Key]) -> Result<(String, ToBring), Why> {
        // The library does not hear of the others. It would refuse one of them with the word for another mistake.
        let asked = self.library.start_passkey_registration(Uuid::from_bytes(handle), name, name, None);
        let (asked, question) = asked.map_err(why)?;
        let ours = json!({
            "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }],
            "authenticatorSelection": {
                "residentKey": "required", "requireResidentKey": true, "userVerification": "required",
            },
            "excludeCredentials": named(others),
        });
        Ok((options(&asked.public_key, ours)?, ToBring { question, others: ids(others) }))
    }

    /// The new key, if everything about the answer is right.
    pub fn brings(&self, state: ToBring, made: &str) -> Result<Key, Why> {
        let made: RegisterPublicKeyCredential = read(made)?;
        is_public_key(&made.type_)?;
        self.looks_at_the_page(&made.response.client_data_json)?;
        let key = Key::of(self.library.finish_passkey_registration(&made, &state.question).map_err(why)?)?;
        // The id stands in the answer three times, and the library looks only at the one that comes from the device.
        if made.id != key.id || made.raw_id != *key.passkey.cred_id() {
            return Err(Why::OtherKey);
        }
        if state.others.contains(&key.id) {
            return Err(Why::KnownAlready);
        }
        Ok(key)
    }

    /// The options for `navigator.credentials.get` when nobody knows yet who it is, and what has to be remembered.
    pub fn to_sign_in(&self) -> Result<(String, ToSignIn), Why> {
        self.asks_for(&[])
    }

    /// Who it says it is, and with which key. Nothing of that is checked yet.
    pub fn who(&self, signed: &str) -> Result<(Handle, String), Why> {
        let signed: PublicKeyCredential = read(signed)?;
        Ok((handle_of(&signed)?, signed.id))
    }

    /// The key as it has to stand in the book from now on, if everything about the answer is right.
    pub fn signs_in(&self, state: ToSignIn, signed: &str, handle: Handle, key: &Key) -> Result<Key, Why> {
        let signed: PublicKeyCredential = read(signed)?;
        is_public_key(&signed.type_)?;
        self.looks_at_the_page(&signed.response.client_data_json)?;
        if handle_of(&signed)? != handle {
            return Err(Why::OtherPerson);
        }
        if signed.id != key.id || signed.raw_id != *key.passkey.cred_id() {
            return Err(Why::OtherKey);
        }
        let answer = self.library.finish_discoverable_authentication_v2(&signed, state.0, &key.passkey);
        key.after(&answer.map_err(why)?)
    }

    /// The options to say yes with one of these keys, and what has to be remembered.
    pub fn to_yes(&self, keys: &[Key]) -> Result<(String, ToYes), Why> {
        // For a browser an empty list means any key at all.
        if keys.is_empty() {
            return Err(Why::OtherKey);
        }
        let (options, question) = self.asks_for(keys)?;
        Ok((options, ToYes { question, keys: ids(keys) }))
    }

    /// The same as `signs_in`, with one of the keys that were asked for.
    pub fn says_yes(&self, state: ToYes, signed: &str, handle: Handle, key: &Key) -> Result<Key, Why> {
        if !state.keys.contains(&key.id) {
            return Err(Why::OtherKey);
        }
        self.signs_in(state.question, signed, handle, key)
    }

    /// The library has a way of its own when the person is known. There it would let a key become one that syncs, and it
    /// would check with the key as it was at the question. So everybody is asked in the same way.
    fn asks_for(&self, keys: &[Key]) -> Result<(String, ToSignIn), Why> {
        let (asked, question) = self.library.start_discoverable_authentication().map_err(why)?;
        Ok((options(&asked.public_key, json!({ "allowCredentials": named(keys) }))?, ToSignIn(question)))
    }

    /// The library never looks at `topOrigin`, and at `crossOrigin` only for a new key. And it takes an origin that only
    /// means the same as ours, such as one with a path behind it.
    fn looks_at_the_page(&self, client_data: &[u8]) -> Result<(), Why> {
        let data = reader::read(client_data, CLIENT_DATA).map_err(|_| Why::Form)?;
        let data = reader::first(&data).filter(|(data, _)| matches!(data.entry.kind, reader::Kind::Object));
        let (data, _) = data.ok_or(Why::Form)?;
        let is_alone = data.key("crossOrigin").is_none_or(|cross| cross.truth() == Some(false));
        if !is_alone || data.key("topOrigin").is_some() {
            return Err(Why::InsideOfAnotherPage);
        }
        if data.key("origin").and_then(reader::Value::text) != Some(&self.address) {
            return Err(Why::OtherAddress);
        }
        Ok(())
    }
}

/// What the library writes down about a key, as far as this module looks at it. There is no other way to these three
/// without a feature that opens everything in a key.
#[derive(Deserialize)]
struct Written {
    cred: Inside,
}

#[derive(Deserialize)]
struct Inside {
    cred_id: String,
    counter: u32,
    user_verified: bool,
    backup_eligible: bool,
}

impl Key {
    /// Its id in base64url without `=`.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The last count that the device has said.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// Whether it can be on several devices of its person.
    pub fn syncs(&self) -> bool {
        self.syncs
    }

    /// One JSON object without a line end, of at most 1024 bytes.
    pub fn write(&self) -> String {
        self.written.clone()
    }

    /// Takes back what `write` has given, and nothing else.
    pub fn read(text: &str) -> Option<Key> {
        let key = Key::of(serde_json::from_str(text).ok()?).ok()?;
        (key.written == text).then_some(key)
    }

    /// Every key goes through here, so there is none that this home does not take.
    fn of(passkey: Passkey) -> Result<Key, Why> {
        let written = serde_json::to_string(&passkey).map_err(|_| Why::Library)?;
        let Written { cred } = serde_json::from_str(&written).map_err(|_| Why::Library)?;
        if !cred.user_verified {
            return Err(Why::NotSure);
        }
        let COSEKey { type_, key: COSEKeyType::EC_EC2(COSEEC2Key { curve, .. }) } = passkey.get_public_key() else {
            return Err(Why::Library);
        };
        // The library takes other kinds too, and the kind -7 on other curves than the one of the standard.
        let has_right_kind = *type_ == COSEAlgorithm::ES256 && *curve == ECDSACurve::SECP256R1;
        let has_right_size = (1..=128).contains(&passkey.cred_id().len()) && written.len() <= LONGEST_TEXT;
        if !has_right_kind || !has_right_size {
            return Err(Why::Library);
        }
        Ok(Key { passkey, id: cred.cred_id, count: cred.counter, syncs: cred.backup_eligible, written })
    }

    /// The key after an answer that the library has found right.
    fn after(&self, answer: &AuthenticationResult) -> Result<Key, Why> {
        if !answer.user_verified() {
            return Err(Why::NotSure);
        }
        let somebody_counts = answer.counter() != 0 || self.count != 0;
        if somebody_counts && answer.counter() <= self.count {
            return Err(Why::CountDoesNotGrow);
        }
        let mut passkey = self.passkey.clone();
        passkey.update_credential(answer).ok_or(Why::OtherKey)?;
        Key::of(passkey)
    }
}

/// Two of our own looks the library takes first. It is the same no, so it gets the same name.
fn why(error: WebauthnError) -> Why {
    match error {
        WebauthnError::UserNotVerified => Why::NotSure,
        WebauthnError::CredentialPossibleCompromise => Why::CountDoesNotGrow,
        _ => Why::Library,
    }
}

fn read<T: DeserializeOwned>(text: &str) -> Result<T, Why> {
    serde_json::from_str(text).map_err(|_| Why::Form)
}

/// The standard knows no other kind, and the library does not look.
fn is_public_key(kind: &str) -> Result<(), Why> {
    if kind == "public-key" { Ok(()) } else { Err(Why::Form) }
}

fn handle_of(signed: &PublicKeyCredential) -> Result<Handle, Why> {
    signed.get_user_unique_id().and_then(|handle| handle.try_into().ok()).ok_or(Why::NoHandle)
}

/// The options of the library as a text, with what this home wants instead.
fn options(asked: &impl Serialize, ours: Value) -> Result<String, Why> {
    let (Ok(Value::Object(mut asked)), Value::Object(ours)) = (serde_json::to_value(asked), ours) else {
        return Err(Why::Library);
    };
    asked.extend(ours);
    Ok(Value::Object(asked).to_string())
}

/// These keys as the options name them.
fn named(keys: &[Key]) -> Value {
    keys.iter().map(|key| json!({ "type": "public-key", "id": key.id })).collect()
}

fn ids(keys: &[Key]) -> Vec<String> {
    keys.iter().map(|key| key.id.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{DerSignature, SigningKey, signature::Signer};
    use sha2::{Digest, Sha256};
    use std::slice::from_ref;

    const ADDRESS: &str = "https://home.example.com:8443";
    const PERSON: Handle = *b"sixteen letters.";
    const THERE: u8 = 0x01;
    const SURE: u8 = 0x04;
    const CAN_SYNC: u8 = 0x08;

    /// A key as the first version of this module has written it. When it cannot be read any more, nobody gets in.
    const IN_THE_BOOK: &str = concat!(
        r#"{"cred":{"cred_id":"CQkJCQkJCQkJCQkJCQkJCQ","cred":{"type_":"ES256","key":{"EC_EC2":{"curve":"SECP256R1","#,
        r#""x":"HhhTL9R1TALzBB2cdc6zO4P_2BrHzk_ogsyxyYvFiW4","y":"pGwxHE4v9A3ZajZT5uRURdMt_khuztdcepDGoYiBwKM"}}},"#,
        r#""counter":0,"transports":null,"user_verified":true,"backup_eligible":false,"backup_state":false,"#,
        r#""registration_policy":"required","extensions":{"cred_protect":"Ignored","#,
        r#""hmac_create_secret":"NotRequested","appid":"NotRequested","cred_props":"Ignored"},"#,
        r#""attestation":{"data":"None","metadata":"None"},"attestation_format":"none"}}"#
    );

    fn base64url(bytes: &[u8]) -> String {
        const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut text = String::new();
        for three in bytes.chunks(3) {
            let bits = three.iter().fold(0, |bits, byte| bits << 8 | usize::from(*byte)) << (8 * (3 - three.len()));
            text.extend((0..=three.len()).map(|place| char::from(SIGNS[bits >> (18 - 6 * place) & 63])));
        }
        text
    }

    /// A device with one key, and the browser around it. Each test changes what shall be wrong.
    struct Device {
        secret: SigningKey,
        public: Vec<u8>,
        id: Vec<u8>,
        id_as_text: String,
        handle: Value,
        flags: u8,
        count: u32,
        page: Value,
    }

    fn device() -> Device {
        let secret = SigningKey::from_slice(&[7; 32]).unwrap();
        let point = secret.verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        let public = [b"\xa5\x01\x02\x03\x26\x20\x01\x21\x58\x20", x, b"\x22\x58\x20", y].concat();
        let (id, page) = (vec![9; 16], json!({ "origin": ADDRESS, "crossOrigin": false }));
        let (id_as_text, handle) = (base64url(&id), json!(base64url(&PERSON)));
        Device { secret, public, id, id_as_text, handle, flags: THERE | SURE, count: 0, page }
    }

    impl Device {
        fn client_data(&self, kind: &str, asked: &str) -> Vec<u8> {
            let mut page = self.page.clone();
            page["type"] = json!(kind);
            page["challenge"] = serde_json::from_str::<Value>(asked).unwrap()["challenge"].clone();
            page.to_string().into_bytes()
        }

        fn data(&self, flags: u8) -> Vec<u8> {
            [&Sha256::digest("home.example.com"), [flags].as_slice(), &self.count.to_be_bytes()].concat()
        }

        fn answer(&self, response: Value) -> String {
            let (id, raw_id) = (&self.id_as_text, base64url(&self.id));
            json!({ "id": id, "rawId": raw_id, "type": "public-key", "response": response, "clientExtensionResults": {} })
                .to_string()
        }

        fn makes(&self, asked: &str) -> String {
            let id_length = (self.id.len() as u16).to_be_bytes();
            let data = [&self.data(self.flags | 0x40), [0; 16].as_slice(), &id_length, &self.id, &self.public].concat();
            let object = b"\xa3\x63fmt\x64none\x67attStmt\xa0\x68authData\x59";
            let object = [object.as_slice(), &(data.len() as u16).to_be_bytes(), &data].concat();
            let client_data = base64url(&self.client_data("webauthn.create", asked));
            self.answer(json!({ "attestationObject": base64url(&object), "clientDataJSON": client_data }))
        }

        fn signs(&self, asked: &str) -> String {
            let (data, client_data) = (self.data(self.flags), self.client_data("webauthn.get", asked));
            let signature: DerSignature = self.secret.sign(&[data.as_slice(), &Sha256::digest(&client_data)].concat());
            self.answer(json!({
                "authenticatorData": base64url(&data), "clientDataJSON": base64url(&client_data),
                "signature": base64url(signature.as_bytes()), "userHandle": self.handle,
            }))
        }
    }

    fn device_with(id: Vec<u8>) -> Device {
        Device { id_as_text: base64url(&id), id, ..device() }
    }

    fn home() -> Passkeys {
        Passkeys::new(&Address::new(ADDRESS).unwrap()).unwrap()
    }

    fn brings(device: &Device, others: &[Key]) -> Result<Key, Why> {
        let (asked, state) = home().to_bring(PERSON, "Ada", others).unwrap();
        home().brings(state, &device.makes(&asked))
    }

    /// What comes of it when this device signs in with a key, and when it says yes with it.
    fn uses(device: &Device, key: &Key) -> [Result<Key, Why>; 2] {
        let (asked, state) = home().to_sign_in().unwrap();
        let signs_in = home().signs_in(state, &device.signs(&asked), PERSON, key);
        let (asked, state) = home().to_yes(from_ref(key)).unwrap();
        [signs_in, home().says_yes(state, &device.signs(&asked), PERSON, key)]
    }

    /// What is said to a new key, to somebody who signs in, and to a yes, after this one change to a device that is right.
    fn after_the_change(change: impl Fn(&mut Device)) -> [Option<Why>; 3] {
        let mut changed = device();
        change(&mut changed);
        let [signs_in, says_yes] = uses(&changed, &brings(&device(), &[]).unwrap());
        [brings(&changed, &[]).err(), signs_in.err(), says_yes.err()]
    }

    #[test]
    fn a_key_is_brought_and_signs_in_and_says_yes() {
        assert_eq!(after_the_change(|_| ()), [None; 3]);
        let mut device = Device { flags: THERE | SURE | CAN_SYNC, ..device() };
        let key = brings(&device, &[]).unwrap();
        assert_eq!((key.id(), key.count(), key.syncs()), (device.id_as_text.as_str(), 0, true));
        device.count = 5;
        let signed = device.signs(&home().to_sign_in().unwrap().0);
        assert_eq!(home().who(&signed), Ok((PERSON, device.id_as_text.clone())));
        for key in uses(&device, &key).map(Result::unwrap) {
            assert_eq!((key.count(), key.syncs()), (5, true));
            assert_eq!(Key::read(&key.write()).unwrap().count(), 5);
        }
    }

    #[test]
    fn the_browser_is_asked_for_what_this_home_wants() {
        let key = Key::read(IN_THE_BOOK).unwrap();
        let named = json!([{ "type": "public-key", "id": key.id() }]);
        let options = |text: String| serde_json::from_str::<Value>(&text).unwrap();
        let new = options(home().to_bring(PERSON, "Ada", from_ref(&key)).unwrap().0);
        assert_eq!(new["rp"], json!({ "id": "home.example.com", "name": "Home" }));
        assert_eq!(new["user"], json!({ "id": base64url(&PERSON), "name": "Ada", "displayName": "Ada" }));
        assert_eq!(new["pubKeyCredParams"], json!([{ "type": "public-key", "alg": -7 }]));
        let stays = json!({ "residentKey": "required", "requireResidentKey": true, "userVerification": "required" });
        assert_eq!(new["authenticatorSelection"], stays);
        assert_eq!((&new["attestation"], &new["excludeCredentials"]), (&json!("none"), &named));
        let anybody = options(home().to_sign_in().unwrap().0);
        assert_eq!((&anybody["userVerification"], &anybody["allowCredentials"]), (&json!("required"), &json!([])));
        let one = options(home().to_yes(&[key]).unwrap().0);
        assert_eq!((&one["userVerification"], &one["allowCredentials"]), (&json!("required"), &named));
        assert_ne!(one["challenge"], anybody["challenge"]);
    }

    #[test]
    fn a_page_inside_of_another_one_and_another_address_are_refused() {
        for (name, value, why) in [
            ("crossOrigin", json!(true), Why::InsideOfAnotherPage),
            ("topOrigin", json!(ADDRESS), Why::InsideOfAnotherPage),
            ("origin", json!("https://home.example.com"), Why::OtherAddress),
            ("origin", json!("https://a.home.example.com:8443"), Why::OtherAddress),
            ("origin", json!("https://home.example.com:8443/"), Why::OtherAddress),
        ] {
            assert_eq!(after_the_change(|device| device.page[name] = value.clone()), [Some(why); 3], "{name} {value}");
        }
        assert!(Passkeys::new(&Address::new("https://192.0.2.1").unwrap()).is_err(), "a number is no name of a site");
    }

    #[test]
    fn what_stands_in_the_client_data_is_read_as_it_stands() {
        for (more, said) in [
            (r#""crossOrigin":false,"new":{"a":[1]},"#, Ok(())),
            (r#""crossOrigin":null,"#, Err(Why::InsideOfAnotherPage)),
            (r#""topOrigin":null,"#, Err(Why::InsideOfAnotherPage)),
            (r#""cross\u004frigin":true,"#, Err(Why::InsideOfAnotherPage)),
            // For serde_json this object is the word false.
            (r#""crossOrigin":{"$serde_json::private::RawValue":"false"},"#, Err(Why::InsideOfAnotherPage)),
            (r#""crossOrigin":true,"crossOrigin":false,"#, Err(Why::Form)),
        ] {
            let text = format!(r#"{{{more}"origin":"https:\/\/home.example.com:8443"}}"#);
            assert_eq!(home().looks_at_the_page(text.as_bytes()), said, "{text}");
        }
        assert_eq!(home().looks_at_the_page(b"[]"), Err(Why::Form));
        assert_eq!(home().looks_at_the_page(b"{}"), Err(Why::OtherAddress));
    }

    #[test]
    fn the_person_and_the_key_have_to_be_the_right_ones() {
        let refused = |why| [None, Some(why), Some(why)];
        for (handle, why) in [
            (Value::Null, Why::NoHandle),
            (json!(base64url(&PERSON[1..])), Why::NoHandle),
            (json!(base64url(b"sixteen letters..")), Why::NoHandle),
            (json!(base64url(b"another person..")), Why::OtherPerson),
        ] {
            assert_eq!(after_the_change(|device| device.handle = handle.clone()), refused(why), "{handle}");
        }
        assert_eq!(after_the_change(|device| *device = device_with(vec![8; 16])), refused(Why::OtherKey));
        // It is not the same id everywhere in the answer.
        assert_eq!(after_the_change(|device| device.id_as_text = base64url(&[8; 16])), [Some(Why::OtherKey); 3]);
        assert_eq!(after_the_change(|device| device.id = vec![8; 16]), [Some(Why::OtherKey); 3]);
        assert_eq!(home().to_yes(&[]).err(), Some(Why::OtherKey));
        let (asked, state) = home().to_yes(&[brings(&device_with(vec![8; 16]), &[]).unwrap()]).unwrap();
        let not_asked_for = brings(&device(), &[]).unwrap();
        let said = home().says_yes(state, &device().signs(&asked), PERSON, &not_asked_for);
        assert_eq!(said.err(), Some(Why::OtherKey));
    }

    #[test]
    fn a_device_has_to_be_sure_and_to_count_on() {
        assert_eq!(after_the_change(|device| device.flags = THERE), [Some(Why::NotSure); 3]);
        let began_to_sync = after_the_change(|device| device.flags |= CAN_SYNC);
        assert_eq!(began_to_sync, [None, Some(Why::Library), Some(Why::Library)]);
        let key = brings(&Device { count: 5, ..device() }, &[]).unwrap();
        for count in [0, 5] {
            let said = uses(&Device { count, ..device() }, &key).map(Result::err);
            assert_eq!(said, [Some(Why::CountDoesNotGrow); 2], "{count}");
        }
        // The library is the first to say no to all of these. Here it is asked what the module says by itself.
        for (sure, count, why) in
            [(false, 6, Why::NotSure), (true, 5, Why::CountDoesNotGrow), (true, 0, Why::CountDoesNotGrow)]
        {
            let answer = json!({
                "cred_id": key.id(), "needs_update": true, "user_verified": sure, "backup_state": false,
                "backup_eligible": false, "counter": count, "extensions": {},
            });
            assert_eq!(key.after(&serde_json::from_value(answer).unwrap()).err(), Some(why), "{sure} {count}");
        }
    }

    #[test]
    fn only_a_new_key_of_the_right_kind_and_size_is_taken() {
        let key = brings(&device(), &[]).unwrap();
        assert_eq!(brings(&device(), &[key]).err(), Some(Why::KnownAlready));
        for (length, why) in [(0, Some(Why::Library)), (1, None), (128, None), (129, Some(Why::Library))] {
            assert_eq!(brings(&device_with(vec![9; length]), &[]).err(), why, "{length}");
        }
        // The kind -35 on the right curve, which the library takes.
        let mut other_kind = device();
        other_kind.public.splice(4..5, [0x38, 0x22]);
        assert_eq!(brings(&other_kind, &[]).err(), Some(Why::Library));
    }

    #[test]
    fn a_text_is_a_key_only_as_it_was_written() {
        assert_eq!(brings(&device(), &[]).unwrap().write(), IN_THE_BOOK);
        assert_eq!(Key::read(IN_THE_BOOK).unwrap().write(), IN_THE_BOOK);
        for (right, wrong) in [
            ("{", " {"),
            ("null", "null,\"more\":1"),
            ("ES256", "ES384"),
            ("P256R1", "P384R1"),
            ("verified\":true", "verified\":false"),
            ("CQkJCQkJCQkJCQkJCQkJCQ", ""),
            ("null", &format!("[{}\"usb\"]", "\"usb\",".repeat(90))),
        ] {
            assert!(Key::read(&IN_THE_BOOK.replacen(right, wrong, 1)).is_none(), "{wrong}");
        }
    }

    #[test]
    fn what_is_no_answer_is_refused_and_nothing_says_what_it_holds() {
        let (asked, state) = home().to_sign_in().unwrap();
        let signed = device().signs(&asked);
        assert!((0..signed.len()).all(|end| home().who(&signed[..end]) == Err(Why::Form)));
        let key = Key::read(IN_THE_BOOK).unwrap();
        let (_, to_bring) = home().to_bring(PERSON, "Ada", &[]).unwrap();
        let (_, to_yes) = home().to_yes(from_ref(&key)).unwrap();
        let shown = format!("{:?} {key:?} {to_bring:?} {state:?} {to_yes:?}", home());
        assert_eq!(shown, "Passkeys { .. } Key { .. } ToBring { .. } ToSignIn { .. } ToYes { .. }");
        assert_eq!(home().brings(to_bring, &signed).err(), Some(Why::Form));
    }
}
