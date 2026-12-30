// SPDX-License-Identifier: Apache-2.0
//! What of the lamps of a bridge goes to the house: one word for each thing of the list of the owner.

use crate::files::{self, OpenError};
use decisions::hue::{Home, Kind, Power};
use decisions::json;
use std::{fmt, io, io::Read, path::Path};

/// What the reader of JSON takes of the list of the owner.
const LIMITS: json::Limits =
    json::Limits { bytes: 65_536, deep: 4, values: 2_048, in_a_list: 256, keys: 8, in_a_text: 128 };

/// How long a report holds.
const HOLDS: u32 = 90;

/// The line that the reader sends when it has nothing else to say.
pub const HERE: &str = "{\"word\":\"here\"}\n";

const SAFE_FILE: &str =
    "things: it has to be an ordinary file of ours or root's that nobody else can write";

/// One word for one thing of the home.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Word {
    Report { thing: String, at: u64, holds: u32, on: bool, brightness: Option<u16> },
    Doubt { thing: String, at: u64, why: Why },
}

/// Why a thing has no report.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    Silent,
    Unfit,
}

/// The list of the owner: which lamp at the bridge is which thing of the home.
pub struct Things {
    lines: Vec<Line>,
}

/// One line of the list of the owner.
struct Line {
    thing: String,
    lamp: String,
}

impl fmt::Debug for Things {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.lines.len())
    }
}

impl Things {
    /// Opens the list with the rule for the files of the bridge, and then reads it.
    pub fn read_path(path: &Path) -> Result<Things, String> {
        let refused = |error: io::Error| format!("things: {}", error.kind());
        let file = match files::open(path, 0, 0o022) {
            Ok(file) => file,
            Err(OpenError::Io(error)) => return Err(refused(error)),
            Err(OpenError::NotSafe) => return Err(SAFE_FILE.to_owned()),
        };
        // The list may have 65536 bytes. One more is enough to see that it is too long.
        let text = io::read_to_string(file.take(65_537)).map_err(refused)?;
        Things::read(&text)
    }

    /// Reads the list of the owner: one object with the field `things`, a list of entries.
    pub fn read(text: &str) -> Result<Things, String> {
        let document = json::read(text.as_bytes(), LIMITS).map_err(no_document)?;
        let Some((whole, _)) = json::first(&document) else {
            return Err(no_document(json::Reason::NoJson));
        };
        let right = matches!(whole.entry.kind, json::Kind::Object) && children(whole.inside) == 1;
        if !right {
            return Err(no_things_field());
        }
        let things = whole.key("things").ok_or_else(no_things_field)?;
        if !matches!(things.entry.kind, json::Kind::List) || things.inside.is_empty() {
            return Err(String::from("things: the field things is no list of 1 to 256 entries"));
        }
        let mut lines: Vec<Line> = Vec::new();
        let mut rest = things.inside;
        while let Some((entry, after)) = json::first(rest) {
            let place = lines.len();
            let (thing, lamp) = read_entry(entry, place)?;
            for line in &lines {
                if line.thing == thing || line.lamp == lamp {
                    return Err(format!("things[{place}]: a thing or a lamp stands there twice"));
                }
            }
            lines.push(Line { thing, lamp });
            rest = after;
        }
        Ok(Things { lines })
    }

    /// One word for each thing, in the order of the list; `at` is the moment of the question to the bridge.
    pub fn says(&self, home: &Home, at: u64) -> Vec<Word> {
        self.lines.iter().map(|line| line.word(home, at)).collect()
    }

    /// How many things no lamp at the bridge has, 0 when it has said nothing about its lamps.
    pub fn not_there(&self, home: &Home) -> usize {
        let lamps = match &home.lamps {
            Some(lamps) => lamps,
            None => return 0,
        };
        self.lines.iter().filter(|line| !lamps.iter().any(|lamp| lamp.number == line.lamp)).count()
    }
}

