//! A device with one passkey, and the browser around it, as a test plays them. The one who tests changes what shall be wrong.
#![allow(dead_code)] // Each file of tests takes another part of it.

use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const ORIGIN: &str = "https://home.example.com:8443";
pub const HOST: &str = "home.example.com";
pub const HANDLE: [u8; 16] = [3; 16];
pub const UP: u8 = 0x01;
pub const UV: u8 = 0x04;
pub const BE: u8 = 0x08;
pub const BS: u8 = 0x10;
pub const AT: u8 = 0x40;

#[derive(Clone, Copy)]
pub enum Cose {
    Es256,
    Rs256,
    Es384,
}

#[derive(Clone)]
pub struct Device {
    pub seed: [u8; 32],
    pub id: Vec<u8>,
    pub raw_id: Option<Vec<u8>>,
    pub handle: Option<Vec<u8>>,
    pub challenge: String,
    pub client_type: String,
    pub credential_type: String,
    pub origin: String,
    pub cross_origin: Option<bool>,
    pub top_origin: Option<String>,
    pub rp_id: String,
    pub flags: u8,
    pub count: u32,
    pub cose: Cose,
    pub hurt_signature: bool,
    pub hurt_authenticator_data: bool,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            seed: [7; 32],
            id: b"first-key".to_vec(),
            raw_id: None,
            handle: Some(HANDLE.to_vec()),
            challenge: String::new(),
            client_type: String::new(),
            credential_type: "public-key".to_owned(),
            origin: ORIGIN.to_owned(),
            cross_origin: None,
            top_origin: None,
            rp_id: HOST.to_owned(),
            flags: UP | UV,
            count: 0,
            cose: Cose::Es256,
            hurt_signature: false,
            hurt_authenticator_data: false,
        }
    }
}

impl Device {
    fn client_data(&self, creation: bool) -> Vec<u8> {
        let standard = if creation { "webauthn.create" } else { "webauthn.get" };
        let kind = if self.client_type.is_empty() { standard } else { &self.client_type };
        let mut value = json!({
            "type": kind, "challenge": self.challenge, "origin": self.origin
        });
        if let Some(cross) = self.cross_origin {
            value["crossOrigin"] = json!(cross);
        }
        if let Some(top) = &self.top_origin {
            value["topOrigin"] = json!(top);
        }
        serde_json::to_vec(&value).unwrap()
    }

    fn cose(&self) -> Vec<u8> {
        match self.cose {
            Cose::Es256 => {
                let point = SigningKey::from_slice(&self.seed).unwrap().verifying_key().to_sec1_point(false);
                let mut out = vec![0xa5, 1, 2, 3, 0x26, 0x20, 1, 0x21, 0x58, 0x20];
                out.extend_from_slice(point.x().unwrap());
                out.extend_from_slice(&[0x22, 0x58, 0x20]);
                out.extend_from_slice(point.y().unwrap());
                out
            }
            Cose::Es384 => {
                let mut out = vec![0xa5, 1, 2, 3, 0x38, 0x22, 0x20, 2, 0x21, 0x58, 0x30];
                out.extend(hex(
                    "aa87ca22be8b05378eb1c71ef320ad746e1d3b628ba79b9859f741e082542a385502f25dbf55296c3a545e3872760ab7",
                ));
                out.extend([0x22, 0x58, 0x30]);
                out.extend(hex(
                    "3617de4a96262c6f5d9e98bf9292dc29f8f41dbd289a147ce9da3113b5f0b8c00a60b1ce1d7e819d7a431d7c90ea0e5f",
                ));
                out
            }
            Cose::Rs256 => {
                let mut modulus = vec![0x5a; 256];
                modulus[0] = 0xc0;
                modulus[255] = 0x5b;
                let mut out = vec![0xa4, 1, 3, 3, 0x39, 1, 0, 0x20, 0x59, 1, 0];
                out.extend(modulus);
                out.extend([0x21, 0x43, 1, 0, 1]);
                out
            }
        }
    }

    fn authenticator_data(&self, creation: bool) -> Vec<u8> {
        let mut out = Sha256::digest(self.rp_id.as_bytes()).to_vec();
        out.push(self.flags | if creation { AT } else { 0 });
        out.extend(self.count.to_be_bytes());
        if creation {
            out.extend([0; 16]);
            out.extend((self.id.len() as u16).to_be_bytes());
            out.extend(&self.id);
            out.extend(self.cose());
        }
        out
    }

    pub fn registration(&self) -> String {
        let client = self.client_data(true);
        let auth = self.authenticator_data(true);
        let mut attestation = vec![0xa3];
        cbor_text(&mut attestation, b"fmt");
        cbor_text(&mut attestation, b"none");
        cbor_text(&mut attestation, b"attStmt");
        attestation.push(0xa0);
        cbor_text(&mut attestation, b"authData");
        cbor_bytes(&mut attestation, &auth);
        json!({
            "id": b64(&self.id),
            "rawId": b64(self.raw_id.as_deref().unwrap_or(self.id.as_slice())),
            "response": {
                "clientDataJSON": b64(&client), "attestationObject": b64(&attestation)
            },
            "type": self.credential_type, "clientExtensionResults": {}
        })
        .to_string()
    }

    pub fn authentication(&self) -> String {
        let client = self.client_data(false);
        let mut auth = self.authenticator_data(false);
        let mut signed = auth.clone();
        signed.extend_from_slice(&Sha256::digest(&client));
        let signer = SigningKey::from_slice(&self.seed).unwrap();
        let signature: Signature = signer.sign(&signed);
        let mut der = signature.to_der().as_bytes().to_vec();
        if self.hurt_signature {
            let last = der.len() - 1;
            der[last] ^= 1;
        }
        if self.hurt_authenticator_data {
            auth[36] ^= 1;
        }
        let mut value = json!({
            "id": b64(&self.id),
            "rawId": b64(self.raw_id.as_deref().unwrap_or(self.id.as_slice())),
            "response": {
                "clientDataJSON": b64(&client), "authenticatorData": b64(&auth),
                "signature": b64(&der)
            },
            "type": self.credential_type, "clientExtensionResults": {}
        });
        if let Some(handle) = &self.handle {
            value["response"]["userHandle"] = json!(b64(handle));
        }
        value.to_string()
    }
}

pub fn cbor_text(out: &mut Vec<u8>, text: &[u8]) {
    out.push(0x60 + text.len() as u8);
    out.extend_from_slice(text);
}

pub fn cbor_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    if bytes.len() < 256 {
        out.extend([0x58, bytes.len() as u8]);
    } else {
        out.push(0x59);
        out.extend((bytes.len() as u16).to_be_bytes());
    }
    out.extend_from_slice(bytes);
}

pub fn b64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        out.push(ALPHABET[usize::from(a >> 2)] as char);
        out.push(ALPHABET[usize::from(((a & 3) << 4) | (b >> 4))] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[usize::from(((b & 15) << 2) | (c >> 6))] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[usize::from(c & 63)] as char);
        }
    }
    out
}

pub fn decode(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buffer = 0_u32;
    let mut bits = 0_u32;
    for byte in text.bytes() {
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => panic!("invalid base64url in options"),
        };
        buffer = (buffer << 6) | u32::from(digit);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    out
}

pub fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap()).collect()
}

pub fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// The device with what the page has got from the house, unless the test has said another challenge.
pub fn ready(device: &Device, options: &Value) -> Device {
    let mut device = device.clone();
    if device.challenge.is_empty() {
        device.challenge = options["challenge"].as_str().unwrap().to_owned();
    }
    device
}
