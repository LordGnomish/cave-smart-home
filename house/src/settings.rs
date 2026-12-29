//! What the owner has written down for the program, read from one text that somebody else has fetched.

use crate::question::Address;
use decisions::json::{self, Kind, Reason, Value};
use std::fmt;
use std::path::{Path, PathBuf};

/// One object and nothing inside of it.
const LIMITS: json::Limits = json::Limits { bytes: 8192, deep: 1, values: 16, in_a_list: 16, keys: 8, in_a_text: 4096 };

// Each sentence begins with the place, and none of them holds anything that the owner has written: an address or a way
// says something about his home, and others read a log.
const NO_JSON: &str = "settings: the text is no right JSON.";
const TOO_MUCH: &str = "settings: the text is more than the house reads.";
const KEY_TWICE: &str = "settings: a key stands twice in the text.";
const SHAPE: &str = "settings: the text has to be one object with address, port, book and home, and nothing else.";
const ADDRESS: &str =
    "address: there has to be one with https and a name in small letters, and with nothing behind it.";
const PORT: &str = "port: there has to be a whole number from 1024 to 65535, written with digits only.";
const BOOK: &str = "book: there has to be the whole way to a file, which does not end with .lock or .new.";
const HOME: &str = "home: this home cannot be run yet.";

/// The home that the program shows. Today that can only be the invented one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    Invented,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Settings {
    address: Address,
    port: u16,
    book: PathBuf,
    home: Which,
}

/// Without the address and the way to the book, because they say something about the home.
impl fmt::Debug for Settings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Settings").field("port", &self.port).field("home", &self.home).finish_non_exhaustive()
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
        let book = root.key("book").and_then(book_of).ok_or(BOOK)?;
        let home = root.key("home").and_then(home_of).ok_or(HOME)?;
        if root.inside.len() != 4 {
            return Err(SHAPE.to_owned());
        }
        Ok(Settings { address, port, book, home })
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

    pub fn home(&self) -> Which {
        self.home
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

fn book_of(value: Value<'_>) -> Option<PathBuf> {
    let way = value.text().filter(|way| !way.chars().any(char::is_control))?;
    let mut parts = way.strip_prefix('/')?.split('/');
    let are_plain = parts.clone().all(|part| !part.is_empty() && part != "." && part != "..");
    let last = parts.next_back()?;
    // The files beside the book are called like that.
    (are_plain && !last.ends_with(".lock") && !last.ends_with(".new")).then(|| PathBuf::from(way))
}

fn home_of(value: Value<'_>) -> Option<Which> {
    (value.text() == Some("invented")).then_some(Which::Invented)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str =
        r#"{"address": "https://home.example.com", "port": 8080, "book": "/srv/house/book.json", "home": "invented"}"#;

    fn refusal(text: &str) -> String {
        Settings::read(text).expect_err(text)
    }

    #[test]
    fn each_reason_of_the_reader_has_its_sentence() {
        assert_eq!(refusal("{"), NO_JSON);
        assert_eq!(refusal(&"a".repeat(9000)), TOO_MUCH);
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
    fn a_port_is_a_whole_number_written_with_digits() {
        for (written, port) in [("8080", 8080), ("1024", 1024), ("65535", 65535)] {
            assert_eq!(Settings::read(&GOOD.replace("8080", written)).unwrap().port(), port, "{written}");
        }
        for written in ["8080.0", "8.08e3", "-8080", "\"8080\"", "1023", "65536"] {
            assert_eq!(refusal(&GOOD.replace("8080", written)), PORT, "{written}");
        }
        assert_eq!(refusal(&GOOD.replace("8080", "08080")), NO_JSON, "a 0 in front is no JSON");
    }
}
