use crate::forms::is_word;
use std::fmt;
use std::net::{IpAddr, Ipv6Addr};

const COOKIE_NAME: &[u8] = b"__Host-cave";
const SAME_ORIGIN: &[u8] = b"same-origin";
const ZERO: &[u8] = b"0";

pub struct Head<'a> {
    pub method: &'a str,
    pub target: &'a str,
    pub headers: &'a [(&'a str, &'a [u8])],
}

#[derive(Clone, PartialEq, Eq)]
pub struct Question {
    pub asked: Option<Asked>,
    pub session: Option<String>,
    pub from_us: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Asked {
    Values { ask: String, room: Option<String> },
    Names { ask: String },
    Line,
}

impl fmt::Debug for Question {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Question")
            .field("asked", &self.asked)
            .field("has_session", &self.session.is_some())
            .field("from_us", &self.from_us)
            .finish()
    }
}

/// What the head of a question at the door says.
#[derive(Clone, PartialEq, Eq)]
pub struct Knocking {
    /// Empty when the head has another form than the door wants. Nobody has looked at it yet.
    pub name: String,
    /// The address of the client, as the server in front has written it.
    pub address: String,
    pub session: Option<String>,
    pub from_us: bool,
}

impl fmt::Debug for Knocking {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Knocking")
            .field("name", &self.name)
            .field("address", &self.address)
            .field("has_session", &self.session.is_some())
            .field("from_us", &self.from_us)
            .finish()
    }
}

/// Our own address. Whoever has one knows that somebody has looked at it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Address(String);

const SCHEME: &str = "https://";

impl Address {
    /// `https://`, the name of a host, and a port only when it is not 443. Nothing stands behind it.
    pub fn new(text: &str) -> Option<Self> {
        let (host, port) = match text.strip_prefix(SCHEME)?.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (&text[SCHEME.len()..], None),
        };
        (is_host(host) && port.is_none_or(is_port)).then(|| Self(text.to_owned()))
    }

    /// All of it, as a browser writes it into the header `Origin`.
    pub fn text(&self) -> &str {
        &self.0
    }

    /// What a browser writes into the header `Host`.
    fn host(&self) -> &str {
        &self.0[SCHEME.len()..]
    }
}

fn is_host(host: &str) -> bool {
    host.len() <= 253 && host.split('.').all(is_part_of_a_host)
}

