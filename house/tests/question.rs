// Tests for house::question, written from the description of card C12-17 alone.
// Every case has a name, and every failure message names the case that failed.

use house::question::{self, Address, Asked, Head, Question};

const ADDR: &str = "https://home.local:8443"; // our address, with a port
const ADDR_NO_PORT: &str = "https://home.local"; // our address without a port
const HOST_PORT: &str = "home.local:8443"; // the host of ADDR, with its port
const HOST: &str = "home.local"; // the host of ADDR_NO_PORT
const ROOM: &str = "room-1";

type Hs<'a> = &'a [(&'a str, &'a [u8])];

fn word(n: usize) -> String {
    "a".repeat(n) // a WORD of n signs, every sign in the right form
}

fn session_word(n: usize) -> String {
    "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_".chars().take(n).collect()
}

fn read(head: &Head, address: &str) -> Question {
    question::read(head, &Address::new(address).expect("the address is right"))
}

fn head<'a>(method: &'a str, target: &'a str, headers: Hs<'a>) -> Head<'a> {
    Head { method, target, headers }
}

/// The headers of our own page or app, with a cookie.
fn ours(cookie: &str) -> Vec<(&str, &[u8])> {
    vec![("Host", HOST_PORT.as_bytes()), ("Origin", ADDR.as_bytes()), ("Cookie", cookie.as_bytes())]
}

fn asked_of(method: &str, target: &str, headers: Hs) -> Option<Asked> {
    read(&head(method, target, headers), ADDR).asked
}

fn no_asked(name: &str, target: &str) {
    let got = asked_of("GET", target, &[]);
    assert!(got.is_none(), "case {name}: target {target:?} gave {got:?}");
}

fn is_asked(name: &str, target: &str, want: Asked) {
    let got = asked_of("GET", target, &[]);
    assert!(got == Some(want), "case {name}: target {target:?} gave {got:?}");
}

#[test]
fn asked_the_four_forms() {
    let (w, long, room) = (word(22), word(64), Some(ROOM.to_string()));
    let values = |ask: &String, room| Asked::Values { ask: ask.clone(), room };
    is_asked("values of the whole home", &format!("/api/home/v2/values?ask={w}"), values(&w, None));
    is_asked("values of one room", &format!("/api/home/v2/values?ask={w}&room={ROOM}"), values(&w, room));
    is_asked("a word of 64 signs", &format!("/api/home/v2/values?ask={long}"), values(&long, None));
    is_asked("names", &format!("/api/home/v2/names?ask={w}"), Asked::Names { ask: w });
    is_asked("the open line", "/api/home/v2/changes", Asked::Line);
}

#[test]
fn asked_one_sign_off() {
    let w = word(22);
    let bases = [
        format!("/api/home/v2/values?ask={w}"),
        format!("/api/home/v2/values?ask={w}&room={ROOM}"),
        format!("/api/home/v2/names?ask={w}"),
        "/api/home/v2/changes".to_string(),
    ];
    for (i, base) in bases.iter().enumerate() {
        no_asked(&format!("form {i}, one sign more in front"), &format!("x{base}"));
        no_asked(&format!("form {i}, one sign more behind"), &format!("{base}/"));
        no_asked(&format!("form {i}, one sign more in the middle"), &format!("{}x{}", &base[..13], &base[13..]));
        no_asked(&format!("form {i}, one sign less"), &format!("{}{}", &base[..5], &base[6..]));
    }
}

#[test]
fn asked_query_order_and_names() {
    let w = word(22);
    no_asked("room before ask", &format!("/api/home/v2/values?room={ROOM}&ask={w}"));
    no_asked("ask twice", &format!("/api/home/v2/values?ask={w}&ask={w}"));
    no_asked("room twice", &format!("/api/home/v2/values?ask={w}&room={ROOM}&room={ROOM}"));
    no_asked("another name after room", &format!("/api/home/v2/values?ask={w}&rooms={ROOM}"));
    no_asked("another name for ask", &format!("/api/home/v2/values?asks={w}"));
    no_asked("room behind names", &format!("/api/home/v2/names?ask={w}&room={ROOM}"));
    no_asked("an empty word", "/api/home/v2/values?ask=");
    no_asked("an empty room", &format!("/api/home/v2/values?ask={w}&room="));
    no_asked("& at the end", &format!("/api/home/v2/values?ask={w}&"));
    no_asked("? behind changes", "/api/home/v2/changes?x=1");
    no_asked("? alone behind changes", "/api/home/v2/changes?");
    no_asked("# and a word behind changes", "/api/home/v2/changes#top");
    no_asked("# and a word behind ask", &format!("/api/home/v2/values?ask={w}#top"));
}

