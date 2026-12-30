//! One question and one answer over one connection, with a bound for everything that comes in.

use crate::question::Head;
use httparse::{EMPTY_HEADER, Request, Status};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// The most that is read before the empty line has come.
const HEAD_LIMIT: usize = 16_384;
const BODY_LIMIT: usize = 262_144;
const HEADER_LIMIT: usize = 64;
const TARGET_LIMIT: usize = 256;

/// Why nothing goes on with a connection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    TooLong,
    TooLate,
    Gone,
}

/// All bytes up to the first empty line, and what has come with it. `until` is the end, however the bytes come.
pub fn read_head(from: &mut TcpStream, until: Instant) -> Result<Vec<u8>, Trouble> {
    let mut bytes = Vec::with_capacity(HEAD_LIMIT);
    let mut chunk = [0_u8; 1024];

    loop {
        if bytes.len() == HEAD_LIMIT {
            return Err(Trouble::TooLong);
        }

        let left = time_left(until)?;
        from.set_read_timeout(Some(left)).map_err(|_| Trouble::Gone)?;

        let room = HEAD_LIMIT - bytes.len();
        let width = room.min(chunk.len());
        let previous = bytes.len();
        let count = match from.read(&mut chunk[..width]) {
            Ok(0) => return Err(Trouble::Gone),
            Ok(count) => count,
            Err(error) => match error.kind() {
                ErrorKind::Interrupted => continue,
                ErrorKind::WouldBlock | ErrorKind::TimedOut => {
                    return Err(Trouble::TooLate);
                }
                _ => return Err(Trouble::Gone),
            },
        };

        bytes.extend_from_slice(&chunk[..count]);
        if Instant::now() >= until {
            return Err(Trouble::TooLate);
        }

        let start = previous.saturating_sub(3);
        if head_end(&bytes[start..]).is_some() {
            return Ok(bytes);
        }
    }
}

fn head_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n").map(|start| start + 4)
}

fn time_left(until: Instant) -> Result<Duration, Trouble> {
    match until.checked_duration_since(Instant::now()) {
        Some(left) if !left.is_zero() => Ok(left),
        _ => Err(Trouble::TooLate),
    }
}

/// A right head of HTTP/1.1, cut into its pieces.
pub struct Pieces<'a> {
    method: &'a str,
    target: &'a str,
    headers: Vec<(&'a str, &'a [u8])>,
}

impl<'a> Pieces<'a> {
    pub fn of(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() > HEAD_LIMIT || !has_only_whole_lines(bytes) {
            return None;
        }

        let mut slots = [EMPTY_HEADER; HEADER_LIMIT];
        let mut request = Request::new(&mut slots);
        match request.parse(bytes) {
            Ok(Status::Complete(end)) if end == bytes.len() => {}
            _ => return None,
        }

        if request.version != Some(1) {
            return None;
        }
        let method = request.method?;
        let target = request.path?;
        if target.len() > TARGET_LIMIT {
            return None;
        }

        let headers = request.headers.iter().map(|header| (header.name, header.value)).collect();
        Some(Self { method, target, headers })
    }

    pub fn head(&self) -> Head<'_> {
        Head { method: self.method, target: self.target, headers: self.headers.as_slice() }
    }
}

/// The library also takes empty lines in front of the question, and a line that ends with `\n` alone. We do not, because a
/// program in front of the house could read such a head in another way than the house. Everything else that is not right by
/// the letter the library refuses by itself, and it gives each value without white space at its ends.
fn has_only_whole_lines(bytes: &[u8]) -> bool {
    !bytes.starts_with(b"\r")
        && !bytes.starts_with(b"\n")
        && !bytes.windows(2).any(|two| two.ends_with(b"\n") && two != b"\r\n")
}

/// What an answer brings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Json,
    Line,
    Nothing,
}

