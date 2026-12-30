use house::question::{Address, Asked, Head, Knocking, Question, knocking, read};

const ADDRESS: &str = "https://example.test:8443";
const TARGET: &str = "/api/door/v1/me";
const WORD: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ";
const HOST: &[u8] = b"example.test:8443";
const ORIGIN: &[u8] = ADDRESS.as_bytes();
const SITE: &[u8] = b"same-origin";
const JSON: &[u8] = b"application/json";
const IP: &[u8] = b"192.0.2.1";
const COOKIE: &[u8] = b"__Host-cave=abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ";
const COOKIE_TWICE: &[u8] =
    b"__Host-cave=abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ; __Host-cave=abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ";
const COOKIE_42: &[u8] = b"__Host-cave=abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOP";
const COOKIE_OTHERS: &[u8] = b"other=one; __Host-cave=abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ; last=two";
const BAD: &[u8] = b"\xff";

type Header = (&'static str, &'static [u8]);
type Headers = Vec<Header>;

// The right head also mixes the case of every header name.
const RIGHT: &[Header] = &[
    ("hOsT", HOST),
    ("oRiGiN", ORIGIN),
    ("sEc-FeTcH-sItE", SITE),
    ("CoNtEnT-TyPe", JSON),
    ("CaVe-AdDrEsS", IP),
    ("CoOkIe", COOKIE),
];
const TWO_ADDRESSES: &[Header] = &[("Cave-Address", IP), ("cave-address", IP)];

fn address() -> Address {
    Address::new(ADDRESS).expect("the address is right")
}

fn call(method: &str, target: &str, headers: &[Header]) -> Option<Knocking> {
    let head = Head { method, target, headers };
    knocking(&head, &address())
}

fn changed(name: &str, replacements: &[Header]) -> Headers {
    let mut headers = RIGHT.to_vec();
    headers.retain(|(candidate, _)| !candidate.eq_ignore_ascii_case(name));
    headers.extend_from_slice(replacements);
    headers
}

fn added(name: &'static str, value: &'static [u8]) -> Headers {
    let mut headers = RIGHT.to_vec();
    headers.push((name, value));
    headers
}

fn content_type(value: &'static [u8]) -> Headers {
    changed("Content-Type", &[("Content-Type", value)])
}

fn door(method: &str, target: &str, headers: &[Header], case: &str) -> Knocking {
    call(method, target, headers).unwrap_or_else(|| panic!("{case}: expected a door question"))
}

#[test]
fn right_question_has_all_four_fields_and_traits() {
    fn needs_eq<T: Eq>() {}
    needs_eq::<Knocking>();
    let expected = Knocking {
        name: "me".to_owned(),
        address: "192.0.2.1".to_owned(),
        session: Some(WORD.to_owned()),
        from_us: true,
    };
    let actual = door("POST", TARGET, RIGHT, "right");
    assert_eq!(actual, expected);
    assert_eq!(actual.clone(), expected);
}

#[test]
fn name_requires_the_right_form() {
    let cases = [
        ("GET", "GET", RIGHT.to_vec(), ""),
        ("no Content-Type", "POST", changed("Content-Type", &[]), ""),
        ("two Content-Type", "POST", added("content-type", JSON), ""),
        ("text/plain", "POST", content_type(b"text/plain"), ""),
        ("application/jsonx", "POST", content_type(b"application/jsonx"), ""),
        ("Application/JSON", "POST", content_type(b"Application/JSON"), "me"),
        ("parameters", "POST", content_type(b"application/json; charset=utf-8"), "me"),
        ("Transfer-Encoding", "POST", added("tRaNsFeR-EnCoDiNg", b"chunked"), ""),
        ("Expect", "POST", added("eXpEcT", b"100-continue"), ""),
    ];
    for (label, method, headers, expected) in cases {
        let actual = door(method, TARGET, &headers, label);
        assert_eq!(actual.name, expected, "{label}");
    }
}

#[test]
fn target_decides_door_and_supplies_the_whole_name() {
    let cases = [
        ("prefix alone", "/api/door/v1/", Some("")),
        ("no final slash", "/api/door/v1", None),
        ("another version", "/api/door/v2/me", None),
        ("target case", "/API/door/v1/me", None),
        ("slash in name", "/api/door/v1/me/", Some("me/")),
        ("question mark in name", "/api/door/v1/me?x=1", Some("me?x=1")),
        ("absolute target", "https://example.test/api/door/v1/me", None),
    ];
    for (label, target, expected) in cases {
        let actual = call("POST", target, RIGHT);
        assert_eq!(actual.as_ref().map(|value| value.name.as_str()), expected, "{label}");
    }
}