#[test]
fn asked_target_shape() {
    let w = word(22);
    no_asked("%61sk is not decoded", &format!("/api/home/v2/values?ask=%61sk{}", &w[5..]));
    no_asked(".. in the path", "/api/home/../home/v2/changes");
    no_asked("two slashes in front", "//api/home/v2/changes");
    no_asked("a slash at the end", "/api/home/v2/changes/");
    no_asked("large letters in the path", "/API/home/v2/changes");
    no_asked("large letters in home", "/api/Home/v2/changes");
    no_asked("a whole address as the target", &format!("{ADDR}/api/home/v2/changes"));
    no_asked("an empty target", "");
    no_asked("only a slash", "/");
}

#[test]
fn asked_method_must_be_get() {
    for m in ["POST", "PUT", "DELETE", "HEAD", "OPTIONS", "get", "Get", ""] {
        let got = asked_of(m, "/api/home/v2/changes", &[]);
        assert!(got.is_none(), "method {m:?} must give no asked");
    }
    is_asked("GET itself", "/api/home/v2/changes", Asked::Line);
}

#[test]
fn asked_body_headers() {
    let w = word(22);
    let target = format!("/api/home/v2/values?ask={w}");
    let s = session_word(43);
    let cookie = format!("__Host-cave={s}");
    let base = ours(&cookie);
    let bad: &[(&str, Hs)] = &[
        ("a content-length of 5", &[("Content-Length", &b"5"[..])]),
        ("a content-length of 00", &[("Content-Length", &b"00"[..])]),
        ("an empty content-length", &[("Content-Length", &[])]),
        ("two content-lengths with 0", &[("Content-Length", &b"0"[..]), ("content-length", &b"0"[..])]),
        ("a content-length of 0 and of 5", &[("Content-Length", &b"0"[..]), ("Content-Length", &b"5"[..])]),
        ("a transfer-encoding chunked", &[("Transfer-Encoding", &b"chunked"[..])]),
        ("an empty transfer-encoding", &[("Transfer-Encoding", &[])]),
        ("a transfer-encoding of any kind", &[("TRANSFER-ENCODING", &b"gzip, chunked"[..])]),
        ("an expect", &[("Expect", &b"100-continue"[..])]),
        ("an empty expect", &[("expect", &[])]),
    ];
    for (name, extra) in bad {
        let mut hs = base.clone();
        hs.extend(extra.iter().map(|(n, v)| (*n, *v)));
        let q = read(&head("GET", &target, &hs), ADDR);
        assert!(q.asked.is_none(), "case {name}: asked must be none");
        assert!(q.session.as_deref() == Some(s.as_str()), "case {name}: the session must stay");
        assert!(q.from_us, "case {name}: from_us must stay true");
    }
    let mut hs = base.clone();
    hs.extend([("Content-Length", &b"0"[..])]);
    let q = read(&head("GET", &target, &hs), ADDR);
    assert!(q.asked == Some(Asked::Values { ask: w.clone(), room: None }), "one content-length of 0 keeps asked");
}

#[test]
fn asked_word_and_id_forms() {
    let words = [
        ("a word with 21 signs", word(21), false),
        ("a word with 22 signs", word(22), true),
        ("a word with 64 signs", word(64), true),
        ("a word with 65 signs", word(65), false),
        ("a word with +", format!("{}+", word(21)), false),
        ("a word with /", format!("{}/", word(21)), false),
        ("a word with =", format!("{}=", word(21)), false),
        ("a word with a space", format!("{} ", word(21)), false),
        ("a word with a Turkish letter", format!("{}ğ", word(21)), false),
    ];
    for (name, w, ok) in &words {
        let got = asked_of("GET", &format!("/api/home/v2/values?ask={w}"), &[]);
        assert!(got.is_some() == *ok, "case {name}: word {w:?}");
    }
    let ids = [
        ("an id with 1 sign", "a".to_string(), true),
        ("an id with 64 signs", "a".repeat(64), true),
        ("an id with 65 signs", "a".repeat(65), false),
        ("an id with a large letter", "Room-1".to_string(), false),
        ("an id that begins with a point", ".room".to_string(), false),
        ("an id that begins with a dash", "-room".to_string(), false),
    ];
    for (name, id, ok) in &ids {
        let got = asked_of("GET", &format!("/api/home/v2/values?ask={}&room={id}", word(22)), &[]);
        assert!(got.is_some() == *ok, "case {name}: id {id:?}");
    }
}

