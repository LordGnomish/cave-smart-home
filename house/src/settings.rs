//! What the owner has written down for the program, read from one text that somebody else has fetched.

use crate::home::is_id;
use crate::question::Address;
use decisions::json::{self, Kind, Reason, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::{fmt, iter};

/// More bytes than this are no settings.
pub const MOST_BYTES: usize = 32_768;
/// 16 readers with 256 things in all, because no home has more. One thing and one field more fit in, so that the sentence can
/// say what is wrong.
const LIMITS: json::Limits =
    json::Limits { bytes: MOST_BYTES, deep: 4, values: 315, in_a_list: 257, keys: 9, in_a_text: 4096 };

// Each sentence begins with the place, and none of them holds anything that the owner has written: an address or a way
// says something about his home, and others read a log.
const NO_JSON: &str = "settings: the text is no right JSON.";
const TOO_MUCH: &str = "settings: the text is more than the house reads.";
const KEY_TWICE: &str = "settings: a key stands twice in the text.";
const SHAPE: &str = "settings: the text has to be one object with address, port, book, last_book, machine and home, with \
    socket and readers only when the home is a file, and with nothing else.";
const ADDRESS: &str =
    "address: there has to be one with https and a name in small letters, and with nothing behind it.";
const PORT: &str = "port: there has to be a whole number from 1024 to 65535, written with digits only.";
const BOOK: &str = "book: there has to be the whole way to a file, which does not end with .lock or .new.";
const LAST_BOOK: &str =
    "last_book: there has to be the whole way to another file than the book, which does not end with .lock or .new.";
const MACHINE: &str = "machine: there has to be the whole way to a socket that nothing else here names, with 107 bytes at \
    most, which does not end with .lock or .new.";
const HOME: &str =
    "home: there has to be the word invented, or the whole way to a file that does not end with .lock or .new.";
const SOCKET: &str = "socket: there has to be the whole way to a socket beside the file of a home, with 107 bytes at most, \
    which does not end with .lock or .new.";
const READERS: &str = "readers: there has to be a list of 1 to 16 readers beside the file of a home.";
const READER: &str = "there has to be an object with user, a whole number from 1 to 4294967294 other than 65534, with \
    digits only, and with things, a list of 1 to 256 ids, and with nothing else.";
const TWICE: &str = "its user or one of its things stands there twice.";

/// The home that the program shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which<'a> {
    Invented,
    Real(&'a Real),
}

/// A home that is there.
#[derive(Clone, PartialEq, Eq)]
pub struct Real {
    /// The way to the file that describes it.
    pub file: PathBuf,
    /// Where its readers say what they have heard.
    pub socket: PathBuf,
    pub readers: Vec<Reader>,
}

/// A program that asks one kind of device. It has a user of its own, and no other reader speaks about its things.
#[derive(Clone, PartialEq, Eq)]
pub struct Reader {
    pub user: u32,
    pub things: Vec<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Settings {
    address: Address,
    port: u16,
    book: PathBuf,
    last_book: PathBuf,
    machine: PathBuf,
    /// Nothing for the invented one.
    real: Option<Real>,
}

/// Its ways and its things say something about the home.
impl fmt::Debug for Real {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("..")
    }
}

/// Without the address and the way to the book, because they say something about the home.
impl fmt::Debug for Settings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Settings").field("port", &self.port).field("home", &self.home()).finish_non_exhaustive()
    }
}

