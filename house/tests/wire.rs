//! Tests for `house::wire`, written from the description of card C12-26
//! without seeing the module itself. Every case has a word, and every
//! failure message names its case, so a red test says what broke.

use std::fmt::Debug;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use house::wire::{self, Kind, Pieces, Trouble};

/// The most bytes `read_head` ever holds.
const HEAD_LIMIT: usize = 16384;
/// The most bytes the body of an answer may have.
const BODY_LIMIT: usize = 262144;
/// How long one call in a test may run at most.
const WAIT: Duration = Duration::from_secs(2);
/// The patience the card allows on top of a deadline.
const PATIENCE: Duration = Duration::from_millis(200);
/// The house side of a test connection never waits longer than this for
/// one read or write, so that no test can hang for ever.
const SAFETY: Duration = Duration::from_secs(2);

/// A small rule of chance of our own, so that no other crate is needed.
struct Chance(u64);

impl Chance {
    fn new(seed: u64) -> Chance {
        Chance(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// A number below `n`.
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// Fill `into` with bytes of chance.
    fn fill(&mut self, into: &mut [u8]) {
        for byte in into.iter_mut() {
            *byte = self.next() as u8;
        }
    }
}

/// One connection: the house side and the client side of it.
fn connected() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the listener");
    let addr = listener.local_addr().expect("the address of the listener");
    let client = TcpStream::connect(addr).expect("the client connects");
    let (house, _) = listener.accept().expect("the house side accepts");
    (house, client)
}

/// Start a client thread on its side of one connection. The house side
/// comes back with a stop flag and the thread, so that no test hangs.
fn with_client(
    work: impl FnOnce(TcpStream, Arc<AtomicBool>) + Send + 'static,
) -> (TcpStream, Arc<AtomicBool>, thread::JoinHandle<()>) {
    let (house, client) = connected();
    house.set_read_timeout(Some(SAFETY)).expect("read timeout");
    house.set_write_timeout(Some(SAFETY)).expect("write timeout");
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let handle = thread::spawn(move || work(client, flag));
    (house, stop, handle)
}

/// Stop a client thread, close the house side, and wait for the thread.
fn finish(house: TcpStream, stop: &AtomicBool, handle: thread::JoinHandle<()>) {
    stop.store(true, Ordering::SeqCst);
    drop(house);
    let _ = handle.join();
}

/// The client sends `chunks` and then stays quiet but open; the house reads.
fn read_chunks(chunks: Vec<Vec<u8>>) -> Result<Vec<u8>, Trouble> {
    let (mut house, stop, handle) = with_client(move |mut client: TcpStream, stop: Arc<AtomicBool>| {
        for chunk in &chunks {
            if client.write_all(chunk).is_err() {
                return;
            }
        }
        while !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(20));
        }
    });
    let start = Instant::now();
    let got = wire::read_head(&mut house, start + WAIT);
    finish(house, &stop, handle);
    got
}

/// A head as a small client sends it.
fn small_head() -> Vec<u8> {
    b"GET /api/home/v2/values?ask=abc-DEF_123 HTTP/1.1\r\nHost: home.test\r\nX-One: 1\r\nX-Two: 2\r\n\r\n".to_vec()
}

/// A head as a browser sends it, with all of its headers.
fn browser_head() -> Vec<u8> {
    b"GET /api/home/v2/values?ask=Zm9yLXRoaXMtcXVlc3Rpb24 HTTP/1.1\r\nHost: home.test:8080\r\nUser-Agent: Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36\r\nAccept: text/event-stream, application/json\r\nAccept-Language: en-US,en;q=0.9\r\nAccept-Encoding: gzip, deflate, br\r\nCache-Control: no-cache\r\nPragma: no-cache\r\nConnection: keep-alive\r\nUpgrade-Insecure-Requests: 1\r\nSec-Fetch-Dest: empty\r\nSec-Fetch-Mode: cors\r\nSec-Fetch-Site: same-origin\r\nCookie: session=abc123def456\r\nX-Pad: \t  padded value \t\r\n\r\n".to_vec()
}