#[test]
fn session_cookie() {
    let good = session_word(43);
    let other = format!("{}Z", &good[..42]); // another word of the right form
    let cases = [
        ("only other cookies", "other=abc; second=x".to_string(), None),
        ("ours before others", format!("__Host-cave={good}; other=abc"), Some(good.as_str())),
        ("ours behind others", format!("other=abc; __Host-cave={good}"), Some(good.as_str())),
        ("spaces around the pairs", format!("  other=abc ;  __Host-cave={good}  "), Some(good.as_str())),
        ("twice with the same word", format!("__Host-cave={good}; __Host-cave={good}"), None),
        ("twice with another word", format!("__Host-cave={good}; __Host-cave={other}"), None),
        ("in quotes", format!("__Host-cave=\"{good}\""), None),
        ("42 signs", format!("__Host-cave={}", session_word(42)), None),
        ("44 signs", format!("__Host-cave={}", session_word(44)), None),
        ("a space inside the word", format!("{} {}", &good[..21], &good[21..]), None),
        ("small letters in its name", format!("__host-cave={good}"), None),
        ("without a =", "__Host-cave".to_string(), None),
        ("a bare pair beside a good one", format!("__Host-cave; __Host-cave={good}"), Some(good.as_str())),
        ("a pair without = among others", format!("foo; __Host-cave={good}"), Some(good.as_str())),
    ];
    for (name, cookie, want) in &cases {
        let q = read(&head("GET", "/api/home/v2/changes", &[("Cookie", cookie.as_bytes())]), ADDR);
        assert!(q.session.as_deref() == *want, "case {name}: cookie {cookie:?} gave {:?}", q.session);
    }
    let q = read(&head("GET", "/api/home/v2/changes", &[]), ADDR);
    assert!(q.session.is_none(), "case no cookie header at all");
    let c = format!("__Host-cave={good}");
    let q = read(&head("GET", "/api/home/v2/changes", &[("Cookie", c.as_bytes()), ("COOKIE", &b"other=1"[..])]), ADDR);
    assert!(q.session.is_none(), "case two cookie headers");
    let q = read(&head("GET", "/api/home/v2/changes", &[("cOoKiE", c.as_bytes())]), ADDR);
    assert!(q.session.as_deref() == Some(good.as_str()), "case the cookie name in other case");
    let mut raw = b"other=\xff\xfe; __Host-cave=".to_vec();
    raw.extend_from_slice(good.as_bytes());
    let q = read(&head("GET", "/api/home/v2/changes", &[("Cookie", &raw[..])]), ADDR);
    assert!(q.session.as_deref() == Some(good.as_str()), "case a non-UTF-8 cookie beside ours");
}

#[test]
fn from_us_table() {
    let hosts: &[(&str, Hs)] = &[
        ("missing", &[]),
        ("right", &[("Host", HOST_PORT.as_bytes())]),
        ("right, other case", &[("host", HOST_PORT.as_bytes())]),
        ("wrong", &[("Host", b"other.example")]),
        ("twice", &[("Host", HOST_PORT.as_bytes()), ("HOST", HOST_PORT.as_bytes())]),
        ("empty", &[("Host", b"")]),
    ];
    let origins: &[(&str, Hs)] = &[
        ("missing", &[]),
        ("right", &[("Origin", ADDR.as_bytes())]),
        ("wrong", &[("Origin", b"https://other.example")]),
        ("twice", &[("Origin", ADDR.as_bytes()), ("origin", ADDR.as_bytes())]),
    ];
    let sites: &[(&str, Hs)] = &[
        ("missing", &[]),
        ("right", &[("Sec-Fetch-Site", b"same-origin")]),
        ("wrong", &[("Sec-Fetch-Site", b"cross-site")]),
        ("twice", &[("Sec-Fetch-Site", b"same-origin"), ("SEC-FETCH-SITE", b"same-origin")]),
    ];
    for (hn, hv) in hosts {
        for (on, ov) in origins {
            for (sn, sv) in sites {
                let mut hs: Vec<(&str, &[u8])> = Vec::new();
                hs.extend_from_slice(hv);
                hs.extend_from_slice(ov);
                hs.extend_from_slice(sv);
                let q = read(&head("GET", "/api/home/v2/changes", &hs), ADDR);
                let want = (*hn == "right" || *hn == "right, other case")
                    && (*on == "missing" || *on == "right")
                    && (*sn == "missing" || *sn == "right")
                    && (*on == "right" || *sn == "right");
                assert!(q.from_us == want, "host {hn}, origin {on}, sec-fetch-site {sn}");
            }
        }
    }
}