#[test]
fn address_is_canonical_and_shared_by_a_network() {
    let cases: &[(&str, &[Header], &str)] = &[
        ("missing", &[], "unknown"),
        ("twice", TWO_ADDRESSES, "unknown"),
        ("IPv4", &[("Cave-Address", IP)], "192.0.2.1"),
        ("mapped lower", &[("Cave-Address", b"::ffff:192.0.2.1")], "192.0.2.1"),
        ("mapped upper", &[("Cave-Address", b"::FFFF:C000:201")], "192.0.2.1"),
        ("network first", &[("Cave-Address", b"2001:db8:1:2::7")], "2001:db8:1:2::"),
        ("network upper", &[("Cave-Address", b"2001:DB8:1:2:0:0:0:8")], "2001:db8:1:2::"),
        ("network full", &[("Cave-Address", b"2001:db8:1:2:ffff:ffff:ffff:ffff")], "2001:db8:1:2::"),
        ("another network", &[("Cave-Address", b"2001:db8:1:3::7")], "2001:db8:1:3::"),
        ("loopback", &[("Cave-Address", b"::1")], "::"),
        ("unspecified", &[("Cave-Address", b"::")], "::"),
        ("empty", &[("Cave-Address", b"")], "unknown"),
        ("port", &[("Cave-Address", b"192.0.2.1:80")], "unknown"),
        ("inside space", &[("Cave-Address", b"192.0. 2.1")], "unknown"),
        ("leading zero", &[("Cave-Address", b"192.0.2.01")], "unknown"),
        ("short IPv4", &[("Cave-Address", b"192.0.2")], "unknown"),
        ("large part", &[("Cave-Address", b"192.0.2.256")], "unknown"),
        ("zone", &[("Cave-Address", b"fe80::1%eth0")], "unknown"),
        ("brackets", &[("Cave-Address", b"[2001:db8::1]")], "unknown"),
        ("bad hex", &[("Cave-Address", b"::gggg")], "unknown"),
        ("comma", &[("Cave-Address", b"192.0.2.1, 192.0.2.2")], "unknown"),
        ("host name", &[("Cave-Address", b"example.test")], "unknown"),
        ("not UTF-8", &[("Cave-Address", BAD)], "unknown"),
    ];
    for &(label, values, expected) in cases {
        let headers = changed("Cave-Address", values);
        let actual = door("POST", TARGET, &headers, label);
        assert_eq!(actual.address, expected, "{label}");
    }
}

#[test]
fn session_follows_the_read_cookie_rule() {
    let cases: &[(&str, &[u8], Option<&str>)] = &[
        ("once", COOKIE, Some(WORD)),
        ("twice", COOKIE_TWICE, None),
        ("42 signs", COOKIE_42, None),
        ("beside others", COOKIE_OTHERS, Some(WORD)),
    ];
    for &(label, value, expected) in cases {
        let headers = changed("Cookie", &[("Cookie", value)]);
        let actual = door("POST", TARGET, &headers, label);
        assert_eq!(actual.session.as_deref(), expected, "{label}");
    }
}

#[test]
fn door_from_us_requires_origin_and_exact_values() {
    let cases: &[(&str, &str, &[Header], bool)] = &[
        ("Host missing", "Host", &[], false),
        ("Host twice", "Host", &[("Host", HOST), ("host", HOST)], false),
        ("Host value", "Host", &[("Host", b"other.test")], false),
        ("Host case", "Host", &[("Host", b"EXAMPLE.TEST:8443")], false),
        ("Host slash", "Host", &[("Host", b"example.test:8443/")], false),
        ("Origin missing", "Origin", &[], false),
        ("Origin twice", "Origin", &[("Origin", ORIGIN), ("origin", ORIGIN)], false),
        ("Origin value", "Origin", &[("Origin", b"https://other.test:8443")], false),
        ("Origin case", "Origin", &[("Origin", b"HTTPS://example.test:8443")], false),
        ("Origin slash", "Origin", &[("Origin", b"https://example.test:8443/")], false),
        ("Origin null", "Origin", &[("Origin", b"null")], false),
        ("Site missing", "Sec-Fetch-Site", &[], true),
        ("Site twice", "Sec-Fetch-Site", &[("Sec-Fetch-Site", SITE), ("sec-fetch-site", SITE)], false),
        ("Site value", "Sec-Fetch-Site", &[("Sec-Fetch-Site", b"cross-site")], false),
        ("Site case", "Sec-Fetch-Site", &[("Sec-Fetch-Site", b"Same-Origin")], false),
        ("Site slash", "Sec-Fetch-Site", &[("Sec-Fetch-Site", b"same-origin/")], false),
    ];
    for &(label, name, values, expected) in cases {
        let headers = changed(name, values);
        let actual = door("POST", TARGET, &headers, label);
        assert_eq!(actual.from_us, expected, "{label}");
    }
}

#[test]
fn debug_shows_the_fields_but_not_the_session_word() {
    let actual = door("POST", TARGET, RIGHT, "debug");
    let shown = format!("{actual:?}");
    for text in ["name: \"me\"", "address: \"192.0.2.1\"", "has_session: true", "from_us: true"] {
        assert!(shown.contains(text), "{text} missing from {shown}");
    }
    assert!(!shown.contains(WORD), "session word leaked: {shown}");
}

#[test]
fn read_is_unchanged_and_ignores_door_only_headers() {
    let headers: [Header; 5] = [
        ("Host", HOST),
        ("Sec-Fetch-Site", SITE),
        ("Cave-Address", BAD),
        ("Content-Type", b"text/plain"),
        ("Cookie", COOKIE),
    ];
    let head = Head { method: "GET", target: "/api/home/v2/changes", headers: &headers };
    let actual = read(&head, &address());
    let expected = Question { asked: Some(Asked::Line), session: Some(WORD.to_owned()), from_us: true };
    assert_eq!(actual, expected);
}
