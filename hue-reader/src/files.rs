//! The folder of the owner and its four files. They are only read.

use graviola::hashing::{Hash, Sha256};
use rustls::{RootCertStore, pki_types::CertificateDer, pki_types::pem::PemObject};
use std::os::{fd::AsRawFd, unix::fs::MetadataExt, unix::fs::OpenOptionsExt};
use std::{fs::File, fs::metadata, io, io::read_to_string, net::Ipv4Addr, path::Path};
use x509_cert::{Certificate, der::Decode, ext::pkix::BasicConstraints};

pub(crate) enum OpenError {
    Io(io::Error),
    NotSafe,
}

/// Opens the folder. The files are read through it, so nobody can put another one in its place.
pub fn open_folder(path: &Path) -> Option<File> {
    // With a slash at the end of the path, the system would follow a link.
    open(path.components().as_path(), libc::O_DIRECTORY, 0o022).ok()
}

/// Reads the address, the port and the number of the bridge.
pub fn read_binding(folder: &File) -> Option<(Ipv4Addr, u16, String)> {
    let text = read_file(folder, "binding.json", 0o022)?;
    let binding: serde_json::Value = serde_json::from_str(&text).ok()?;
    let port = binding["port"].as_u64().filter(|port| (1..=65535).contains(port))?;
    let number = binding["bridge_id"].as_str()?.to_owned();
    let is_number = number.len() == 16 && number.bytes().all(|letter| letter.is_ascii_hexdigit());
    // Each field has one colon, and no right value has one. So this finds a field twice as well.
    let is_right = is_number && text.matches(':').count() == 3;
    is_right.then_some((binding["ip"].as_str()?.parse().ok()?, port as u16, number))
}

/// Reads the certificate of the authority. Its checksum has to be right.
pub fn read_authority(folder: &File) -> Option<RootCertStore> {
    let text = read_file(folder, "ca.pem", 0o022)?;
    let mut found = CertificateDer::pem_slice_iter(text.as_bytes());
    let (Some(Ok(der)), None) = (found.next(), found.next()) else { return None };
    let sum = Sha256::hash(&der);
    let sum: String = sum.as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
    let is_right = sum == read_file(folder, "ca.sha256", 0o022)?;
    // The certificate that a bridge has signed itself is no authority, even if the owner trusts it.
    let parsed = Certificate::from_der(&der).ok()?;
    let limits = parsed.tbs_certificate().get_extension::<BasicConstraints>().ok()??.1;
    let mut store = RootCertStore::empty();
    (is_right && limits.ca && store.add(der).is_ok()).then_some(store)
}

pub fn read_key(folder: &File) -> Option<String> {
    let key = read_file(folder, "app.key", 0o077)?;
    let is_right = (1..=256).contains(&key.len()) && key.bytes().all(|it| it.is_ascii_graphic());
    is_right.then_some(key)
}

fn read_file(folder: &File, name: &str, closed: u32) -> Option<String> {
    let path = format!("/proc/self/fd/{}/{name}", folder.as_raw_fd());
    let file = open(path.as_ref(), 0, closed).ok()?;
    let about = file.metadata().ok()?;
    (about.len() <= 64 * 1024)
        .then(|| read_to_string(file).ok())
        .flatten()
        .map(|text| text.trim_end().to_owned())
}

/// Opens only what is no link, belongs to us or to root, and gives nobody else the closed rights.
/// A file also has to be ordinary and have one name.
pub(crate) fn open(path: &Path, kind: i32, closed: u32) -> Result<File, OpenError> {
    // Without O_NONBLOCK, a pipe would hold us until somebody writes into it.
    let flags = libc::O_NOFOLLOW | libc::O_NONBLOCK | kind;
    let file = File::options().read(true).custom_flags(flags).open(path).map_err(|error| {
        if error.raw_os_error() == Some(libc::ELOOP) {
            OpenError::NotSafe
        } else {
            OpenError::Io(error)
        }
    })?;
    let about = file.metadata().map_err(OpenError::Io)?;
    let user = metadata("/proc/self").map_err(OpenError::Io)?.uid();
    let right_kind = if kind == libc::O_DIRECTORY {
        about.is_dir()
    } else {
        about.is_file() && about.nlink() == 1
    };
    let is_safe = right_kind && [0, user].contains(&about.uid()) && about.mode() & closed == 0;
    if is_safe { Ok(file) } else { Err(OpenError::NotSafe) }
}
