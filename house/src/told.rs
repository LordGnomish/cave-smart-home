//! Bounded words from one reader connection.

use crate::heard::{Moment, Report, Values, Why};
use crate::home::is_id;
use decisions::json::{self, Value};
use std::collections::BTreeSet;

const MAX_LINE: usize = 1024;
const MAX_THINGS: usize = 256;
const MAX_AT: Moment = 9_007_199_254_740_991;
const LIMITS: json::Limits =
    json::Limits { bytes: MAX_LINE, deep: 1, values: 16, in_a_list: 1, keys: 8, in_a_text: 64 };
const LAMP: &[&str] = &["word", "thing", "at", "holds", "on", "brightness"];
const AIR: &[&str] = &["word", "thing", "at", "holds", "temperature", "humidity", "co2"];
const DOUBT: &[&str] = &["word", "thing", "at", "why"];

pub struct Told {
    line: Vec<u8>,
    last: Moment,
    things: BTreeSet<String>,
    broken: bool,
}

pub enum Word {
    Report(Report),
    Doubt { thing: String, at: Moment, why: Why },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Broken;

impl Told {
    pub fn new(now: Moment) -> Told {
        Told { line: Vec::new(), last: now, things: BTreeSet::new(), broken: false }
    }

    pub fn takes(&mut self, bytes: &[u8], now: Moment) -> Result<Vec<Word>, Broken> {
        if self.broken {
            return Err(Broken);
        }
        let mut words = Vec::new();
        for &byte in bytes {
            if byte == b'\n' {
                let line = core::mem::take(&mut self.line);
                let word = match self.takes_line(&line, now) {
                    Ok(word) => word,
                    Err(broken) => {
                        self.broken = true;
                        return Err(broken);
                    }
                };
                if let Some(word) = word {
                    words.push(word);
                }
            } else {
                self.line.push(byte);
                if self.line.len() > MAX_LINE {
                    self.broken = true;
                    return Err(Broken);
                }
            }
        }
        Ok(words)
    }

    pub fn things(&self) -> Vec<String> {
        self.things.iter().cloned().collect()
    }

    pub fn is_quiet(&self, now: Moment) -> bool {
        now.saturating_sub(self.last) >= 30_000
    }

    fn takes_line(&mut self, line: &[u8], now: Moment) -> Result<Option<Word>, Broken> {
        let word = line_word(line)?;
        if let Some(word) = &word {
            self.remember(word)?;
        }
        self.last = now;
        Ok(word)
    }