#[test]
fn from_us_wrong_values() {
    fn check(name: &str, pairs: &[(&str, &str)], want: bool) {
        let hs: Vec<(&str, &[u8])> = pairs.iter().map(|(n, v)| (*n, v.as_bytes())).collect();
        let q = read(&head("GET", "/api/home/v2/changes", &hs), ADDR_NO_PORT);
        assert!(q.from_us == want, "case {name}");
    }
    check("origin only", &[("Host", HOST), ("Origin", ADDR_NO_PORT)], true);
    check("fetch-site only", &[("Host", HOST), ("Sec-Fetch-Site", "same-origin")], true);
    check("both", &[("Host", HOST), ("Origin", ADDR_NO_PORT), ("Sec-Fetch-Site", "same-origin")], true);
    check("header names in other case", &[("hOsT", HOST), ("oRiGiN", ADDR_NO_PORT)], true);
    check(
        "extra headers from a server in front",
        &[("Host", HOST), ("Origin", ADDR_NO_PORT), ("X-Forwarded-Host", "evil.example"), ("Forwarded", "for=1.2.3.4")],
        true,
    );
    check("origin null", &[("Host", HOST), ("Origin", "null")], false);
    check("origin with a slash at the end", &[("Host", HOST), ("Origin", "https://home.local/")], false);
    check("origin with http", &[("Host", HOST), ("Origin", "http://home.local")], false);
    check("origin with another port", &[("Host", HOST), ("Origin", "https://home.local:8443")], false);
    check("origin of another host", &[("Host", HOST), ("Origin", "https://other.local")], false);
    check("host with large letters", &[("Host", "HOME.local"), ("Origin", ADDR_NO_PORT)], false);
    check("host with a point at the end", &[("Host", "home.local."), ("Origin", ADDR_NO_PORT)], false);
    check("host with :443", &[("Host", "home.local:443"), ("Origin", ADDR_NO_PORT)], false);
    check("fetch-site cross-site", &[("Host", HOST), ("Sec-Fetch-Site", "cross-site")], false);
    check("fetch-site none", &[("Host", HOST), ("Sec-Fetch-Site", "none")], false);
    check("fetch-site with large letters", &[("Host", HOST), ("Sec-Fetch-Site", "Same-Origin")], false);
    check("neither origin nor fetch-site", &[("Host", HOST)], false);
    check("no host at all", &[("Origin", ADDR_NO_PORT), ("Sec-Fetch-Site", "same-origin")], false);
    check("an empty host", &[("Host", ""), ("Origin", ADDR_NO_PORT)], false);
    // With a port in our address, the Host carries the port and the Origin the whole address.
    for (host, origin, want) in [(HOST, ADDR, false), (HOST_PORT, ADDR_NO_PORT, false), (HOST_PORT, ADDR, true)] {
        let hs = [("Host", host.as_bytes()), ("Origin", origin.as_bytes())];
        assert!(read(&head("GET", "/x", &hs), ADDR).from_us == want, "host {host}, origin {origin}");
    }
}

