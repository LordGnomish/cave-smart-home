// Made from json/src/lib.rt by scripts/plain_rust.py. Change that file, not this one.
// SPDX-License-Identifier: Apache-2.0
//! A strict and bounded reader for JSON. Bytes come in, and out comes one document or the reason why there is none.
//!
//! It takes what RFC 8259 calls JSON and nothing else. It has no clock, no network and no file.
//! Each function that takes something gets what is left of the document, and gives what is left after it.

#[cfg(test)]
mod tests;


/// How much is taken. What is over a limit is refused as a whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    pub bytes: usize,
    /// How many lists and objects may be inside of each other. It ends at 255, because no proof sees the stack.
    pub deep: u8,
    /// All values together. A list and an object are values too.
    pub values: usize,
    pub in_a_list: usize,
    pub keys: usize,
    /// The bytes of a text or a key, without its escapes.
    pub in_a_text: usize,
}

/// The limits for a bridge.
pub const BRIDGE: Limits =
    Limits { bytes: 1_048_576, deep: 12, values: 200_000, in_a_list: 1_024, keys: 64, in_a_text: 4_096 };

/// Why there is no document. It is the first reason that was found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason { NoJson, TooMuch, KeyTwice }

/// What a value is. A number stays as it was written. A text has no escapes any more.
#[derive(Debug)]
pub enum Kind { Null, Truth(bool), Number(String), Text(String), List, Object }

/// One value of a document.
#[derive(Debug)]
pub struct Entry {
    /// Its key, if it stands in an object.
    pub key: String,
    pub kind: Kind,
    /// How many entries are inside of it. They come right after it.
    pub inside: usize,
}

/// All values in the order in which they were written. The first one is the whole document.
pub type Document = Vec<Entry>;

/// What may stand between the parts of a document.
const SPACE: [char; 4] = [' ', '\t', '\n', '\r'];

// Rattle throws a value away only if its type says that it may.
impl Drop for Kind {
    fn drop(&mut self) {}
}
impl Drop for Entry {
    fn drop(&mut self) {}
}

pub fn read(bytes: &[u8], limits: Limits) -> Result<Document, Reason>
{
    if limits.bytes < bytes.len() { return Err(Reason::TooMuch); }
    let text = core::str::from_utf8(bytes).map_err(|_| Reason::NoJson)?;
    let mut taken = Vec::new();
    let rest = take_value(&mut taken, String::new(), text, limits, limits.deep)?;
    if rest.is_empty() { Ok(taken) } else { Err(Reason::NoJson) }
}

/// Takes one value with everything inside of it.
fn take_value<'a>(taken: &mut Document, key: String, rest: &'a str, limits: Limits, deep: u8) -> Result<&'a str, Reason>
{
    let (kind, mut rest) = take_one(rest.trim_start_matches(SPACE), limits.in_a_text)?;
    let (object, list) = (matches!(kind, Kind::Object), matches!(kind, Kind::List));
    let place = taken.len();
    if limits.values <= place { return Err(Reason::TooMuch); }
    taken.push(Entry { key, kind, inside: 0 });
    if object || list {
        let deep = deep.checked_sub(1).ok_or(Reason::TooMuch)?;
        rest = take_inside(taken, object, rest, limits, deep)?;
        let inside = taken.len().saturating_sub(place + 1);
        if let Some(entry) = taken.get_mut(place) { entry.inside = inside; }
    }
    Ok(rest.trim_start_matches(SPACE))
}