fn is_part_of_a_host(part: &str) -> bool {
    (1..=63).contains(&part.len())
        && !part.starts_with('-')
        && !part.ends_with('-')
        && part.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn is_port(port: &str) -> bool {
    port.bytes().all(|byte| byte.is_ascii_digit())
        && !port.starts_with('0')
        && port.parse::<u16>().is_ok_and(|number| number != 443)
}

pub fn read(head: &Head, address: &Address) -> Question {
    Question { asked: asked(head), session: session(head.headers), from_us: from_us(head.headers, address) }
}

/// Nothing when it is no question for the door.
pub fn knocking(head: &Head<'_>, address: &Address) -> Option<Knocking> {
    let name = head.target.strip_prefix("/api/door/v1/")?;
    let is_right = head.method == "POST"
        && is_json(head.headers)
        && ["transfer-encoding", "expect"].iter().all(|name| header_value(head.headers, name).0 == 0);
    Some(Knocking {
        name: if is_right { name } else { "" }.to_owned(),
        address: client(head.headers).unwrap_or_else(|| "unknown".to_owned()),
        session: session(head.headers),
        from_us: from_us(head.headers, address) && header_value(head.headers, "origin").0 == 1,
    })
}

fn is_json(headers: &[(&str, &[u8])]) -> bool {
    let (count, value) = header_value(headers, "content-type");
    let kind = value.and_then(|value| value.split(|byte| *byte == b';').next()).unwrap_or_default();
    count == 1 && kind.trim_ascii().eq_ignore_ascii_case(b"application/json")
}

fn client(headers: &[(&str, &[u8])]) -> Option<String> {
    let (1, Some(value)) = header_value(headers, "cave-address") else { return None };
    let text = str::from_utf8(value).ok()?;
    Some(one_name(text.parse::<IpAddr>().ok()?).to_string())
}

/// One device has one name: an IPv4 address as its four numbers, any other IPv6 address only its first 64 bits.
fn one_name(address: IpAddr) -> IpAddr {
    let canonical = address.to_canonical();
    let IpAddr::V6(six) = canonical else { return canonical };
    let [one, two, three, four, _, _, _, _] = six.segments();
    IpAddr::V6(Ipv6Addr::new(one, two, three, four, 0, 0, 0, 0))
}

fn asked(head: &Head<'_>) -> Option<Asked> {
    if head.method != "GET" || brings_something(head.headers) {
        return None;
    }
    if head.target == "/api/home/v2/changes" {
        return Some(Asked::Line);
    }
    if let Some(rest) = head.target.strip_prefix("/api/home/v2/values?ask=") {
        return values_asked(rest);
    }
    let ask = head.target.strip_prefix("/api/home/v2/names?ask=")?;
    if crate::says::is_word(ask) { Some(Asked::Names { ask: ask.to_owned() }) } else { None }
}

fn values_asked(text: &str) -> Option<Asked> {
    if let Some((ask, room)) = text.split_once("&room=") {
        if crate::says::is_word(ask) && crate::home::is_id(room) {
            return Some(Asked::Values { ask: ask.to_owned(), room: Some(room.to_owned()) });
        }
        return None;
    }
    if !crate::says::is_word(text) {
        return None;
    }
    Some(Asked::Values { ask: text.to_owned(), room: None })
}

fn brings_something(headers: &[(&str, &[u8])]) -> bool {
    if headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("transfer-encoding") || name.eq_ignore_ascii_case("expect"))
    {
        return true;
    }
    let (count, value) = header_value(headers, "content-length");
    count > 1 || (count == 1 && value != Some(ZERO))
}

fn session(headers: &[(&str, &[u8])]) -> Option<String> {
    let (count, value) = header_value(headers, "cookie");
    if count != 1 {
        return None;
    }
    cookie_session(value?)
}

fn cookie_session(bytes: &[u8]) -> Option<String> {
    let mut session = None;
    for pair in bytes.split(|byte| *byte == b';') {
        let pair = trim_spaces(pair);
        let mut halves = pair.splitn(2, |byte| *byte == b'=');
        let name = halves.next()?;
        let Some(word) = halves.next() else {
            continue;
        };
        if name != COOKIE_NAME {
            continue;
        }
        if session.is_some() {
            return None;
        }
        session = Some(std::str::from_utf8(word).ok().filter(|word| is_word(word))?);
    }
    session.map(str::to_owned)
}

fn trim_spaces(mut bytes: &[u8]) -> &[u8] {
    while let Some((first, rest)) = bytes.split_first() {
        if *first != b' ' {
            break;
        }
        bytes = rest;
    }
    while let Some((last, rest)) = bytes.split_last() {
        if *last != b' ' {
            break;
        }
        bytes = rest;
    }
    bytes
}

/// How often a header stands there, and the value that stands there last.
pub(crate) fn header_value<'a>(headers: &[(&str, &'a [u8])], name: &str) -> (usize, Option<&'a [u8]>) {
    let mut count = 0;
    let mut found = None;
    for (candidate, value) in headers {
        if candidate.eq_ignore_ascii_case(name) {
            count += 1;
            found = Some(*value);
        }
    }
    (count, found)
}

fn from_us(headers: &[(&str, &[u8])], address: &Address) -> bool {
    let (host_count, host) = header_value(headers, "host");
    let (origin_count, origin) = header_value(headers, "origin");
    let (site_count, site) = header_value(headers, "sec-fetch-site");
    host_count == 1
        && host == Some(address.host().as_bytes())
        && optional_header(origin_count, origin, address.0.as_bytes())
        && optional_header(site_count, site, SAME_ORIGIN)
        && (origin_count > 0 || site_count > 0)
}