#[test]
fn is_address_rules() {
    let long = |last: usize| format!("https://{}{}", format!("{}.", "a".repeat(63)).repeat(3), "a".repeat(last));
    let cases = [
        ("our address with a port", ADDR.to_string(), true),
        ("our address without a port", ADDR_NO_PORT.to_string(), true),
        ("an ordinary port", "https://home.local:8080".to_string(), true),
        ("http is not https", "http://home.local".to_string(), false),
        ("large letters in the scheme", "HTTPS://home.local".to_string(), false),
        ("one slash in the scheme", "https:/home.local".to_string(), false),
        ("no host at all", "https://".to_string(), false),
        ("a host of one sign", "https://a".to_string(), true),
        ("a host of 253 signs", long(61), true),
        ("a host of 254 signs", long(62), false),
        ("a part of 63 signs", format!("https://{}.local", "a".repeat(63)), true),
        ("a part of 64 signs", format!("https://{}.local", "a".repeat(64)), false),
        ("a - inside of a part", "https://my-home.local".to_string(), true),
        ("a large letter in the host", "https://Home.local".to_string(), false),
        ("an underscore in the host", "https://home_local".to_string(), false),
        ("a letter with a ring in the host", "https://håome.local".to_string(), false),
        ("begins with a dash", "https://-home.local".to_string(), false),
        ("a part ends with a dash", "https://home-.local".to_string(), false),
        ("the last part begins with a dash", "https://home.-local".to_string(), false),
        ("ends with a dash", "https://home.local-".to_string(), false),
        ("begins with a point", "https://.home.local".to_string(), false),
        ("ends with a point", "https://home.local.".to_string(), false),
        ("two points beside each other", "https://home..local".to_string(), false),
        ("port 1", "https://home.local:1".to_string(), true),
        ("port 65535", "https://home.local:65535".to_string(), true),
        ("port 443 is left out by a browser", "https://home.local:443".to_string(), false),
        ("port 0", "https://home.local:0".to_string(), false),
        ("port 65536", "https://home.local:65536".to_string(), false),
        ("port with a 0 in front", "https://home.local:0443".to_string(), false),
        ("port 00", "https://home.local:00".to_string(), false),
        ("port with no number", "https://home.local:".to_string(), false),
        ("port with letters", "https://home.local:80x".to_string(), false),
        ("port with a plus", "https://home.local:+80".to_string(), false),
        ("two ports", "https://home.local:80:90".to_string(), false),
        ("a slash behind the host", "https://home.local/".to_string(), false),
        ("a path behind the host", "https://home.local/api".to_string(), false),
        ("a space behind the host", "https://home.local ".to_string(), false),
        ("a space in front", " https://home.local".to_string(), false),
    ];
    for (name, a, want) in &cases {
        assert!(Address::new(a).is_some() == *want, "case {name}: {a}");
    }
}

#[test]
fn parts_do_not_depend_on_each_other() {
    let s = session_word(43);
    let cookie = format!("__Host-cave={s}");
    let ours = ours(&cookie);
    let q = read(&head("POST", "/definitely/not/ours", &ours), ADDR);
    assert!(
        q.asked.is_none() && q.session.as_deref() == Some(s.as_str()) && q.from_us,
        "a wrong form keeps the other two parts"
    );
    let mut with_body = ours.clone();
    with_body.extend([("Content-Length", &b"5"[..])]);
    let q = read(&head("GET", "/api/home/v2/changes", &with_body), ADDR);
    assert!(q.asked.is_none() && q.session.is_some() && q.from_us, "a body keeps the other two parts");
    let q = read(&head("GET", "/api/home/v2/changes", &[]), ADDR);
    assert!(q.asked == Some(Asked::Line) && q.session.is_none() && !q.from_us, "no session and not from us keep asked");
}

#[test]
fn question_debug_hides_the_session_word() {
    let a = session_word(43);
    let b = format!("{}Z", &a[..42]); // another word of the right form
    let shown = |cookie: &str| {
        let q = read(&head("GET", "/api/home/v2/changes", &[("Cookie", cookie.as_bytes())]), ADDR);
        format!("{:?}", q.clone())
    };
    let first = shown(&format!("__Host-cave={a}"));
    assert!(!first.contains(&a[..8]), "the debug must not contain the session word: {first}");
    assert!(shown(&format!("__Host-cave={b}")) == first, "the debug must not depend on the word");
    assert!(shown("other=1") != first, "the debug must say whether there is a session");
}