/// The headers of `browser_head`, with the white space at their ends off.
fn browser_headers() -> [(&'static str, &'static [u8]); 14] {
    [
        ("Host", &b"home.test:8080"[..]),
        (
            "User-Agent",
            &b"Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36"[..],
        ),
        ("Accept", &b"text/event-stream, application/json"[..]),
        ("Accept-Language", &b"en-US,en;q=0.9"[..]),
        ("Accept-Encoding", &b"gzip, deflate, br"[..]),
        ("Cache-Control", &b"no-cache"[..]),
        ("Pragma", &b"no-cache"[..]),
        ("Connection", &b"keep-alive"[..]),
        ("Upgrade-Insecure-Requests", &b"1"[..]),
        ("Sec-Fetch-Dest", &b"empty"[..]),
        ("Sec-Fetch-Mode", &b"cors"[..]),
        ("Sec-Fetch-Site", &b"same-origin"[..]),
        ("Cookie", &b"session=abc123def456"[..]),
        ("X-Pad", &b"padded value"[..]),
    ]
}

/// A head with `n` header lines.
fn head_with_headers(n: usize) -> Vec<u8> {
    let mut head = b"GET / HTTP/1.1\r\n".to_vec();
    for i in 0..n {
        head.extend_from_slice(format!("X-H{i}: v\r\n").as_bytes());
    }
    head.extend_from_slice(b"\r\n");
    head
}

/// A head whose target has `len` bytes.
fn head_with_target(len: usize) -> Vec<u8> {
    let fill = "a".repeat(len - 1);
    format!("GET /{fill} HTTP/1.1\r\n\r\n").into_bytes()
}

/// The bytes the description says `answer` gives, built here on its own.
fn wanted(status: u16, kind: Kind, body: &[u8]) -> Vec<u8> {
    let word = match status {
        200 => Some("OK"),
        400 => Some("Bad Request"),
        401 => Some("Unauthorized"),
        403 => Some("Forbidden"),
        500 => Some("Internal Server Error"),
        503 => Some("Service Unavailable"),
        _ => None,
    };
    let belongs = matches!(
        (status, kind),
        (200, Kind::Json)
            | (200, Kind::Line)
            | (400, Kind::Nothing)
            | (401, Kind::Nothing)
            | (403, Kind::Nothing)
            | (500, Kind::Nothing)
            | (503, Kind::Nothing)
    );
    if word.is_none() || !belongs || body.len() > BODY_LIMIT {
        return wanted(500, Kind::Nothing, b"");
    }
    let word = word.expect("a word is there for this number");
    let mut out = format!("HTTP/1.1 {status} {word}\r\n").into_bytes();
    let content = match kind {
        Kind::Json => "application/json",
        Kind::Line => "text/event-stream",
        Kind::Nothing => "text/plain; charset=utf-8",
    };
    out.extend_from_slice(format!("Content-Type: {content}\r\n").as_bytes());
    if kind != Kind::Line {
        let len = body.len();
        out.extend_from_slice(format!("Content-Length: {len}\r\n").as_bytes());
    }
    out.extend_from_slice(b"Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n");
    out.extend_from_slice(body);
    out
}

#[test]
fn trouble_and_kind_are_clone_copy_eq_and_debug() {
    fn plain<T: Clone + Copy + PartialEq + Eq + Debug>() {}
    plain::<Trouble>();
    plain::<Kind>();
    let trouble = Trouble::TooLate;
    let copy = trouble;
    assert!(trouble == copy, "a copy of Trouble compares equal");
    assert!(format!("{trouble:?}") == "TooLate", "Debug names the trouble");
    let kind = Kind::Line;
    let copy = kind;
    assert!(kind == copy, "a copy of Kind compares equal");
    assert!(format!("{kind:?}") == "Line", "Debug names the kind");
}

#[test]
fn pieces_of_gives_a_browser_head_to_the_question() {
    let bytes = browser_head();
    let pieces = Pieces::of(&bytes).expect("a browser head is a right head of HTTP/1.1");
    let head = pieces.head();
    assert!(head.method == "GET", "case browser head: the method");
    let target = "/api/home/v2/values?ask=Zm9yLXRoaXMtcXVlc3Rpb24";
    assert!(head.target == target, "case browser head: the target");
    let want = browser_headers();
    assert!(head.headers.len() == want.len(), "case browser head: every header comes on");
    for (i, (name, value)) in want.iter().enumerate() {
        assert!(head.headers[i].0 == *name, "case browser head: header {i} keeps its name");
        assert!(head.headers[i].1 == *value, "case browser head: header {i} has no white space at the ends");
    }
}

