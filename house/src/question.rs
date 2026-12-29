use std::fmt;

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

    /// The whole address, as a browser writes it into the header `Origin`.
    pub fn text(&self) -> &str {
        &self.0
    }

    /// Its host without the port. A passkey belongs to this name.
    pub fn name(&self) -> &str {
        self.host().split_once(':').map_or(self.host(), |(name, _)| name)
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

/// The word of the one session that these headers name.
pub(crate) fn session(headers: &[(&str, &[u8])]) -> Option<String> {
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
        if session.is_some() || !is_session_word(word) {
            return None;
        }
        session = Some(word);
    }
    let word = session?;
    std::str::from_utf8(word).ok().map(str::to_owned)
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

fn is_session_word(word: &[u8]) -> bool {
    word.len() == 43 && word.iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-' || *byte == b'_')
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

/// Whether a question comes from our own page or app.
pub(crate) fn from_us(headers: &[(&str, &[u8])], address: &Address) -> bool {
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

    #[test]
    fn an_address_gives_its_text_and_its_name_without_the_port() {
        for (text, name) in
            [("https://home.example.com", "home.example.com"), ("https://home.example.com:8443", "home.example.com")]
        {
            let address = Address::new(text).unwrap();
            assert_eq!((address.text(), address.name()), (text, name));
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