#[test]
fn the_decision_orders_401_before_403_before_400() {
    use decisions::answer::{Decision, Moment, Question as Their, Session, may_answer};
    let s = session_word(43);
    let cookie = format!("__Host-cave={s}");
    let hs = ours(&cookie);
    let q = read(&head("GET", "/wrong/form", &hs), ADDR);
    assert!(q.asked.is_none() && q.session.is_some() && q.from_us, "a wrong form keeps the other two parts");
    let open = Moment {
        time: 1_000,
        session: Some(Session { began: 0, last_used: 0, closed: false }),
        key_taken_away: false,
        from_us: q.from_us,
        is_owner: false,
        last_yes: None,
    };
    let not_ours = Moment { from_us: false, ..open };
    let signed_out = Moment { session: None, ..not_ours };
    assert!(may_answer(None, open) == Decision::WrongForm, "open, from us, wrong form -> 400");
    assert!(may_answer(None, not_ours) == Decision::NotAllowed, "open, not from us -> 403");
    assert!(may_answer(None, signed_out) == Decision::SignedOut, "no session -> 401, also with a wrong form");
    assert!(may_answer(Some(Their::Line), open) == Decision::Answer, "the line, from us, with an open session");
}

// A second, slow and simple version of the same rules, for the play by chance below.

fn ref_word(w: &str) -> bool {
    (22..=64).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn ref_id(t: &str) -> bool {
    let b = t.as_bytes();
    (1..=64).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'.' || *c == b'_' || *c == b'-')
}

fn ref_session_word(w: &[u8]) -> bool {
    w.len() == 43 && w.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
}

fn ref_values<'a>(head: &'a Head, name: &str) -> Vec<&'a [u8]> {
    head.headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| *v).collect()
}

fn ref_trim(mut b: &[u8]) -> &[u8] {
    while b.first() == Some(&b' ') {
        b = &b[1..];
    }
    while b.last() == Some(&b' ') {
        b = &b[..b.len() - 1];
    }
    b
}

fn ref_asked(head: &Head) -> Option<Asked> {
    let brings = ["Transfer-Encoding", "Expect"].iter().any(|name| !ref_values(head, name).is_empty());
    let lengths = ref_values(head, "Content-Length");
    if head.method != "GET" || brings || !(lengths.is_empty() || lengths == [&b"0"[..]]) {
        return None;
    }
    if head.target == "/api/home/v2/changes" {
        return Some(Asked::Line);
    }
    let (path, query) = head.target.split_once('?')?;
    let parts: Vec<(&str, &str)> = query.split('&').map(|part| part.split_once('=')).collect::<Option<_>>()?;
    let (ask, room) = match (path, &parts[..]) {
        ("/api/home/v2/names", [("ask", ask)]) if ref_word(ask) => return Some(Asked::Names { ask: ask.to_string() }),
        ("/api/home/v2/values", [("ask", ask)]) => (ask, None),
        ("/api/home/v2/values", [("ask", ask), ("room", id)]) if ref_id(id) => (ask, Some(id.to_string())),
        _ => return None,
    };
    ref_word(ask).then(|| Asked::Values { ask: ask.to_string(), room })
}

fn ref_session(head: &Head) -> Option<String> {
    let cookies = ref_values(head, "Cookie");
    if cookies.len() != 1 {
        return None;
    }
    let mut found: Option<&[u8]> = None;
    for pair in cookies[0].split(|b| *b == b';') {
        let pair = ref_trim(pair);
        let Some(at) = pair.iter().position(|b| *b == b'=') else {
            continue;
        };
        if &pair[..at] == b"__Host-cave" {
            if found.is_some() {
                return None;
            }
            found = Some(&pair[at + 1..]);
        }
    }
    let word = found?;
    if ref_session_word(word) { Some(String::from_utf8_lossy(word).into_owned()) } else { None }
}

fn ref_from_us(head: &Head, address: &str) -> bool {
    let host_port = address.strip_prefix("https://").unwrap_or(address);
    let hosts = ref_values(head, "Host");
    if hosts.len() != 1 || hosts[0] != host_port.as_bytes() {
        return false;
    }
    let origins = ref_values(head, "Origin");
    if origins.len() > 1 || origins.first().is_some_and(|o| *o != address.as_bytes()) {
        return false;
    }
    let sites = ref_values(head, "Sec-Fetch-Site");
    if sites.len() > 1 || sites.first().is_some_and(|s| *s != &b"same-origin"[..]) {
        return false;
    }
    !origins.is_empty() || !sites.is_empty()
}