impl Settings {
    /// Reads the whole text, or says in one sentence what is wrong and where.
    pub fn read(text: &str) -> Result<Settings, String> {
        let document = json::read(text.as_bytes(), LIMITS).map_err(reader_sentence)?;
        let root = json::first(&document).map(|(root, _)| root).filter(|root| matches!(root.entry.kind, Kind::Object));
        let root = root.ok_or(SHAPE)?;
        let address = root.key("address").and_then(Value::text).and_then(Address::new).ok_or(ADDRESS)?;
        let port = root.key("port").and_then(port_of).ok_or(PORT)?;
        let book = root.key("book").and_then(way_of).ok_or(BOOK)?;
        let last_book = root.key("last_book").and_then(way_of).ok_or(LAST_BOOK)?;
        let is_invented = root.key("home").and_then(Value::text) == Some("invented");
        let real = if is_invented { None } else { Some(real_of(root)?) };
        let machine = root.key("machine").and_then(socket_of).ok_or(MACHINE)?;
        if inside(root).count() != if is_invented { 6 } else { 8 } {
            return Err(SHAPE.to_owned());
        }
        let of_the_home = real.iter().flat_map(|real| [(&real.file, HOME), (&real.socket, SOCKET)]);
        let ways = [(&book, BOOK), (&last_book, LAST_BOOK)].into_iter().chain(of_the_home).chain([(&machine, MACHINE)]);
        let mut known = HashSet::new();
        if let Some((_, sentence)) = ways.into_iter().find(|(way, _)| !known.insert(*way)) {
            return Err(sentence.to_owned());
        }
        Ok(Settings { address, port, book, last_book, machine, real })
    }

    /// Our own address, as a browser sees it.
    pub fn address(&self) -> &Address {
        &self.address
    }

    /// Where the program listens on its own machine.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The way to the file of the book.
    pub fn book(&self) -> &Path {
        &self.book
    }

    /// The way to the second file, which says which book is the last one.
    pub fn last_book(&self) -> &Path {
        &self.last_book
    }

    /// The way to the socket for the commands of the owner at the machine itself.
    pub fn machine(&self) -> &Path {
        &self.machine
    }

    pub fn home(&self) -> Which<'_> {
        self.real.as_ref().map_or(Which::Invented, Which::Real)
    }
}

fn reader_sentence(reason: Reason) -> &'static str {
    match reason {
        Reason::NoJson => NO_JSON,
        Reason::TooMuch => TOO_MUCH,
        Reason::KeyTwice => KEY_TWICE,
    }
}

/// 8080.0 and 8.08e3 are numbers of JSON too, but nobody writes a port like that, and they are no u16 as they stand there.
fn port_of(value: Value<'_>) -> Option<u16> {
    value.number()?.parse().ok().filter(|port| *port >= 1024)
}

fn way_of(value: Value<'_>) -> Option<PathBuf> {
    let way = value.text().filter(|way| !way.chars().any(char::is_control))?;
    let mut parts = way.strip_prefix('/')?.split('/');
    let are_plain = parts.clone().all(|part| !part.is_empty() && part != "." && part != "..");
    let last = parts.next_back()?;
    // The files beside the book are called like that.
    (are_plain && !last.ends_with(".lock") && !last.ends_with(".new")).then(|| PathBuf::from(way))
}

/// The kernel takes no longer way to a socket.
fn socket_of(value: Value<'_>) -> Option<PathBuf> {
    way_of(value).filter(|way| way.as_os_str().len() <= 107)
}

fn real_of(root: Value<'_>) -> Result<Real, String> {
    let file = root.key("home").and_then(way_of).ok_or(HOME)?;
    let socket = root.key("socket").and_then(socket_of).ok_or(SOCKET)?;
    let list = root.key("readers").filter(|value| matches!(value.entry.kind, Kind::List)).ok_or(READERS)?;
    let (mut readers, mut users, mut things) = (Vec::new(), HashSet::new(), HashSet::new());
    for (place, value) in inside(list).enumerate() {
        let reader = reader_of(value).ok_or_else(|| format!("readers[{place}]: {READER}"))?;
        if !users.insert(reader.user) || !reader.things.iter().all(|thing| things.insert(thing.clone())) {
            return Err(format!("readers[{place}]: {TWICE}"));
        }
        readers.push(reader);
    }
    if (1..=16).contains(&readers.len()) { Ok(Real { file, socket, readers }) } else { Err(READERS.to_owned()) }
}

/// Root is no reader, and the kernel gives 65534 and 4294967295 to nobody.
fn reader_of(value: Value<'_>) -> Option<Reader> {
    let user = value.key("user")?.number()?.parse().ok().filter(|user| is_known(*user))?;
    let list = value.key("things").filter(|value| matches!(value.entry.kind, Kind::List))?;
    let id_of = |value: Value<'_>| value.text().filter(|text| is_id(text)).map(str::to_owned);
    let things = inside(list).map(id_of).collect::<Option<Vec<_>>>()?;
    ((1..=256).contains(&things.len()) && inside(value).count() == 2).then_some(Reader { user, things })
}