impl Line {
    fn word(&self, home: &Home, at: u64) -> Word {
        let found = match &home.lamps {
            None => None,
            Some(lamps) => lamps.iter().find(|lamp| lamp.number == self.lamp),
        };
        let doubt = |why| Word::Doubt { thing: self.thing.clone(), at, why };
        match found {
            None => doubt(Why::Silent),
            Some(lamp) if lamp.kind == Kind::Plug => doubt(Why::Unfit),
            // As long as nobody knows its kind it may be a plug, so it is not told as a lamp.
            Some(lamp) if lamp.kind != Kind::SurelyALamp || lamp.power == Power::Unknown => {
                doubt(Why::Silent)
            }
            Some(lamp) => Word::Report {
                thing: self.thing.clone(),
                at,
                holds: HOLDS,
                on: lamp.power == Power::On,
                brightness: lamp.brightness,
            },
        }
    }
}

impl Word {
    /// The word as one line of JSON for the house, with one \n behind it and no white space.
    pub fn line(&self) -> String {
        // Whatever stands in the name of a thing, it stays one text in one line.
        let text = |thing: &str| serde_json::Value::from(thing);
        match self {
            Word::Report { thing, at, holds, on, brightness } => {
                let (thing, brightness) =
                    (text(thing), brightness.map_or("null".into(), |it| it.to_string()));
                format!(
                    r#"{{"word":"report","thing":{thing},"at":{at},"holds":{holds},"on":{on},"brightness":{brightness}}}"#
                ) + "\n"
            }
            Word::Doubt { thing, at, why } => {
                let (thing, why) =
                    (text(thing), if *why == Why::Silent { "silent" } else { "unfit" });
                format!(r#"{{"word":"doubt","thing":{thing},"at":{at},"why":"{why}"}}"#) + "\n"
            }
        }
    }
}

/// The sentence when the reader of JSON gives no document.
fn no_document(reason: json::Reason) -> String {
    let why = match reason {
        json::Reason::NoJson => "it is no right JSON",
        json::Reason::TooMuch => "it is more than this reader takes",
        json::Reason::KeyTwice => "a key stands twice",
    };
    format!("things: {why}")
}

fn no_things_field() -> String {
    String::from("things: it is no object with only the field things")
}

/// One entry of the list: an object with exactly the fields `thing` and `lamp`, both right.
fn read_entry(entry: json::Value<'_>, place: usize) -> Result<(String, String), String> {
    let at = format!("things[{place}]");
    if !matches!(entry.entry.kind, json::Kind::Object) || children(entry.inside) != 2 {
        return Err(format!("{at}: it is no object with only the fields thing and lamp"));
    }
    let thing = entry.key("thing").and_then(json::Value::text);
    let lamp = entry.key("lamp").and_then(json::Value::text);
    let Some(id) = thing.filter(|id| is_thing_id(id)) else {
        return Err(format!("{at}: thing is no id of the contract"));
    };
    let Some(num) = lamp.filter(|n| is_lamp_number(n)) else {
        return Err(format!("{at}: lamp is no number of a lamp at the bridge"));
    };
    Ok((String::from(id), String::from(num)))
}

fn children(inside: &[json::Entry]) -> usize {
    let mut count = 0;
    let mut rest = inside;
    while let Some((_, after)) = json::first(rest) {
        count += 1;
        rest = after;
    }
    count
}

fn is_thing_id(id: &str) -> bool {
    let long_enough = (1..=64).contains(&id.len());
    long_enough && id.chars().all(is_sign) && id.chars().next().is_some_and(is_first)
}

fn is_sign(sign: char) -> bool {
    matches!(sign, 'a'..='z' | '0'..='9' | '.' | '_' | '-')
}

fn is_first(sign: char) -> bool {
    matches!(sign, 'a'..='z' | '0'..='9')
}

fn is_lamp_number(number: &str) -> bool {
    number.len() == 36 && number.bytes().enumerate().all(right_sign)
}

fn right_sign((place, sign): (usize, u8)) -> bool {
    if matches!(place, 8 | 13 | 18 | 23) {
        sign == b'-'
    } else {
        matches!(sign, b'0'..=b'9' | b'a'..=b'f')
    }
}

#[cfg(test)]
mod tests {
    use super::{SAFE_FILE, Things, Why, Word};

    use decisions::hue::{Four, Home, Kind, Lamp, Power};
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;
    use std::time::{Duration, Instant};
    use std::{env, fs, process};