    fn remember(&mut self, word: &Word) -> Result<(), Broken> {
        let thing = match word {
            Word::Report(report) => &report.thing,
            Word::Doubt { thing, .. } => thing,
        };
        if self.things.contains(thing) {
            return Ok(());
        }
        if self.things.len() == MAX_THINGS {
            return Err(Broken);
        }
        self.things.insert(thing.clone());
        Ok(())
    }
}

fn line_word(line: &[u8]) -> Result<Option<Word>, Broken> {
    let document = json::read(line, LIMITS).map_err(|_| Broken)?;
    let (root, _) = json::first(&document).ok_or(Broken)?;
    match root.key("word").and_then(Value::text) {
        Some("here") if exact(root, &["word"]) => Ok(None),
        Some("report") => report(root).map(Some),
        Some("doubt") => doubt(root).map(Some),
        _ => Err(Broken),
    }
}

fn exact(object: Value<'_>, fields: &[&str]) -> bool {
    if !matches!(object.entry.kind, json::Kind::Object) {
        return false;
    }
    if fields.iter().any(|field| object.key(field).is_none()) {
        return false;
    }
    object.inside.len() == fields.len()
}

fn report(root: Value<'_>) -> Result<Word, Broken> {
    let values = if exact(root, LAMP) {
        lamp(root)?
    } else if exact(root, AIR) {
        air(root)?
    } else {
        return Err(Broken);
    };
    Ok(Word::Report(Report { thing: thing(root)?, at: at(root)?, holds: holds(root)?, values }))
}

fn doubt(root: Value<'_>) -> Result<Word, Broken> {
    if !exact(root, DOUBT) {
        return Err(Broken);
    }
    let why = match root.key("why").and_then(Value::text) {
        Some("silent") => Why::Silent,
        Some("unfit") => Why::Unfit,
        _ => return Err(Broken),
    };
    Ok(Word::Doubt { thing: thing(root)?, at: at(root)?, why })
}

fn lamp(root: Value<'_>) -> Result<Values, Broken> {
    Ok(Values::Lamp {
        on: nullable(root.key("on").ok_or(Broken)?, Value::truth)?,
        brightness: nullable(root.key("brightness").ok_or(Broken)?, u16_number)?,
    })
}

fn air(root: Value<'_>) -> Result<Values, Broken> {
    Ok(Values::Air {
        temperature: nullable(root.key("temperature").ok_or(Broken)?, temperature)?,
        humidity: nullable(root.key("humidity").ok_or(Broken)?, u16_number)?,
        co2: nullable(root.key("co2").ok_or(Broken)?, u16_number)?,
    })
}

fn thing(root: Value<'_>) -> Result<String, Broken> {
    root.key("thing").and_then(Value::text).filter(|text| is_id(text)).map(str::to_owned).ok_or(Broken)
}

fn at(root: Value<'_>) -> Result<Moment, Broken> {
    let at = natural(root.key("at").ok_or(Broken)?).ok_or(Broken)?;
    if at > MAX_AT {
        return Err(Broken);
    }
    Ok(at)
}

fn holds(root: Value<'_>) -> Result<u32, Broken> {
    let holds = natural(root.key("holds").ok_or(Broken)?).ok_or(Broken)?;
    u32::try_from(holds).map_err(|_| Broken)
}

fn natural(value: Value<'_>) -> Option<u64> {
    let number = value.number()?;
    if !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    number.parse().ok()
}

fn u16_number(value: Value<'_>) -> Option<u16> {
    u16::try_from(natural(value)?).ok()
}

fn temperature(value: Value<'_>) -> Option<i16> {
    let text = value.number()?;
    let digits = match text.strip_prefix('-') {
        Some(digits) => digits,
        None => text,
    };
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<i16>().ok()
}

fn nullable<'a, T>(value: Value<'a>, read: impl FnOnce(Value<'a>) -> Option<T>) -> Result<Option<T>, Broken> {
    if is_null(value) {
        return Ok(None);
    }
    read(value).map(Some).ok_or(Broken)
}

fn is_null(value: Value<'_>) -> bool {
    matches!(value.entry.kind, json::Kind::Null)
}

#[cfg(test)]
mod tests {
    use super::{Broken, Told};

    fn padded_here(size: usize) -> Vec<u8> {
        let mut line = br#"{"word":"here"}"#.to_vec();
        line.resize(size, b' ');
        line
    }

    fn doubt_line(index: usize) -> String {
        format!(r#"{{"word":"doubt","thing":"thing-{index}","at":0,"why":"silent"}}"#) + "\n"
    }

    #[test]
    fn line_of_1024_bytes_is_whole_but_1025_breaks() {
        let mut told = Told::new(0);
        let mut line = padded_here(1024);
        line.push(b'\n');
        assert_eq!(line.len(), 1025);
        assert!(matches!(told.takes(&line, 0), Ok(words) if words.is_empty()));

        let line = padded_here(1025);
        assert!(matches!(told.takes(&line, 0), Err(Broken)));
    }

    #[test]
    fn a_257th_thing_breaks() {
        let mut told = Told::new(0);
        for index in 0..256 {
            let answer = told.takes(doubt_line(index).as_bytes(), 0);
            assert!(matches!(answer, Ok(words) if words.len() == 1));
        }
        assert_eq!(told.things().len(), 256);

        assert!(matches!(told.takes(doubt_line(256).as_bytes(), 0), Err(Broken)));
        assert_eq!(told.things().len(), 256);
    }

    #[test]
    fn now_going_back_does_not_make_told_quiet() {
        let told = Told::new(40_000);
        assert!(!told.is_quiet(0));
        assert!(!told.is_quiet(69_999));
        assert!(told.is_quiet(70_000));
    }
}