/// All bytes of an answer. A number and a kind that do not belong together become a plain 500.
pub fn answer(status: u16, kind: Kind, body: &[u8]) -> Vec<u8> {
    let valid = valid_pair(status, kind) && body.len() <= BODY_LIMIT;
    let (status, kind, body): (u16, Kind, &[u8]) = if valid { (status, kind, body) } else { (500, Kind::Nothing, b"") };

    let content_type = match kind {
        Kind::Json => "application/json",
        Kind::Line => "text/event-stream",
        Kind::Nothing => "text/plain; charset=utf-8",
    };
    let mut bytes = Vec::with_capacity(body.len() + 256);
    bytes.extend_from_slice(b"HTTP/1.1 ");
    bytes.extend_from_slice(status.to_string().as_bytes());
    bytes.extend_from_slice(b" ");
    bytes.extend_from_slice(reason(status).as_bytes());
    bytes.extend_from_slice(b"\r\nContent-Type: ");
    bytes.extend_from_slice(content_type.as_bytes());
    bytes.extend_from_slice(b"\r\n");
    if kind != Kind::Line {
        bytes.extend_from_slice(b"Content-Length: ");
        bytes.extend_from_slice(body.len().to_string().as_bytes());
        bytes.extend_from_slice(b"\r\n");
    }
    bytes.extend_from_slice(b"Cache-Control: no-store\r\n");
    bytes.extend_from_slice(b"X-Content-Type-Options: nosniff\r\n");
    bytes.extend_from_slice(b"Connection: close\r\n\r\n");
    bytes.extend_from_slice(body);
    bytes
}

fn valid_pair(status: u16, kind: Kind) -> bool {
    match status {
        200 => matches!(kind, Kind::Json | Kind::Line),
        400 | 401 | 403 | 500 | 503 => kind == Kind::Nothing,
        _ => false,
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}

/// Sends all bytes, or says why not. `until` is the end, however slowly the other side takes them.
pub fn send(to: &mut TcpStream, bytes: &[u8], until: Instant) -> Result<(), Trouble> {
    let mut sent = 0;
    while sent < bytes.len() {
        let left = time_left(until)?;
        to.set_write_timeout(Some(left)).map_err(|_| Trouble::Gone)?;

        let count = match to.write(&bytes[sent..]) {
            Ok(0) => return Err(Trouble::Gone),
            Ok(count) => count,
            Err(error) => match error.kind() {
                ErrorKind::Interrupted => continue,
                ErrorKind::WouldBlock | ErrorKind::TimedOut => {
                    return Err(Trouble::TooLate);
                }
                _ => return Err(Trouble::Gone),
            },
        };
        sent += count;
        if Instant::now() >= until {
            return Err(Trouble::TooLate);
        }
    }
    Ok(())
}

/// Whether the other side has closed the connection. It waits for nothing and takes no byte away.
pub fn is_gone(from: &TcpStream) -> bool {
    if from.set_nonblocking(true).is_err() {
        return false;
    }
    let mut byte = [0_u8; 1];
    let result = from.peek(&mut byte);
    if from.set_nonblocking(false).is_err() {
        return true;
    }

    match result {
        Ok(0) => true,
        Ok(_) => false,
        Err(error) => !matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted),
    }
}

/// Whether nothing has come, neither a byte nor the end of the connection. It waits for nothing and takes nothing away.
pub fn is_quiet(from: &TcpStream) -> bool {
    let nothing_came = from.set_nonblocking(true).is_ok()
        && from.peek(&mut [0]).is_err_and(|error| error.kind() == ErrorKind::WouldBlock);
    from.set_nonblocking(false).is_ok() && nothing_came
}

#[cfg(test)]
mod tests {
    use super::{HEAD_LIMIT, Kind, Pieces, Trouble, answer, is_quiet, read_head, send};
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;
    use std::time::{Duration, Instant};