    fn number(place: usize) -> String {
        format!("{place:08x}-0000-4000-8000-{place:012x}")
    }

    fn lamp(place: usize) -> Lamp {
        Lamp {
            number: number(place),
            device: String::from("device-1"),
            room: None,
            name: None,
            kind: Kind::SurelyALamp,
            dimmable: true,
            lowest: None,
            power: if place % 2 == 0 { Power::On } else { Power::Off },
            brightness: Some(place as u16),
        }
    }

    fn home() -> Home {
        let lamps: Vec<Lamp> = (0..256).rev().map(lamp).collect();
        Home {
            missing: Four { light: false, device: false, room: false, zigbee_connectivity: false },
            lamps: Some(lamps),
            left_out: 0,
            more_than_the_screens_take: false,
        }
    }

    fn list(places: usize) -> String {
        let entries: Vec<String> = (0..places)
            .map(|place| format!("{{\"thing\":\"t{place}\",\"lamp\":\"{}\"}}", number(place)))
            .collect();
        format!("{{\"things\":[{}]}}", entries.join(","))
    }

    fn temporary(name: &str) -> PathBuf {
        env::temp_dir().join(format!("hue-reader-things-{}-{name}", process::id()))
    }

    fn file(name: &str, mode: u32) -> PathBuf {
        let path = temporary(name);
        let _ = fs::remove_file(&path);
        fs::write(&path, list(1)).unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_mode(mode);
        fs::set_permissions(&path, permissions).unwrap();
        path
    }

    #[test]
    fn a_list_that_others_can_write_is_refused() {
        let path = file("writable", 0o622);
        assert_eq!(Things::read_path(&path).unwrap_err(), SAFE_FILE);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_list_that_is_a_link_is_refused() {
        let target = file("link-target", 0o600);
        let link = temporary("link");
        let _ = fs::remove_file(&link);
        symlink(&target, &link).unwrap();
        assert_eq!(Things::read_path(&link).unwrap_err(), SAFE_FILE);
        fs::remove_file(link).unwrap();
        fs::remove_file(target).unwrap();
    }

    #[test]
    fn debug_says_only_a_number() {
        let things = Things::read(&list(2)).unwrap();
        assert_eq!(format!("{things:?}"), "2");
    }

    #[test]
    fn whatever_stands_in_a_name_is_one_text_in_one_line() {
        let thing = String::from("a\"},{\n\\ \u{0} é");
        let words = [
            Word::Report {
                thing: thing.clone(),
                at: u64::MAX,
                holds: u32::MAX,
                on: true,
                brightness: Some(u16::MAX),
            },
            Word::Doubt { thing: thing.clone(), at: 0, why: Why::Unfit },
        ];
        for line in words.map(|word| word.line()) {
            assert_eq!(line.find('\n'), Some(line.len() - 1), "{line:?}");
            let read: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert_eq!(read["thing"], thing.as_str(), "{line:?}");
        }
    }

    #[test]
    fn read_says_no_right_json() {
        assert_eq!(Things::read("{\"things\": [").unwrap_err(), "things: it is no right JSON");
    }

    #[test]
    fn read_says_more_than_the_reader_takes() {
        let text = format!("{{\"things\":[{}]}}", vec!["{}"; 257].join(","));
        assert_eq!(Things::read(&text).unwrap_err(), "things: it is more than this reader takes");
    }

    #[test]
    fn read_says_a_key_stands_twice() {
        let answer = Things::read("{\"things\":1,\"things\":2}");
        assert_eq!(answer.unwrap_err(), "things: a key stands twice");
    }

    #[test]
    fn words_of_256_things_come_in_the_order_of_the_list() {
        let things = Things::read(&list(256)).unwrap();
        let start = Instant::now();
        let words = things.says(&home(), 1_200);
        assert!(start.elapsed() < Duration::from_secs(1) && words.len() == 256);
        for (place, word) in words.iter().enumerate() {
            let (thing, brightness) = match word {
                Word::Report { thing, brightness, .. } => (thing, brightness),
                _ => panic!("a doubt"),
            };
            assert_eq!(thing, &format!("t{place}"));
            assert_eq!(*brightness, Some(place as u16));
        }
    }
}