/// Takes what is inside of an object or a list, and its last mark.
fn take_inside<'a>(taken: &mut Document, object: bool, rest: &'a str, limits: Limits, deep: u8) -> Result<&'a str, Reason>
{
    let (end, most) = if object { ('}', limits.keys) } else { (']', limits.in_a_list) };
    let start = taken.len();
    let mut rest = rest.trim_start_matches(SPACE);
    if let Some(rest) = rest.strip_prefix(end) { return Ok(rest); }
    for _ in 0..most {
        let mut key = String::new();
        if object {
            rest = rest.trim_start_matches(SPACE).strip_prefix('"').ok_or(Reason::NoJson)?;
            (key, rest) = take_text(rest, limits.in_a_text)?;
            let twice = taken.get(start..).and_then(|beside| find(beside, &key)).is_some();
            if twice { return Err(Reason::KeyTwice); }
            rest = rest.trim_start_matches(SPACE).strip_prefix(':').ok_or(Reason::NoJson)?;
        }
        rest = take_value(taken, key, rest, limits, deep)?;
        if let Some(rest) = rest.strip_prefix(end) { return Ok(rest); }
        rest = rest.strip_prefix(',').ok_or(Reason::NoJson)?;
    }
    Err(Reason::TooMuch)
}

/// Takes a word, a text, a number, or only the first mark of a list or an object.
fn take_one(rest: &str, most: usize) -> Result<(Kind, &str), Reason> {
    let words = [("null", Kind::Null), ("true", Kind::Truth(true)), ("false", Kind::Truth(false)),
        ("[", Kind::List), ("{", Kind::Object)];
    for (word, kind) in words {
        if let Some(rest) = rest.strip_prefix(word) { return Ok((kind, rest)); }
    }
    match rest.strip_prefix('"') {
        Some(rest) => take_text(rest, most).map(|(text, rest)| (Kind::Text(text), rest)),
        None => take_number(rest).map(|(number, rest)| (Kind::Number(String::from(number)), rest)),
    }
}

/// Takes a text from behind its first quote.
fn take_text(rest: &str, most: usize) -> Result<(String, &str), Reason>
{
    let (mut text, mut rest) = (String::new(), rest.chars());
    // Each round adds a byte at least, so the text is too long before the rounds are over.
    for _ in 0..=most {
        match rest.next().ok_or(Reason::NoJson)? {
            '"' => return Ok((text, rest.as_str())),
            '\0'..='\u{1f}' => return Err(Reason::NoJson),
            '\\' => {
                let (meant, after) = take_escape(rest.as_str())?;
                text.push(meant);
                rest = after.chars();
            }
            itself => text.push(itself),
        }
        if most < text.len() { return Err(Reason::TooMuch); }
    }
    Err(Reason::TooMuch)
}

/// Takes what stands behind a backslash.
fn take_escape(rest: &str) -> Result<(char, &str), Reason> {
    let mut rest = rest.chars();
    let meant = match rest.next().ok_or(Reason::NoJson)? {
        itself @ ('"' | '\\' | '/') => itself,
        'b' => '\u{8}', 'f' => '\u{c}', 'n' => '\n', 'r' => '\r', 't' => '\t',
        'u' => return take_code(rest.as_str()),
        _ => return Err(Reason::NoJson),
    };
    Ok((meant, rest.as_str()))
}

/// Takes the digits behind `\u`. Half of a pair needs its other half right behind it.
fn take_code(rest: &str) -> Result<(char, &str), Reason> {
    let (code, rest) = take_four_digits(rest)?;
    if let Some(meant) = char::from_u32(code.into()) { return Ok((meant, rest)); }
    let (other, rest) = take_four_digits(rest.strip_prefix("\\u").ok_or(Reason::NoJson)?)?;
    let Some(Ok(meant)) = char::decode_utf16([code, other]).next() else { return Err(Reason::NoJson) };
    Ok((meant, rest))
}

/// Takes four digits to the base of 16.
fn take_four_digits(rest: &str) -> Result<(u16, &str), Reason> {
    let (digits, rest) = rest.split_at_checked(4).ok_or(Reason::NoJson)?;
    // `from_str_radix` would take a plus.
    if digits.starts_with('+') { return Err(Reason::NoJson); }
    Ok((u16::from_str_radix(digits, 16).map_err(|_| Reason::NoJson)?, rest))
}

