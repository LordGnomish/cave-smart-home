//! The four files of the owner. They are only read.

use graviola::hashing::{Hash, Sha256};
use rustls::pki_types::{CertificateDer, pem::PemObject};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::{fs::OpenOptions, io::read_to_string, net::Ipv4Addr, path::Path};
use x509_cert::{Certificate, der::Decode, ext::pkix::BasicConstraints};

/// Reads the address, the port and the number of the bridge.
pub fn read_binding(folder: &Path) -> Option<(Ipv4Addr, u16, String)> {
    let text = read_file(folder, "binding.json", 0o022)?;
    let binding: serde_json::Value = serde_json::from_str(&text).ok()?;
    let port = binding["port"].as_u64().filter(|port| (1..=65535).contains(port))?;
    let number = binding["bridge_id"].as_str()?.to_owned();
    let is_right = number.len() == 16 && number.bytes().all(|letter| letter.is_ascii_hexdigit());
    is_right.then_some((binding["ip"].as_str()?.parse().ok()?, port as u16, number))
}

/// Reads the certificate of the authority. Its checksum has to be right.
pub fn read_authority(folder: &Path) -> Option<CertificateDer<'static>> {
    let text = read_file(folder, "ca.pem", 0o022)?;
    let mut found = CertificateDer::pem_slice_iter(text.as_bytes());
    let (Some(Ok(der)), None) = (found.next(), found.next()) else { return None };
    let sum = Sha256::hash(&der);
    let sum: String = sum.as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
    let is_right = sum == read_file(folder, "ca.sha256", 0o022)?;
    // The certificate that a bridge has signed itself is no authority, even if the owner trusts it.
    let parsed = Certificate::from_der(&der).ok()?;
    let limits = parsed.tbs_certificate().get_extension::<BasicConstraints>().ok()??.1;
    (is_right && limits.ca).then_some(der)
}

pub fn read_key(folder: &Path) -> Option<String> {
    let key = read_file(folder, "app.key", 0o077)?;
    (!key.is_empty() && key.bytes().all(|letter| letter.is_ascii_graphic())).then_some(key)
}

/// Reads a file. It must not be a link, and nobody else may have the rights that are given here.
fn read_file(folder: &Path, name: &str, closed: u32) -> Option<String> {
    let mut options = OpenOptions::new();
    let file = options.read(true).custom_flags(libc::O_NOFOLLOW).open(folder.join(name)).ok()?;
    let about = file.metadata().ok()?;
    let is_right = about.nlink() == 1 && about.mode() & closed == 0;
    is_right.then(|| read_to_string(file).ok()).flatten().map(|text| text.trim_end().to_owned())
}
