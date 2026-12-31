//! Whether the house is well, and not only alive: what was so at one moment, and the one line that says it. For this nobody
//! asks a reader. The house remembers here what it has last seen of each one.

use crate::heard::Moment;
use serde::Deserialize;
use serde_json::Value;
use std::fmt::Display;

/// One reader, as the house knows it at one moment.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub struct Reader {
    pub user: u32,
    /// A connection of this reader is open, and the house has not ended it.
    pub here: bool,
    /// So many whole seconds ago the last right word about one of its things came.
    pub heard: Option<u64>,
}

/// What was so at one moment.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
pub struct Well {
    pub clock: bool,
    pub disk: bool,
    pub readers: Vec<Reader>,
}

impl Well {
    pub fn is_well(&self) -> bool {
        self.clock && self.disk && self.readers.iter().all(|reader| reader.here && reader.heard.is_some())
    }

    /// One line of JSON, without its end. `settings` is the mark of the settings that the program runs with.
    pub fn line(&self, version: &str, settings: Option<&str>) -> String {
        let reader =
            |one: &Reader| format!(r#"{{"user":{},"here":{},"heard":{}}}"#, one.user, one.here, or_null(one.heard));
        let readers: Vec<String> = self.readers.iter().map(reader).collect();
        let (settings, readers) = (or_null(settings.map(|mark| format!("\"{mark}\""))), readers.join(","));
        format!(
            r#"{{"version":"{version}","settings":{settings},"clock":{},"disk":{},"readers":[{readers}]}}"#,
            self.clock, self.disk
        )
    }

    /// What such a line says. A text that the house would write in another way is no such line.
    pub fn read(line: &str) -> Option<Well> {
        let all: Value = serde_json::from_str(line).ok()?;
        let well = Well::deserialize(&all).ok()?;
        (well.line(all.get("version")?.as_str()?, all.get("settings")?.as_str()) == line).then_some(well)
    }
}

fn or_null(value: Option<impl Display>) -> String {
    value.map_or_else(|| "null".to_owned(), |value| value.to_string())
}

/// What this program calls itself. `built` is what stood in the environment when it was built.
pub fn version(built: Option<&'static str>) -> &'static str {
    let is_right = |sign: u8| sign.is_ascii_alphanumeric() || matches!(sign, b'.' | b'-');
    built.filter(|text| (1..=64).contains(&text.len()) && text.bytes().all(is_right)).unwrap_or("unknown")
}

/// Which readers there are, and what the house has last seen of each one.
#[derive(Debug)]
pub struct Watched(Vec<Seen>);

#[derive(Debug)]
struct Seen {
    user: u32,
    here: bool,
    last_word: Option<Moment>,
}

impl Watched {
    /// The readers of the settings, in their order.
    pub fn new(users: &[u32]) -> Watched {
        Watched(users.iter().map(|user| Seen { user: *user, here: false, last_word: None }).collect())
    }

    pub fn comes(&mut self, user: u32) {
        self.of(user).for_each(|seen| seen.here = true);
    }

    pub fn goes(&mut self, user: u32) {
        self.of(user).for_each(|seen| seen.here = false);
    }

    pub fn hears(&mut self, user: u32, now: Moment) {
        self.of(user).for_each(|seen| seen.last_word = Some(now));
    }

    pub fn readers(&self, now: Moment) -> Vec<Reader> {
        let ago = |word: Moment| now.saturating_sub(word) / 1_000;
        self.0.iter().map(|seen| Reader { user: seen.user, here: seen.here, heard: seen.last_word.map(ago) }).collect()
    }

    /// Whoever does not stand in the settings is nobody here.
    fn of(&mut self, user: u32) -> impl Iterator<Item = &mut Seen> {
        self.0.iter_mut().filter(move |seen| seen.user == user)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAMPS: Reader = Reader { user: 491, here: true, heard: Some(3) };
    const AIR: Reader = Reader { user: 7, here: false, heard: None };

    #[test]
    fn a_line_has_its_fields_in_this_order_and_any_other_text_is_none() {
        let none = Well { clock: true, disk: false, readers: vec![] };
        let two = Well { clock: false, disk: true, readers: vec![LAMPS, AIR] };
        let line = r#"{"version":"0.4.1","settings":"5e","clock":false,"disk":true,"readers":[{"user":491,"here":true,"heard":3},{"user":7,"here":false,"heard":null}]}"#;
        assert_eq!(two.line("0.4.1", Some("5e")), line);
        assert_eq!(Well::read(line), Some(two));
        let line = r#"{"version":"unknown","settings":null,"clock":true,"disk":false,"readers":[]}"#;
        assert_eq!(none.line("unknown", None), line);
        assert_eq!(Well::read(line), Some(none));
        // One thing is different each time.
        for (right, wrong) in [
            ("}", ""),
            (":[", ": ["),
            ("\"disk\":false,", ""),
            ("true", "1"),
            ("[]", "[[7,true,3]]"),
            ("[]", "[],\"more\":1"),
            (line, "[true,false,[]]"),
        ] {
            assert_eq!(Well::read(&line.replace(right, wrong)), None, "{wrong} for {right}");
        }
    }

    #[test]
    fn each_thing_alone_makes_it_not_well() {
        let with = |clock, disk, readers| Well { clock, disk, readers }.is_well();
        assert!(with(true, true, vec![]) && with(true, true, vec![LAMPS; 2]));
        assert!(!with(false, true, vec![]) && !with(true, false, vec![]));
        for wrong in [Reader { here: false, ..LAMPS }, Reader { heard: None, ..LAMPS }] {
            assert!(!with(true, true, vec![LAMPS, wrong]), "{wrong:?}");
        }
    }

    #[test]
    fn a_version_has_1_to_64_signs_and_none_that_means_something_in_json() {
        let [longest, too_long] = [64, 65].map(|signs| &*"a".repeat(signs).leak());
        for right in ["0.4.1-Beta", longest] {
            assert_eq!(version(Some(right)), right);
        }
        for wrong in [None, Some(""), Some(too_long), Some("0.4\"1"), Some("0_4"), Some("0.4é")] {
            assert_eq!(version(wrong), "unknown", "{wrong:?}");
        }
    }

    #[test]
    fn a_reader_comes_says_something_goes_and_comes_again() {
        let mut watched = Watched::new(&[491, 7]);
        type Step = fn(&mut Watched);
        let story: [(&str, Step, Moment, bool, Option<u64>); 8] = [
            ("nobody is here", |_| (), 0, false, None),
            ("somebody else comes", |all| all.comes(8), 0, false, None),
            ("it comes", |all| all.comes(491), 10, true, None),
            ("it says something", |all| all.hears(491, 1_000), 1_000, true, Some(0)),
            ("a moment before that", |_| (), 500, true, Some(0)),
            ("a little less than two seconds later", |_| (), 2_999, true, Some(1)),
            ("it goes", |all| all.goes(491), 3_000, false, Some(2)),
            ("it comes again", |all| all.comes(491), 4_000, true, Some(3)),
        ];
        for (step, happens, now, here, heard) in story {
            happens(&mut watched);
            assert_eq!(watched.readers(now), [Reader { user: 491, here, heard }, AIR], "{step}");
        }
    }
}