#[test]
fn pieces_of_refuses_each_wrong_head() {
    let head = small_head();
    let twice = [head.clone(), head.clone()].concat();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty bytes", Vec::new()),
        ("no request line", b"garbage\r\n\r\n".to_vec()),
        ("no version", b"GET /\r\n\r\n".to_vec()),
        ("http 1.0", b"GET / HTTP/1.0\r\nHost: h\r\n\r\n".to_vec()),
        ("http 2.0", b"GET / HTTP/2.0\r\nHost: h\r\n\r\n".to_vec()),
        ("cut short before the empty line", b"GET / HTTP/1.1\r\nHost: h\r\n".to_vec()),
        ("more than sixty-four headers", head_with_headers(65)),
        ("a target of more than 256 bytes", head_with_target(257)),
        ("a header line that goes on in the next one", b"GET / HTTP/1.1\r\nX-A: one\r\n  two\r\n\r\n".to_vec()),
        ("a name with a space in front of its colon", b"GET / HTTP/1.1\r\nX-A : one\r\n\r\n".to_vec()),
        ("a name with a tab in front of its colon", b"GET / HTTP/1.1\r\nX-A\t: one\r\n\r\n".to_vec()),
        ("a header without a name", b"GET / HTTP/1.1\r\n: one\r\n\r\n".to_vec()),
        ("a header without a colon", b"GET / HTTP/1.1\r\nX-A\r\n\r\n".to_vec()),
        ("something behind the empty line", b"GET / HTTP/1.1\r\n\r\nX".to_vec()),
        ("a second question in the same bytes", twice),
    ];
    for (name, bytes) in &cases {
        assert!(Pieces::of(bytes).is_none(), "case {name}: expected None, got Some");
    }
}

#[test]
fn pieces_of_allows_sixty_four_headers_and_a_target_of_256_bytes() {
    let many = head_with_headers(64);
    let pieces = Pieces::of(&many).expect("sixty-four headers are allowed");
    assert!(pieces.head().headers.len() == 64, "case sixty-four headers: the count");
    let target = head_with_target(256);
    let pieces = Pieces::of(&target).expect("a target of 256 bytes is allowed");
    let fill = "a".repeat(255);
    assert!(pieces.head().target == format!("/{fill}"), "case target of 256 bytes: it comes on whole");
}

#[test]
fn pieces_of_decides_nothing_about_the_question_and_trims_the_values() {
    let bytes = b"POST /api/home/v2/values HTTP/1.1\r\nHost: h\r\nX-Pad: \t  hello  world \t\r\nX-Empty:\r\n\r\n";
    let pieces = Pieces::of(bytes).expect("a POST head with padded values is a right head");
    let head = pieces.head();
    assert!(head.method == "POST", "case post: the method is still given on");
    assert!(head.headers[1].0 == "X-Pad", "case trimmed values: the name");
    assert!(head.headers[1].1 == &b"hello  world"[..], "case trimmed values: no white space at the ends");
    assert!(head.headers[2].1 == &b""[..], "case trimmed values: an empty value stays empty");
}

#[test]
fn read_head_gives_the_same_bytes_in_one_piece_in_two_and_in_single_bytes() {
    let head = small_head();
    let mut chance = Chance::new(0xC12_2601);
    let cut = 1 + chance.below(head.len() - 1);
    let cases: Vec<(&str, Vec<Vec<u8>>)> = vec![
        ("one piece", vec![head.clone()]),
        ("two pieces", vec![head[..cut].to_vec(), head[cut..].to_vec()]),
        ("single bytes", head.iter().map(|b| vec![*b]).collect()),
    ];
    for (name, chunks) in cases {
        let got = read_chunks(chunks);
        assert!(got == Ok(head.clone()), "case {name}: the same bytes come out, got {got:?}");
    }
}

/// Read the head while the client does `work`, and check that it ends at until.
fn ends_at_until(name: &str, work: impl FnOnce(TcpStream, Arc<AtomicBool>) + Send + 'static) {
    let (mut house, stop, handle) = with_client(work);
    let start = Instant::now();
    let wait = Duration::from_millis(500);
    let got = wire::read_head(&mut house, start + wait);
    let waited = start.elapsed();
    finish(house, &stop, handle);
    assert!(got == Err(Trouble::TooLate), "case {name}: expected TooLate, got {got:?}");
    assert!(waited >= wait - Duration::from_millis(50), "case {name}: gave up before until, {waited:?}");
    assert!(waited <= wait + PATIENCE, "case {name}: waited past until and the patience, {waited:?}");
}