    fn pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        (server, client)
    }

    #[test]
    fn quiet_is_a_client_that_has_not_said_anything() {
        let (mut server, mut client) = pair();
        assert!(is_quiet(&server));
        let (start, pause) = (Instant::now(), Duration::from_millis(50));
        server.set_read_timeout(Some(pause)).unwrap();
        assert!(server.read(&mut [0]).is_err() && start.elapsed() >= pause, "the connection still waits for a byte");
        client.write_all(b"x").unwrap();
        server.peek(&mut [0]).unwrap();
        assert!(!is_quiet(&server) && server.read(&mut [0; 2]).unwrap() == 1, "the byte is still there");
    }

    #[test]
    fn slow_single_bytes_stop_at_the_deadline() {
        let (mut server, mut client) = pair();
        let until = Instant::now() + Duration::from_millis(100);
        let writer = thread::spawn(move || {
            let stop = until + Duration::from_millis(1_200);
            while Instant::now() < stop {
                if client.write_all(b"x").is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(2));
            }
        });

        let result = read_head(&mut server, until);
        let finished = Instant::now();
        drop(server);
        writer.join().unwrap();

        assert_eq!(result, Err(Trouble::TooLate));
        assert!(finished >= until);
        assert!(finished < until + Duration::from_secs(1));
    }

    #[test]
    fn the_empty_line_is_found_when_it_comes_in_two_pieces() {
        let head = b"GET / HTTP/1.1\r\nHost: a\r\n\r\n";
        for behind in 1..=3 {
            let (mut server, mut client) = pair();
            let (first, second) = head.split_at(head.len() - behind);
            client.write_all(first).unwrap();
            let writer = thread::spawn(move || {
                thread::sleep(Duration::from_millis(50));
                client.write_all(second).unwrap();
                client
            });
            let until = Instant::now() + Duration::from_secs(2);
            assert_eq!(read_head(&mut server, until).as_deref(), Ok(&head[..]), "the last {behind} come later");
            writer.join().unwrap();
        }
    }

    #[test]
    fn a_head_that_is_too_long_is_none() {
        let of_length = |length| format!("GET / HTTP/1.1\r\nA: {}\r\n\r\n", "x".repeat(length - 23)).into_bytes();
        assert_eq!(of_length(HEAD_LIMIT).len(), HEAD_LIMIT);
        assert!(Pieces::of(&of_length(HEAD_LIMIT)).is_some());
        assert!(Pieces::of(&of_length(HEAD_LIMIT + 1)).is_none());
    }

    /// What a right head is by the letter of RFC 9112, in its strictest reading, written without the library.
    fn is_right(head: &[u8]) -> bool {
        let is_word = |word: &str| {
            !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c))
        };
        let is_first = |line: &str| match line.split(' ').collect::<Vec<_>>()[..] {
            [method, target, "HTTP/1.1"] => is_word(method) && !target.is_empty() && !target.contains(char::is_control),
            _ => false,
        };
        let is_header = |line: &str| {
            line.split_once(':').is_some_and(|(name, value)| {
                is_word(name) && !value.contains(|c: char| c.is_ascii_control() && c != '\t')
            })
        };
        let Some(lines) = std::str::from_utf8(head).ok().and_then(|text| text.strip_suffix("\r\n\r\n")) else {
            return false;
        };
        let mut lines = lines.split("\r\n");
        lines.next().is_some_and(is_first) && lines.all(is_header)
    }

    #[test]
    fn whatever_is_a_few_signs_away_from_a_right_head_is_taken_only_by_the_letter() {
        let signs = ["", "\r", "\n", "\r\n", " ", "\t", ":", "\0", "\u{7f}", "a", "/", "\u{e4}"];
        let mut taken = 0;
        for head in ["GET / HTTP/1.1\r\n\r\n", "GET /a?b HTTP/1.1\r\nHost: a.b\r\nB:\r\n\r\n"] {
            for (start, end) in (0..=head.len()).flat_map(|at| (at..=head.len().min(at + 4)).map(move |end| (at, end)))
            {
                for (first, second) in signs.iter().flat_map(|first| signs.iter().map(move |second| (first, second))) {
                    let other = format!("{}{first}{second}{}", &head[..start], &head[end..]);
                    let is_taken = Pieces::of(other.as_bytes()).is_some();
                    assert_eq!(is_taken, is_right(other.as_bytes()), "{other:?}");
                    taken += usize::from(is_taken);
                }
            }
        }
        assert!(taken > 1000, "only {taken} right ones among them");
    }

    #[test]
    fn closed_peer_during_send_is_gone_and_not_a_signal() {
        let (mut server, client) = pair();
        drop(client);
        let bytes = vec![b'x'; 8 * 1024 * 1024];
        let until = Instant::now() + Duration::from_secs(5);

        assert_eq!(send(&mut server, &bytes, until), Err(Trouble::Gone));
    }

    #[test]
    fn an_unlisted_status_becomes_the_plain_500() {
        let bytes = answer(201, Kind::Nothing, b"not used");
        let expected = concat!(
            "HTTP/1.1 500 Internal Server Error\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "Content-Length: 0\r\n",
            "Cache-Control: no-store\r\n",
            "X-Content-Type-Options: nosniff\r\n",
            "Connection: close\r\n\r\n"
        );
        assert_eq!(bytes.as_slice(), expected.as_bytes());
    }
}