/// Takes a number, which stays the text that it is.
fn take_number(all: &str) -> Result<(&str, &str), Reason>
{
    let whole = all.strip_prefix('-').unwrap_or(all);
    let mut rest = if let Some(rest) = whole.strip_prefix('0') { rest } else { after_digits(whole)? };
    if let Some(part) = rest.strip_prefix('.') { rest = after_digits(part)?; }
    if let Some(power) = rest.strip_prefix(['e', 'E']) {
        rest = after_digits(power.strip_prefix(['+', '-']).unwrap_or(power))?;
    }
    all.split_at_checked(all.len().saturating_sub(rest.len())).ok_or(Reason::NoJson)
}

/// What stands behind the digits. There has to be one at least.
fn after_digits(rest: &str) -> Result<&str, Reason> {
    let after = rest.trim_start_matches(|next: char| next.is_ascii_digit());
    if after.len() < rest.len() { Ok(after) } else { Err(Reason::NoJson) }
}

/// A value with everything inside of it. What is not there and what is of another kind is `None`.
#[derive(Clone, Copy)]
pub struct Value<'a> {
    pub entry: &'a Entry,
    pub inside: &'a [Entry],
}

impl<'a> Value<'a> {
    /// What stands under this key of an object.
    pub fn key(self, key: &str) -> Option<Value<'a>>
    { if matches!(self.entry.kind, Kind::Object) { find(self.inside, key) } else { None } }

    /// What stands in this place of a list. The first place is 0.
    pub fn place(self, place: usize) -> Option<Value<'a>>
    {
        if !matches!(self.entry.kind, Kind::List) { return None; }
        let mut rest = self.inside;
        for _ in 0..place { rest = first(rest)?.1; }
        Some(first(rest)?.0)
    }

    pub fn truth(self) -> Option<bool>
    { if let Kind::Truth(truth) = self.entry.kind { Some(truth) } else { None } }

    pub fn number(self) -> Option<&'a str>
    { if let Kind::Number(number) = &self.entry.kind { Some(number) } else { None } }

    pub fn text(self) -> Option<&'a str>
    { if let Kind::Text(text) = &self.entry.kind { Some(text) } else { None } }
}

/// The first value with everything inside of it, and what comes after that. The first value of a document is all of it.
pub fn first(entries: &[Entry]) -> Option<(Value<'_>, &[Entry])>
{
    let (entry, rest) = entries.split_first()?;
    let (inside, rest) = rest.split_at_checked(entry.inside)?;
    Some((Value { entry, inside }, rest))
}

/// The value with this key among some that stand beside each other.
fn find<'a>(beside: &'a [Entry], key: &str) -> Option<Value<'a>>
{
    let mut rest = beside;
    for _ in beside {
        let (value, after) = first(rest)?;
        if value.entry.key == key { return Some(value); }
        rest = after;
    }
    None
}

/// A number in hundredths. Half of one is rounded up. Nothing for a number below zero, for one with an exponent, for one
/// that does not fit, and for what is no number.
pub fn hundredths(number: &str) -> Option<u32>
{
    let (_, "") = take_number(number).ok()? else { return None };
    let minus = matches!(number.as_bytes(), [b'-', ..]);
    let mut thousandths: u64 = 0;
    // How much a one is worth in its place. In front of the point each new digit moves the others up by one place.
    let mut worth = 1_000;
    for &byte in number.as_bytes() {
        if byte == b'.' && worth == 1_000 { worth = 100; continue; }
        // The minus counts like a 0 in front. With it all digits have to be 0, because only -0 is not below zero.
        if !matches!(byte, b'-' | b'0'..=b'9') || minus && b'0' < byte { return None; }
        if worth == 1_000 { thousandths = thousandths.checked_mul(10)?; }
        thousandths = thousandths.checked_add(u64::from(byte.saturating_sub(b'0')) * worth)?;
        if worth < 1_000 { worth /= 10; }
    }
    u32::try_from(thousandths / 10 + thousandths % 10 / 5).ok()
}