#[test]
fn read_head_ends_at_until_for_a_drip_a_silent_and_a_stopped_client() {
    ends_at_until("a byte every fifty milliseconds for ever", |mut c: TcpStream, stop: Arc<AtomicBool>| {
        while !stop.load(Ordering::SeqCst) {
            if c.write_all(b"A").is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    });
    ends_at_until("nothing at all", |_c: TcpStream, stop: Arc<AtomicBool>| {
        while !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(20));
        }
    });
    let mut half = small_head();
    let len = half.len();
    half.truncate(len / 2);
    ends_at_until("stops in the middle of the head", move |mut c: TcpStream, stop: Arc<AtomicBool>| {
        let _ = c.write_all(&half);
        while !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(20));
        }
    });
}

#[test]
fn read_head_says_gone_when_the_client_closes_before_in_the_middle_and_right_after_the_head() {
    let head = small_head();
    let mut half = head.clone();
    half.truncate(head.len() / 2);
    let whole = head.clone();
    type Client = Box<dyn FnOnce(TcpStream) + Send>;
    let cases: Vec<(&str, Client, bool)> = vec![
        ("closes before any byte", Box::new(|_c: TcpStream| {}), false),
        (
            "closes in the middle of the head",
            Box::new(move |mut c: TcpStream| {
                let _ = c.write_all(&half);
            }),
            false,
        ),
        (
            "closes right after the head",
            Box::new(move |mut c: TcpStream| {
                let _ = c.write_all(&whole);
            }),
            true,
        ),
    ];
    for (name, work, want_head) in cases {
        let (mut house, stop, handle) = with_client(move |c: TcpStream, _s: Arc<AtomicBool>| work(c));
        let start = Instant::now();
        let got = wire::read_head(&mut house, start + WAIT);
        finish(house, &stop, handle);
        if want_head {
            assert!(got == Ok(head.clone()), "case {name}: the whole head comes out, got {got:?}");
        } else {
            assert!(got == Err(Trouble::Gone), "case {name}: expected Gone, got {got:?}");
        }
    }
}

#[test]
fn read_head_holds_never_more_than_16384_bytes() {
    let mut fits = b"GET /big HTTP/1.1\r\nX-Pad: ".to_vec();
    while fits.len() < HEAD_LIMIT - 4 {
        fits.push(b'a');
    }
    fits.extend_from_slice(b"\r\n\r\n");
    assert!(fits.len() == HEAD_LIMIT, "the fitting head is exactly at the limit");
    let plain: Vec<u8> = vec![b'a'; HEAD_LIMIT];
    let one_more: Vec<u8> = vec![b'a'; HEAD_LIMIT + 1];
    let mut late: Vec<u8> = vec![b'a'; HEAD_LIMIT - 3];
    late.extend_from_slice(b"\r\n\r\n");
    assert!(late.len() == HEAD_LIMIT + 1, "the late head is one byte more");
    let cases: Vec<(&str, Vec<u8>, bool)> = vec![
        ("16384 bytes with the empty line at their end", fits, true),
        ("16384 bytes without an empty line", plain, false),
        ("one byte more without an empty line", one_more, false),
        ("one byte more with the empty line at its end", late, false),
    ];
    for (name, sent, want_head) in cases {
        let back = sent.clone();
        let got = read_chunks(vec![sent]);
        if want_head {
            assert!(got == Ok(back), "case {name}: all 16384 bytes come out, got {got:?}");
        } else {
            assert!(got == Err(Trouble::TooLong), "case {name}: expected TooLong, got {got:?}");
        }
    }
}