fn optional_header(count: usize, value: Option<&[u8]>, expected: &[u8]) -> bool {
    count <= 1 && (count == 0 || value == Some(expected))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: &str = "https://example.test:8443";
    const AUTHORITY: &str = "example.test:8443";
    const BAD: &[u8] = b"\xff";
    const WORD: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ";

    fn with_headers(headers: &[(&str, &[u8])]) -> Question {
        let head = Head { method: "GET", target: "/api/home/v2/changes", headers };
        read(&head, &Address::new(ADDRESS).expect("the address is right"))
    }

    fn at_the_door(headers: &[(&str, &[u8])]) -> Knocking {
        let head = Head { method: "POST", target: "/api/door/v1/ping", headers };
        knocking(&head, &Address::new(ADDRESS).expect("the address is right")).expect("the door answers")
    }

    #[test]
    fn one_device_has_one_name() {
        let table = [
            ("127.0.0.1", "127.0.0.1"),
            ("192.168.0.1", "192.168.0.1"),
            ("::ffff:192.168.0.1", "192.168.0.1"),
            ("::FFFF:10.0.0.1", "10.0.0.1"),
            ("::", "::"),
            ("2001:db8:1:2::", "2001:db8:1:2::"),
            ("2001:db8:1:2:3:4:5:6", "2001:db8:1:2::"),
            ("2001:DB8:1:2::9", "2001:db8:1:2::"),
            ("64:ff9b::192.0.2.1", "64:ff9b::"),
            ("fe80::a:b:c:d", "fe80::"),
        ];
        for (given, expected) in table {
            assert_eq!(at_the_door(&[("Cave-Address", given.as_bytes())]).address, expected, "for {given}");
        }
    }

    #[test]
    fn without_a_right_address_it_is_unknown() {
        let table: [&[(&str, &[u8])]; 9] = [
            &[],
            &[("Cave-Address", b"")],
            &[("Cave-Address", BAD)],
            &[("Cave-Address", b" house.example ")],
            &[("Cave-Address", b"192.168.0.256")],
            &[("Cave-Address", b"127.0.0.1:8080")],
            &[("Cave-Address", b"2001:db8:::1")],
            &[("Cave-Address", b"2001:db8::1"), ("cave-address", b"2001:db8::2")],
            &[("X-Forwarded-For", b"127.0.0.1")],
        ];
        for headers in table {
            assert_eq!(at_the_door(headers).address, "unknown");
        }
    }

    #[test]
    fn debug_hides_the_session_word() {
        let question = Question { asked: None, session: Some(WORD.to_owned()), from_us: false };
        let shown = format!("{question:?}");
        assert!(shown.contains("has_session: true"));
        assert!(!shown.contains(WORD));
    }

    #[test]
    fn non_utf8_header_values_are_safe() {
        for name in ["Transfer-Encoding", "Expect", "Content-Length"] {
            assert_eq!(with_headers(&[(name, BAD)]).asked, None);
        }
        assert!(with_headers(&[("Cookie", BAD)]).session.is_none());
        assert!(!with_headers(&[("Host", BAD), ("Origin", ADDRESS.as_bytes())]).from_us);
        assert!(!with_headers(&[("Host", AUTHORITY.as_bytes()), ("Origin", BAD)]).from_us);
        assert!(!with_headers(&[("Host", AUTHORITY.as_bytes()), ("Sec-Fetch-Site", BAD)]).from_us);
    }

    #[test]
    fn empty_head_is_safe() {
        let head = Head { method: "", target: "", headers: &[] };
        let question = read(&head, &Address::new(ADDRESS).expect("the address is right"));
        assert!(question.asked.is_none());
        assert!(question.session.is_none());
        assert!(!question.from_us);
    }
}
