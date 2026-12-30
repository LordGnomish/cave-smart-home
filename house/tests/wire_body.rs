//! A question with a body and an answer with a cookie, seen from outside.

use house::question::Head;
use house::wire::{Cookie, Kind, Pieces, Trouble, answer, answer_with, cut, length, read_body, read_head};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// The headers of a head, the way `Head` carries them.
type Headers<'a> = &'a [(&'a str, &'a [u8])];

/// A name, what goes in, and the two pieces that come out.
type Cut<'a> = (&'a str, &'a [u8], &'a [u8], &'a [u8]);

/// A word of a session that may go out: 43 signs of letters, digits, `-` and `_`.
const WORD: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklm0-_z";
const SET_COOKIE: &[u8] = b"Set-Cookie";
const TWO_SECONDS: Duration = Duration::from_secs(2);
const PATIENCE: Duration = Duration::from_millis(200);

fn head_with(headers: Headers<'_>) -> Head<'_> {
    Head { method: "POST", target: "/api/home/v2/values?ask=light", headers }
}

#[test]
fn cut_splits_what_read_head_gave() {
    let cases: &[Cut<'_>] = &[
        ("a head alone", b"POST / HTTP/1.1\r\nHost: cave\r\n\r\n", b"POST / HTTP/1.1\r\nHost: cave\r\n\r\n", b""),
        ("a body behind the head", b"POST / HTTP/1.1\r\n\r\nbody", b"POST / HTTP/1.1\r\n\r\n", b"body"),
        ("two empty lines", b"H\r\n\r\n\r\nrest", b"H\r\n\r\n", b"\r\nrest"),
        ("an empty line inside the body", b"H\r\n\r\na\r\n\r\nb", b"H\r\n\r\n", b"a\r\n\r\nb"),
        ("bytes without an empty line", b"H\r\nHost: cave", b"H\r\nHost: cave", b""),
        ("nothing at all", b"", b"", b""),
    ];
    for &(name, input, want_head, want_rest) in cases {
        let (head, rest) = cut(input);
        assert!(head == want_head && rest == want_rest, "case {name}: got head {head:?} and rest {rest:?}");
    }
}

#[test]
fn length_of_the_body_the_question_announces() {
    let cases: &[(&str, Headers<'_>, Option<usize>)] = &[
        ("no header at all", &[], Some(0)),
        ("zero", &[("Content-Length", b"0")], Some(0)),
        ("one", &[("Content-Length", b"1")], Some(1)),
        ("8192", &[("Content-Length", b"8192")], Some(8192)),
        ("8193", &[("Content-Length", b"8193")], None),
        ("00", &[("Content-Length", b"00")], None),
        ("01", &[("Content-Length", b"01")], None),
        ("+1", &[("Content-Length", b"+1")], None),
        ("-1", &[("Content-Length", b"-1")], None),
        ("1.0", &[("Content-Length", b"1.0")], None),
        ("0x10", &[("Content-Length", b"0x10")], None),
        ("an empty value", &[("Content-Length", b"")], None),
        ("a space in front", &[("Content-Length", b" 1")], None),
        ("a space behind", &[("Content-Length", b"5 ")], None),
        ("twenty digits", &[("Content-Length", b"12345678901234567890")], None),
        ("two headers with the same number", &[("Content-Length", b"5"), ("content-length", b"5")], None),
        ("a letter behind the number", &[("Content-Length", b"5x")], None),
        ("small letters in the name", &[("content-length", b"7")], Some(7)),
        ("large letters in the name", &[("CONTENT-LENGTH", b"9")], Some(9)),
    ];
    for &(name, headers, want) in cases {
        assert_eq!(length(&head_with(headers)), want, "case {name}");
    }
}

#[test]
fn length_with_transfer_encoding_or_expect() {
    let cases: &[(&str, Headers<'_>)] = &[
        ("chunked alone", &[("Transfer-Encoding", b"chunked")]),
        ("chunked and a right length", &[("Content-Length", b"5"), ("Transfer-Encoding", b"chunked")]),
        ("identity alone", &[("Transfer-Encoding", b"identity")]),
        ("identity and a right length", &[("Transfer-Encoding", b"identity"), ("Content-Length", b"5")]),
        ("expect alone", &[("Expect", b"100-continue")]),
        ("expect and a right length", &[("Expect", b"100-continue"), ("Content-Length", b"5")]),
        (
            "mixed case names",
            &[("tRaNsFeR-eNcOdInG", b"chunked"), ("eXpEcT", b"100-continue"), ("Content-Length", b"5")],
        ),
    ];
    for &(name, headers) in cases {
        assert_eq!(length(&head_with(headers)), None, "case {name}");
    }
}

/// One real connection: a listener on 127.0.0.1 with port 0, and the other side in its own thread.
/// The other side holds the connection open until it is told to let go, unless it returns earlier.
fn connect<F>(act: F) -> Conn
where
    F: FnOnce(TcpStream, mpsc::Receiver<()>) + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the listener");
    let addr = listener.local_addr().expect("the address of the listener");
    let (let_go, wait) = mpsc::channel::<()>();
    let handle = thread::spawn(move || {
        let client = TcpStream::connect(addr).expect("connect to the listener");
        act(client, wait);
    });
    let (server, _) = listener.accept().expect("accept the client");
    Conn { server, let_go, handle }
}

struct Conn {
    server: TcpStream,
    let_go: mpsc::Sender<()>,
    handle: thread::JoinHandle<()>,
}

impl Conn {
    /// Call `read_body` with `patience` as the time until the body has to be whole.
    fn body(&mut self, begun: &[u8], size: usize, patience: Duration) -> (Result<Vec<u8>, Trouble>, Duration) {
        let start = Instant::now();
        let got = read_body(&mut self.server, begun, size, start + patience);
        (got, start.elapsed())
    }

    /// Read what the client sent beyond what `read_body` took.
    fn rest(&mut self, want: usize) -> Vec<u8> {
        let mut got = Vec::with_capacity(want);
        let deadline = Instant::now() + Duration::from_secs(1);
        while got.len() < want {
            let left = deadline.checked_duration_since(Instant::now()).unwrap_or(Duration::ZERO);
            self.server.set_read_timeout(Some(left)).expect("set the read timeout");
            let mut chunk = [0_u8; 4096];
            match self.server.read(&mut chunk) {
                Ok(0) => panic!("the client closed before the rest arrived"),
                Ok(count) => got.extend_from_slice(&chunk[..count]),
                Err(error) => panic!("reading the rest failed: {error}"),
            }
        }
        got
    }

    /// Close our side and let the thread of the other side end.
    fn finish(self) {
        drop(self.server);
        let _ = self.let_go.send(());
        let _ = self.handle.join();
    }
}

#[test]
fn the_same_body_in_one_piece_in_two_and_in_single_bytes() {
    let body: Vec<u8> = (0..40_u8).collect();

    let sent = body.clone();
    let mut conn = connect(move |mut client, wait| {
        client.write_all(&sent).expect("send in one piece");
        let _ = wait.recv();
    });
    let (got, _) = conn.body(b"", body.len(), TWO_SECONDS);
    assert_eq!(got.as_deref(), Ok(&body[..]), "one piece");
    conn.finish();

    let half = body.len() / 2;
    let first = body[..half].to_vec();
    let second = body[half..].to_vec();
    let mut conn = connect(move |mut client, wait| {
        client.write_all(&first).expect("send the first half");
        thread::sleep(Duration::from_millis(100));
        client.write_all(&second).expect("send the second half");
        let _ = wait.recv();
    });
    let (got, _) = conn.body(b"", body.len(), TWO_SECONDS);
    assert_eq!(got.as_deref(), Ok(&body[..]), "two pieces");
    conn.finish();

    let sent = body.clone();
    let mut conn = connect(move |mut client, wait| {
        for byte in &sent {
            client.write_all(&[*byte]).expect("send a single byte");
            thread::sleep(Duration::from_millis(10));
        }
        let _ = wait.recv();
    });
    let (got, _) = conn.body(b"", body.len(), TWO_SECONDS);
    assert_eq!(got.as_deref(), Ok(&body[..]), "single bytes");
    conn.finish();

    let big = vec![b'z'; 8192];
    let half = big.len() / 2;
    let first = big[..half].to_vec();
    let second = big[half..].to_vec();
    let mut conn = connect(move |mut client, wait| {
        client.write_all(&first).expect("send the first half of 8192");
        thread::sleep(Duration::from_millis(100));
        client.write_all(&second).expect("send the second half of 8192");
        let _ = wait.recv();
    });
    let (got, _) = conn.body(b"", big.len(), TWO_SECONDS);
    assert_eq!(got.as_deref(), Ok(&big[..]), "8192 bytes in two pieces");
    conn.finish();
}

#[test]
fn bodies_of_nothing_of_one_and_of_the_most() {
    let sizes: &[(&str, usize)] = &[("a body of 0", 0), ("a body of 1", 1), ("a body of 8192", 8192)];
    for &(name, size) in sizes {
        let body = vec![b'x'; size];
        let sent = body.clone();
        let mut conn = connect(move |mut client, wait| {
            client.write_all(&sent).expect("send the body");
            let _ = wait.recv();
        });
        let (got, took) = conn.body(b"", size, TWO_SECONDS);
        assert_eq!(got.as_deref(), Ok(&body[..]), "case {name}");
        assert!(took < Duration::from_secs(1), "case {name}: it did not wait: {took:?}");
        conn.finish();
    }
}

#[test]
fn a_body_that_began_inside_the_head() {
    let mut conn = connect(|mut client, wait| {
        client.write_all(b"lloXY").expect("send the rest of the body and more");
        let _ = wait.recv();
    });
    let (got, _) = conn.body(b"he", 5, TWO_SECONDS);
    assert_eq!(got.as_deref(), Ok(&b"hello"[..]), "a part of the body came with the head");
    assert_eq!(conn.rest(2), b"XY".to_vec(), "not a byte more than the length was read");
    conn.finish();

    let mut conn = connect(|_client, wait| {
        let _ = wait.recv();
    });
    let (got, took) = conn.body(b"hello", 5, TWO_SECONDS);
    assert_eq!(got.as_deref(), Ok(&b"hello"[..]), "the whole body came with the head");
    assert!(took < Duration::from_secs(1), "nothing is missing, so the connection is not touched: {took:?}");
    conn.finish();

    let mut conn = connect(|mut client, wait| {
        client.write_all(b"xy").expect("send more");
        let _ = wait.recv();
    });
    let (got, _) = conn.body(b"hello!", 5, TWO_SECONDS);
    assert_eq!(got, Err(Trouble::TooLong), "one byte too many in the head");
    assert_eq!(conn.rest(2), b"xy".to_vec(), "nothing was read for the too-long body");
    conn.finish();
}

#[test]
fn a_length_of_8193_is_too_long_and_reads_nothing() {
    let mut conn = connect(|mut client, wait| {
        client.write_all(b"hello").expect("send something");
        let _ = wait.recv();
    });
    let (got, took) = conn.body(b"", 8193, TWO_SECONDS);
    assert_eq!(got, Err(Trouble::TooLong), "a length of 8193");
    assert!(took < Duration::from_secs(1), "it did not wait: {took:?}");
    assert_eq!(conn.rest(5), b"hello".to_vec(), "what the client sent can still be read");
    conn.finish();
}

#[test]
fn a_client_that_sends_more_than_the_length() {
    let mut conn = connect(|mut client, wait| {
        client.write_all(b"0123456789").expect("send ten bytes");
        let _ = wait.recv();
    });
    let (got, _) = conn.body(b"", 4, TWO_SECONDS);
    assert_eq!(got.as_deref(), Ok(&b"0123"[..]), "exactly the length comes out");
    assert_eq!(conn.rest(6), b"456789".to_vec(), "the rest is still on the connection");
    conn.finish();
}

#[test]
fn a_client_that_sends_a_byte_every_50_milliseconds() {
    let mut conn = connect(|mut client, wait| {
        for byte in b"abcde" {
            client.write_all(&[*byte]).expect("send one byte");
            thread::sleep(Duration::from_millis(50));
        }
        let _ = wait.recv();
    });
    let (got, took) = conn.body(b"", 5, TWO_SECONDS);
    assert_eq!(got.as_deref(), Ok(&b"abcde"[..]), "the whole body arrives");
    assert!(took >= Duration::from_millis(150), "it waited for the slow bytes: {took:?}");
    conn.finish();
}

#[test]
fn a_client_whose_bytes_come_too_slowly_is_too_late_although_it_never_stops() {
    let mut conn =
        connect(
            |mut client, wait| {
                while client.write_all(b"x").is_ok() && wait.recv_timeout(Duration::from_millis(20)).is_err() {}
            },
        );
    let (got, took) = conn.body(b"", 1000, PATIENCE);
    assert_eq!(got, Err(Trouble::TooLate), "a thousand bytes, one every 20 milliseconds");
    assert!(took < Duration::from_secs(1), "each byte does not give it new patience: {took:?}");
    conn.finish();
}

#[test]
fn a_client_that_stops_in_the_middle_is_too_late() {
    let mut conn = connect(|mut client, wait| {
        client.write_all(b"ab").expect("send two bytes");
        let _ = wait.recv();
    });
    let (got, took) = conn.body(b"", 5, PATIENCE);
    assert_eq!(got, Err(Trouble::TooLate), "stopped in the middle");
    assert!(took >= Duration::from_millis(190), "it had its patience: {took:?}");
    assert!(took < Duration::from_secs(1), "and not a second later: {took:?}");
    conn.finish();
}

#[test]
fn a_client_that_says_nothing_is_too_late() {
    let mut conn = connect(|_client, wait| {
        let _ = wait.recv();
    });
    let (got, took) = conn.body(b"", 5, PATIENCE);
    assert_eq!(got, Err(Trouble::TooLate), "said nothing at all");
    assert!(took >= Duration::from_millis(190), "it had its patience: {took:?}");
    assert!(took < Duration::from_secs(1), "and not a second later: {took:?}");
    conn.finish();
}

#[test]
fn a_body_that_is_whole_after_its_time_is_too_late() {
    let mut conn = connect(|_client, wait| {
        let _ = wait.recv();
    });
    for (name, begun, length) in [("no body at all", &b""[..], 0), ("all of it came with the head", &b"hello"[..], 5)] {
        assert_eq!(conn.body(begun, length, Duration::ZERO).0, Err(Trouble::TooLate), "{name}");
        assert_eq!(conn.body(begun, length, PATIENCE).0.as_deref(), Ok(begun), "{name}, in time");
    }
    conn.finish();
}

#[test]
fn a_client_that_closes_in_the_middle_is_gone() {
    let mut conn = connect(|mut client, _wait| {
        client.write_all(b"ab").expect("send two bytes");
        client.shutdown(Shutdown::Both).expect("close the connection");
    });
    let (got, took) = conn.body(b"", 5, TWO_SECONDS);
    assert_eq!(got, Err(Trouble::Gone), "closed in the middle");
    assert!(took < Duration::from_secs(1), "it did not wait for the deadline: {took:?}");
    conn.finish();
}

#[test]
fn a_whole_question_with_a_body_over_one_connection() {
    let head_bytes = b"POST /api/home/v2/values?ask=light HTTP/1.1\r\nHost: cave\r\nContent-Length: 5\r\n\r\n";
    let mut conn = connect(|mut client, wait| {
        client.write_all(head_bytes).expect("send the head");
        client.write_all(b"he").expect("send the start of the body");
        thread::sleep(Duration::from_millis(100));
        client.write_all(b"llo").expect("send the rest of the body");
        let _ = wait.recv();
    });
    let until = Instant::now() + TWO_SECONDS;
    let all = read_head(&mut conn.server, until).expect("the head arrives");
    let (head, begun) = cut(&all);
    let pieces = Pieces::of(head).expect("the head is right");
    let size = length(&pieces.head()).expect("the head announces a length");
    assert_eq!(size, 5, "the announced length");
    let (got, _) = conn.body(begun, size, TWO_SECONDS);
    assert_eq!(got.as_deref(), Ok(&b"hello"[..]), "the whole body over the connection");
    conn.finish();
}

/// The whole answer for a 200 with JSON, with one Set-Cookie line right behind Content-Length.
fn expected_200_json(body: &[u8], cookie_line: Option<&str>) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(body.len() + 256);
    bytes.extend_from_slice(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: ");
    bytes.extend_from_slice(body.len().to_string().as_bytes());
    bytes.extend_from_slice(b"\r\n");
    if let Some(line) = cookie_line {
        bytes.extend_from_slice(b"Set-Cookie: ");
        bytes.extend_from_slice(line.as_bytes());
        bytes.extend_from_slice(b"\r\n");
    }
    bytes.extend_from_slice(b"Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n");
    bytes.extend_from_slice(body);
    bytes
}

#[test]
fn answer_with_on_200_json_with_each_cookie() {
    assert_eq!(WORD.len(), 43, "the word of the test itself must have 43 signs");
    let body = b"{\"light\":true}";
    let is_line = format!("__Host-cave={WORD}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=15552000");
    let goes_line = String::from("__Host-cave=; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=0");
    let cases: Vec<(&str, Cookie<'static>, Option<String>)> = vec![
        ("stays", Cookie::Stays, None),
        ("is", Cookie::Is(WORD), Some(is_line)),
        ("goes", Cookie::Goes, Some(goes_line)),
    ];
    for (name, cookie, line) in cases {
        let got = answer_with(200, Kind::Json, body, cookie);
        let want = expected_200_json(body, line.as_deref());
        assert_eq!(got.len(), want.len(), "case {name}: the length of the answer");
        for (index, (one, other)) in got.iter().zip(want.iter()).enumerate() {
            assert_eq!(one, other, "case {name}: byte {index}");
        }
    }
}

#[test]
fn with_stays_the_answer_is_exactly_the_one_of_answer() {
    let cases: &[(&str, u16, Kind, &[u8])] = &[
        ("200 with json", 200, Kind::Json, b"{}"),
        ("200 with a line", 200, Kind::Line, b"data: hi\n\n"),
        ("401 with nothing", 401, Kind::Nothing, b""),
    ];
    for &(name, status, kind, body) in cases {
        assert_eq!(answer_with(status, kind, body, Cookie::Stays), answer(status, kind, body), "case {name}");
    }
}

#[test]
fn a_cookie_is_copy() {
    let cookie = Cookie::Is(WORD);
    let copy = cookie;
    assert!(matches!(copy, Cookie::Is(word) if word == WORD), "the copy carries the word");
    assert!(matches!(cookie, Cookie::Is(_)), "the first one is still whole after the copy");
}

#[test]
fn answer_with_refuses_words_that_do_not_fit() {
    let many = "a".repeat(42);
    let cases: Vec<(&str, String)> = vec![
        ("42 signs", many.clone()),
        ("44 signs", "a".repeat(44)),
        ("a space", format!("{many} ")),
        ("a semicolon", format!("{many};")),
        ("an equals sign", format!("{many}=")),
        ("a line end", format!("{many}\n")),
        ("a turkish letter", format!("{many}ğ")),
        ("empty", String::new()),
    ];
    let five_hundred = answer(500, Kind::Nothing, b"");
    for (name, word) in cases {
        let got = answer_with(200, Kind::Json, b"{}", Cookie::Is(&word));
        assert_eq!(got, five_hundred, "case {name}: the 500 that answer gives when something does not fit");
        assert!(!got.windows(SET_COOKIE.len()).any(|part| part == SET_COOKIE), "case {name}: no cookie line");
        if !word.is_empty() {
            assert!(
                !got.windows(word.len()).any(|part| part == word.as_bytes()),
                "case {name}: nothing of the word is in the answer"
            );
        }
    }
}

#[test]
fn a_cookie_goes_out_only_with_200_and_json() {
    let five_hundred = answer(500, Kind::Nothing, b"");
    let cases: Vec<(&str, u16, Kind, Cookie<'static>)> = vec![
        ("is with 401", 401, Kind::Nothing, Cookie::Is(WORD)),
        ("goes with 401", 401, Kind::Nothing, Cookie::Goes),
        ("is with 503", 503, Kind::Nothing, Cookie::Is(WORD)),
        ("goes with 503", 503, Kind::Nothing, Cookie::Goes),
        ("is with a line", 200, Kind::Line, Cookie::Is(WORD)),
        ("goes with a line", 200, Kind::Line, Cookie::Goes),
        ("is with nothing", 200, Kind::Nothing, Cookie::Is(WORD)),
        ("is with 401 and json", 401, Kind::Json, Cookie::Is(WORD)),
        ("goes with 401 and json", 401, Kind::Json, Cookie::Goes),
    ];
    for (name, status, kind, cookie) in cases {
        let got = answer_with(status, kind, b"some body", cookie);
        assert_eq!(got, five_hundred, "case {name}: the 500 that answer gives when something does not fit");
        assert!(!got.windows(SET_COOKIE.len()).any(|part| part == SET_COOKIE), "case {name}: no cookie line");
    }
    let too_long = vec![b'x'; 262_145];
    for cookie in [Cookie::Is(WORD), Cookie::Goes] {
        assert_eq!(answer_with(200, Kind::Json, &too_long, cookie), five_hundred, "a body of one byte too many");
    }
}