#[test]
fn answer_as_whole_bytes_for_the_first_line_and_the_headers() {
    type Case<'a> = (&'a str, u16, Kind, &'a [u8], &'a [u8]);
    let cases: Vec<Case> = vec![
        ("200 with json", 200, Kind::Json, b"{}", b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{}"),
        ("200 with line and a body", 200, Kind::Line, b"data: {}\n\n", b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\ndata: {}\n\n"),
        ("401 with nothing and no body", 401, Kind::Nothing, b"", b"HTTP/1.1 401 Unauthorized\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 0\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"),
        ("a number that is not one of them", 404, Kind::Json, b"no", b"HTTP/1.1 500 Internal Server Error\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 0\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"),
        ("200 with nothing", 200, Kind::Nothing, b"", b"HTTP/1.1 500 Internal Server Error\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 0\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"),
    ];
    for (name, status, kind, body, want) in cases {
        let got = wire::answer(status, kind, body);
        assert!(got.as_slice() == want, "case {name}: the whole answer differs, byte for byte");
    }
}

#[test]
fn answer_for_each_status_with_each_kind_and_each_body_limit() {
    let mut chance = Chance::new(0xC12_2602);
    let mut full = vec![0u8; BODY_LIMIT];
    chance.fill(&mut full);
    let mut one_more = vec![0u8; BODY_LIMIT + 1];
    chance.fill(&mut one_more);
    let mut cases: Vec<(String, u16, Kind, Vec<u8>)> = Vec::new();
    for group in [[200u16, 400, 401, 403, 500, 503], [0, 201, 302, 404, 502, 999]] {
        for status in group {
            for kind in [Kind::Json, Kind::Line, Kind::Nothing] {
                let word = match kind {
                    Kind::Json => "json",
                    Kind::Line => "line",
                    Kind::Nothing => "nothing",
                };
                cases.push((format!("{status} with {word}"), status, kind, b"hi".to_vec()));
            }
        }
    }
    cases.push(("200 with json and a body of 262144".to_string(), 200, Kind::Json, full.clone()));
    cases.push(("200 with json and a body of one more".to_string(), 200, Kind::Json, one_more.clone()));
    cases.push(("200 with line and a body of one more".to_string(), 200, Kind::Line, one_more.clone()));
    cases.push(("400 with nothing and a body of 262144".to_string(), 400, Kind::Nothing, full.clone()));
    for (name, status, kind, body) in &cases {
        let got = wire::answer(*status, *kind, body);
        let want = wanted(*status, *kind, body);
        assert!(got == want, "case {name}: the whole answer differs");
    }
}

#[test]
fn send_brings_all_262144_bytes_to_a_client_that_takes_10000_every_5_milliseconds() {
    let mut chance = Chance::new(0xC12_2603);
    let mut payload = vec![0u8; BODY_LIMIT];
    chance.fill(&mut payload);
    let total = payload.len();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let (mut house, stop, handle) = with_client(move |mut client: TcpStream, _s: Arc<AtomicBool>| {
        client.set_read_timeout(Some(SAFETY)).expect("read timeout on the client side");
        let mut buf = [0u8; 10000];
        let began = Instant::now();
        loop {
            if sink.lock().unwrap().len() >= total || began.elapsed() > WAIT {
                return;
            }
            match client.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => {
                    sink.lock().unwrap().extend_from_slice(&buf[..n]);
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => return,
            }
        }
    });
    let start = Instant::now();
    let got = wire::send(&mut house, &payload, start + WAIT);
    let waited = start.elapsed();
    let _ = handle.join();
    stop.store(true, Ordering::SeqCst);
    drop(house);
    assert!(got == Ok(()), "case slow client: every byte was sent, got {got:?}");
    assert!(waited < WAIT, "case slow client: send did not wait past until, {waited:?}");
    let got_all = seen.lock().unwrap().clone();
    assert!(got_all == payload, "case slow client: the client took all {total} bytes, byte for byte");
}

#[test]
fn send_says_too_late_at_until_to_a_client_that_takes_nothing() {
    let payload = vec![b'x'; 50_000_000];
    let (mut house, stop, handle) = with_client(|_c: TcpStream, stop: Arc<AtomicBool>| {
        while !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(20));
        }
    });
    let start = Instant::now();
    let wait = Duration::from_millis(300);
    let got = wire::send(&mut house, &payload, start + wait);
    let waited = start.elapsed();
    finish(house, &stop, handle);
    assert!(got == Err(Trouble::TooLate), "case takes nothing: expected TooLate, got {got:?}");
    assert!(waited >= wait - Duration::from_millis(50), "case takes nothing: gave up before until, {waited:?}");
    assert!(waited < wait + Duration::from_secs(1), "case takes nothing: not a second later than until, {waited:?}");
}