fn ref_read(head: &Head, address: &str) -> Question {
    Question { asked: ref_asked(head), session: ref_session(head), from_us: ref_from_us(head, address) }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[test]
fn many_heads_match_the_slow_version() {
    let mut rng = Rng(0x0123_4567_89ab_cdef);
    let methods = ["GET", "POST", "PUT", "DELETE", "HEAD", "OPTIONS", "get", ""];
    let w22 = word(22);
    let s43 = session_word(43);
    let targets = [
        format!("/api/home/v2/values?ask={w22}"),
        format!("/api/home/v2/values?ask={}", word(64)),
        format!("/api/home/v2/values?ask={w22}&room={ROOM}"),
        format!("/api/home/v2/names?ask={w22}"),
        "/api/home/v2/changes".to_string(),
        format!("/api/home/v2/values?ask={}", word(65)),
        format!("/api/home/v2/values?ask={w22}&room=.bad"),
        format!("/api/home/v2/values?room={ROOM}&ask={w22}"),
        format!("/api/home/v2/values?ask={w22}&room={ROOM}&room={ROOM}"),
        format!("/api/home/v2/names?ask={w22}&room={ROOM}"),
        format!("/api/home/v2/names?ask={w22}&"),
        "/api/home/v2/changes?".to_string(),
        "x".repeat(300),
    ];
    let host_g: &[Hs] = &[
        &[],
        &[("Host", HOST_PORT.as_bytes())],
        &[("Host", HOST.as_bytes())],
        &[("host", HOST_PORT.as_bytes())],
        &[("Host", b"other.example")],
        &[("Host", HOST_PORT.as_bytes()), ("HOST", HOST_PORT.as_bytes())],
        &[("Host", b"")],
    ];
    let origin_g: &[Hs] = &[
        &[],
        &[("Origin", ADDR.as_bytes())],
        &[("Origin", ADDR_NO_PORT.as_bytes())],
        &[("Origin", b"null")],
        &[("Origin", b"https://home.local/")],
        &[("Origin", ADDR.as_bytes()), ("origin", ADDR.as_bytes())],
    ];
    let site_g: &[Hs] = &[
        &[],
        &[("Sec-Fetch-Site", b"same-origin")],
        &[("sec-fetch-site", b"same-origin")],
        &[("Sec-Fetch-Site", b"cross-site")],
        &[("Sec-Fetch-Site", b"same-origin"), ("SEC-FETCH-SITE", b"same-origin")],
    ];
    let body_g: &[Hs] = &[
        &[],
        &[("Content-Length", b"0")],
        &[("Content-Length", b"5")],
        &[("Content-Length", b"00")],
        &[("Content-Length", b"0"), ("content-length", b"0")],
        &[("Transfer-Encoding", b"chunked")],
        &[("Expect", b"100-continue")],
    ];
    let junk_g: &[Hs] = &[
        &[],
        &[("X-Forwarded-Host", b"evil.example"), ("Forwarded", b"for=1.2.3.4")],
        &[("X-Pad", &b"0123456789abcdef"[..]); 100],
    ];
    let mut cookies = [
        format!("__Host-cave={s43}"),
        format!("other=1; __Host-cave={s43}"),
        format!("__Host-cave={s43}; __Host-cave={s43}"),
        format!("__Host-cave; __Host-cave={s43}"),
        format!("__host-cave={s43}"),
        "__Host-cave".to_string(),
        format!("__Host-cave={}", session_word(42)),
        format!("__Host-cave={}", session_word(44)),
    ]
    .map(String::into_bytes)
    .to_vec();
    cookies.push([b"other=\xff\xfe; __Host-cave=", s43.as_bytes()].concat());
    for i in 0..100_000 {
        let method = methods[rng.below(methods.len())];
        let target = &targets[rng.below(targets.len())];
        let mut hs: Vec<(&str, &[u8])> = Vec::new();
        for g in [host_g, origin_g, site_g, body_g, junk_g] {
            hs.extend_from_slice(g[rng.below(g.len())]);
        }
        hs.extend(cookies.get(rng.below(cookies.len() + 1)).map(|cookie| ("Cookie", &cookie[..])));
        if rng.below(20) == 0 {
            hs.push(("COOKIE", b"other=1"));
        }
        let addr = if i % 2 == 0 { ADDR } else { ADDR_NO_PORT };
        let one = Head { method, target: target.as_str(), headers: &hs };
        let got = read(&one, addr);
        let want = ref_read(&one, addr);
        assert!(got == want, "head {i}: method {method:?} target {target:?} headers {hs:?}");
    }
}