/// A user is known, or he is nobody: 0, 65534 and 4294967295 are refused, as the kernel says that it does not know them.
fn is_known(user: u32) -> bool {
    (1..u32::MAX).contains(&user) && user != 65534
}

/// What stands beside each other inside of an object or a list.
fn inside(value: Value<'_>) -> impl Iterator<Item = Value<'_>> {
    let mut rest = value.inside;
    iter::from_fn(move || {
        let (first, after) = json::first(rest)?;
        rest = after;
        Some(first)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"address": "https://home.example.com", "port": 8080, "book": "/srv/house/book.json",
        "last_book": "/srv/last/last.json", "machine": "/run/house-machine/machine", "home": "invented"}"#;

    fn refusal(text: &str) -> String {
        Settings::read(text).expect_err(text)
    }

    #[test]
    fn each_reason_of_the_reader_has_its_sentence() {
        assert_eq!(refusal("{"), NO_JSON);
        assert_eq!(refusal(&"a".repeat(MOST_BYTES + 1)), TOO_MUCH);
        assert_eq!(refusal(r#"{"port": 1024, "port": 1024}"#), KEY_TWICE);
    }

    #[test]
    fn each_field_has_its_sentence_and_nothing_of_the_owner_is_in_it() {
        for (right, wrong, sentence, private) in [
            ("https://home.example.com", "https://my home", ADDRESS, "my home"),
            ("8080", "80", PORT, "80"),
            ("/srv/house/book.json", "/srv/house//book.json", BOOK, "srv"),
            ("invented", "castle", HOME, "castle"),
        ] {
            let said = refusal(&GOOD.replace(right, wrong));
            assert_eq!(said, sentence, "{wrong}");
            assert!(!said.contains(private), "{said}");
        }
    }

    #[test]
    fn a_real_home_is_read_and_nothing_of_it_is_printed() {
        let more = r#""home": "/srv/house/home.json", "socket": "/run/house/readers", "readers": [{"user": 7, "things": ["a"]}]"#;
        let settings = Settings::read(&GOOD.replace(r#""home": "invented""#, more)).unwrap();
        let readers = vec![Reader { user: 7, things: vec!["a".to_owned()] }];
        let real = Real { file: "/srv/house/home.json".into(), socket: "/run/house/readers".into(), readers };
        assert!(settings.home() == Which::Real(&real));
        assert_eq!(format!("{settings:?}"), "Settings { port: 8080, home: Real(..), .. }");
    }

    #[test]
    fn a_port_is_a_whole_number_written_with_digits() {
        for (written, port) in [("8080", 8080), ("1024", 1024), ("65535", 65535)] {
            assert_eq!(Settings::read(&GOOD.replace("8080", written)).unwrap().port(), port, "{written}");
        }
        for written in ["8080.0", "8.08e3", "-8080", "\"8080\"", "1023", "65536"] {
            assert_eq!(refusal(&GOOD.replace("8080", written)), PORT, "{written}");
        }
        assert_eq!(refusal(&GOOD.replace("8080", "08080")), NO_JSON, "a 0 in front is no JSON");
    }

    #[test]
    fn a_user_is_known_or_he_is_nobody() {
        let with_reader = |user: &str| {
            let more = format!(
                r#""home": "/srv/house/home.json", "socket": "/run/house/readers", "readers": [{{"user": {user}, "things": ["a"]}}]"#
            );
            GOOD.replace(r#""home": "invented""#, &more)
        };
        // 0, 65534 and 4294967295 are refused with the same sentence.
        let refused = ["0", "65534", "4294967295"].map(|user| refusal(&with_reader(user)));
        assert!(refused.iter().all(|said| said.starts_with("readers[0]: ")), "{refused:?}");
        assert!(refused.windows(2).all(|two| two[0] == two[1]), "the same sentence: {refused:?}");
        for user in ["1", "65533", "4294967294"] {
            assert!(Settings::read(&with_reader(user)).is_ok(), "{user}");
        }
    }
}