#[test]
fn send_says_gone_to_a_client_that_is_gone_and_the_program_lives_on() {
    let (mut house, stop, handle) = with_client(|c: TcpStream, _s: Arc<AtomicBool>| drop(c));
    // One byte the client never reads, so that its close breaks the line at once.
    let _ = house.write_all(b"x");
    thread::sleep(Duration::from_millis(300));
    let payload = vec![b'y'; 8 * 1024 * 1024];
    let start = Instant::now();
    let got = wire::send(&mut house, &payload, start + WAIT);
    let waited = start.elapsed();
    stop.store(true, Ordering::SeqCst);
    let _ = handle.join();
    assert!(got == Err(Trouble::Gone), "case gone client: expected Gone, got {got:?}");
    assert!(waited < Duration::from_secs(1), "case gone client: back at once, {waited:?}");
    assert!(house.set_nodelay(true).is_ok(), "case gone client: the test program is still there");
    drop(house);
}

#[test]
fn is_gone_tells_at_once_whether_the_client_is_gone_and_takes_nothing_away() {
    // a client that is quiet: not gone, at once, and the line waits again
    let (mut house, stop, handle) = with_client(|_c: TcpStream, stop: Arc<AtomicBool>| {
        while !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(20));
        }
    });
    house.set_read_timeout(Some(Duration::from_millis(300))).expect("timeout");
    let start = Instant::now();
    let gone = wire::is_gone(&house);
    let again = wire::is_gone(&house);
    let waited = start.elapsed();
    assert!(!gone && !again, "case quiet: is_gone says false");
    assert!(waited < Duration::from_millis(500), "case quiet: back at once, {waited:?}");
    let start = Instant::now();
    let mut buf = [0u8; 4];
    let _ = house.read(&mut buf);
    let waited = start.elapsed();
    assert!(waited >= Duration::from_millis(250), "case quiet: the connection waits again, {waited:?}");
    finish(house, &stop, handle);

    // a client that has sent more: not gone, and its bytes can still be read
    let head = small_head();
    let sent = head.clone();
    let go = Arc::new(AtomicBool::new(false));
    let may_go_on = go.clone();
    let (mut house, stop, handle) = with_client(move |mut client: TcpStream, stop: Arc<AtomicBool>| {
        let _ = client.write_all(b"PING");
        while !may_go_on.load(Ordering::SeqCst) && !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(10));
        }
        let _ = client.write_all(&sent);
        while !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(20));
        }
    });
    thread::sleep(Duration::from_millis(100));
    let start = Instant::now();
    let gone = wire::is_gone(&house);
    let waited = start.elapsed();
    assert!(!gone, "case sent more: is_gone says false");
    assert!(waited < Duration::from_millis(500), "case sent more: back at once, {waited:?}");
    let mut buf = [0u8; 4];
    let took = house.read(&mut buf).expect("case sent more: the bytes are still there");
    assert!(took == 4 && &buf == b"PING", "case sent more: is_gone took nothing away");
    go.store(true, Ordering::SeqCst);
    let start = Instant::now();
    let got = wire::read_head(&mut house, start + WAIT);
    assert!(got == Ok(head), "case sent more: the head still arrives whole, got {got:?}");
    finish(house, &stop, handle);

    // a client that has closed its own side only: gone
    let (house, stop, handle) = with_client(|client: TcpStream, stop: Arc<AtomicBool>| {
        let _ = client.shutdown(Shutdown::Write);
        while !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(20));
        }
    });
    thread::sleep(Duration::from_millis(100));
    let start = Instant::now();
    let gone = wire::is_gone(&house);
    let again = wire::is_gone(&house);
    let waited = start.elapsed();
    assert!(gone && again, "case closed its own side only: is_gone says true");
    assert!(waited < Duration::from_millis(500), "case closed its own side only: back at once, {waited:?}");
    finish(house, &stop, handle);

    // a client that has closed everything: gone
    let (house, stop, handle) = with_client(|c: TcpStream, _s: Arc<AtomicBool>| drop(c));
    thread::sleep(Duration::from_millis(100));
    let start = Instant::now();
    let gone = wire::is_gone(&house);
    let waited = start.elapsed();
    assert!(gone, "case closed everything: is_gone says true");
    assert!(waited < Duration::from_millis(500), "case closed everything: back at once, {waited:?}");
    finish(house, &stop, handle);
}
