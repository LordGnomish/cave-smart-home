//! Reads the lamps of one Hue bridge, and cannot change them. The manual is `docs/hue-reader.md`.
//! This is Rust and not Rattle, because Rattle has no network and no TLS today.
#![forbid(unsafe_code)]

mod answer;
mod files;
mod proof;
#[cfg(test)]
mod tests;

use proof::Proof;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use rustls_graviola::default_provider;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::{fmt, path::Path, sync::Arc, sync::mpsc, thread, time::Duration, time::Instant};

/// For all of it together: connecting, the proof, the question and the last byte of the answer.
const TIME_LIMIT: Duration = Duration::from_secs(10);

/// All that can be asked. Each question is about the whole house.
#[derive(Clone, Copy, Debug)]
pub enum Question {
    Lights,
    Rooms,
    Devices,
    Connections,
}

/// Why there is no answer: a word out of this list, never a text from the bridge or from a file.
/// After `NoProof` somebody has to look: the other side could not prove that it is our bridge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    OldProcessor,
    BadBinding,
    AddressNotPrivate,
    BadAuthority,
    BadKey,
    NoConnection,
    TooLate,
    NoProof,
    Redirect,
    OtherStatus,
    HeaderTwice,
    OtherContent,
    TooLong,
    CutOff,
    BadAnswer,
}

/// One bridge, as the owner has described it in four files.
pub struct Bridge {
    address: SocketAddr,
    key: String,
    proof: Arc<Proof>,
}

impl Bridge {
    /// Reads ca.pem, ca.sha256, binding.json and app.key out of the folder of the owner.
    pub fn from_folder(folder: &Path) -> Result<Bridge, Refusal> {
        graviola::util::is_cpu_supported().ok_or(Refusal::OldProcessor)?;
        let (ip, port, number) = files::read_binding(folder).ok_or(Refusal::BadBinding)?;
        ip.is_private().ok_or(Refusal::AddressNotPrivate)?;
        let mut authority = RootCertStore::empty();
        let der = files::read_authority(folder).ok_or(Refusal::BadAuthority)?;
        authority.add(der).or(Err(Refusal::BadAuthority))?;
        let key = files::read_key(folder).ok_or(Refusal::BadKey)?;
        let algorithms = default_provider().signature_verification_algorithms;
        let proof = Proof { authority, number, algorithms }.into();
        Ok(Bridge { address: (ip, port).into(), key, proof })
    }

    /// Asks the bridge. The answer is one JSON document, just as the bridge has sent it.
    pub fn ask(&self, question: Question) -> Result<Vec<u8>, Refusal> {
        let start = Instant::now();
        let socket = &TcpStream::connect_timeout(&self.address, TIME_LIMIT)?;
        let (tell, answer) = mpsc::channel();
        // One thread asks. This one waits for the answer, but not longer than the time limit.
        thread::scope(|scope| {
            let ask = || tell.send(self.ask_over(socket, question));
            thread::Builder::new().spawn_scoped(scope, ask)?;
            let answer = answer.recv_timeout(TIME_LIMIT.saturating_sub(start.elapsed()));
            // This ends all that still happens on the connection, and with it the other thread.
            let _ = socket.shutdown(Shutdown::Both);
            answer.unwrap_or(Err(Refusal::TooLate))
        })
    }

    fn ask_over(&self, socket: &TcpStream, question: Question) -> Result<Vec<u8>, Refusal> {
        // This is new for each question. Nothing is remembered, so each proof is a full one.
        let config = ClientConfig::builder_with_provider(Arc::new(default_provider()))
            .with_safe_default_protocol_versions()
            .or(Err(Refusal::NoProof))?
            .dangerous() // So rustls calls every proof that is not its own.
            .with_custom_certificate_verifier(self.proof.clone())
            .with_no_client_auth();
        let connection = ClientConnection::new(config.into(), self.address.ip().into());
        let mut stream = StreamOwned::new(connection.or(Err(Refusal::NoProof))?, socket);
        // rustls does the handshake first, and with it the proof. Without it nothing is sent.
        stream.write_all(self.request(question).as_bytes())?;
        // This limit stops endless lines. The body has a limit of its own.
        let mut stream = BufReader::new(stream.take(4 * 1024 * 1024));
        let document = answer::read(&mut stream)?;
        // We have asked the bridge to hang up. If it does not, we do not wait long for it.
        stream.get_ref().get_ref().sock.set_read_timeout(Some(Duration::from_millis(500)))?;
        match stream.fill_buf() {
            Ok(more) if !more.is_empty() => Err(Refusal::BadAnswer),
            _ => Ok(document),
        }
    }

    fn request(&self, question: Question) -> String {
        let name = match question {
            Question::Lights => "light",
            Question::Rooms => "room",
            Question::Devices => "device",
            Question::Connections => "zigbee_connectivity",
        };
        let (host, key) = (self.address.ip(), &self.key);
        format!(
            "GET /clip/v2/resource/{name} HTTP/1.1\r\nHost: {host}\r\nhue-application-key: {key}\r\n\
             Accept: application/json\r\nConnection: close\r\n\r\n"
        )
    }
}

/// Shows nothing, because the key is in there.
impl fmt::Debug for Bridge {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Bridge")
    }
}

/// Our word for what went wrong on the connection.
impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Refusal {
        match error.kind() {
            ErrorKind::UnexpectedEof => Refusal::CutOff,
            // rustls says this if the proof fails, or if somebody changes something on the way.
            ErrorKind::InvalidData => Refusal::NoProof,
            _ => Refusal::NoConnection,
        }
    }
}
