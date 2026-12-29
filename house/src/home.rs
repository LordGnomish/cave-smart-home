//! The description written by the owner.

use decisions::json as reader;
use decisions::json::{Kind as JsonKind, Value};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Lamp,
    Air,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lamp => "lamp",
            Self::Air => "air",
        }
    }
}

pub struct Room {
    pub id: String,
    pub name: String,
}

pub struct Dim {
    pub from: String,
    pub step: String,
}

pub struct Thing {
    pub id: String,
    pub room: String,
    pub kind: Kind,
    pub name: String,
    pub dim: Option<Dim>,
}

/// A checked home. Its order is the order of the owner's file.
pub struct Home {
    site: String,
    rooms: Vec<Room>,
    things: Vec<Thing>,
}

impl Home {
    /// Reads exactly one home description.
    pub fn read(text: &str) -> Result<Home, String> {
        let limits =
            reader::Limits { bytes: 262_144, deep: 4, values: 8_192, in_a_list: 1_024, keys: 16, in_a_text: 4_096 };
        let document = reader::read(text.as_bytes(), limits).map_err(reader_problem)?;
        let (root, _) = reader::first(&document).ok_or_else(|| problem("home", "is not one JSON object"))?;
        exact_object(root, "home", &["site", "rooms", "things"], &[])?;
        let site = id_at(root, "site", "site")?.to_owned();

        let room_values = list_at(root, "rooms", "rooms")?;
        if room_values.len() > 64 {
            return Err(problem("rooms", "has more than 64 entries"));
        }
        let mut rooms = Vec::with_capacity(room_values.len());
        let mut room_ids = HashSet::new();
        for (index, value) in room_values.iter().copied().enumerate() {
            let place = format!("rooms[{index}]");
            exact_object(value, &place, &["id", "name"], &[])?;
            let id = id_at(value, "id", &format!("{place}.id"))?;
            if !room_ids.insert(id) {
                return Err(problem(&format!("{place}.id"), "is a duplicate"));
            }
            let name = name_at(value, "name", &format!("{place}.name"))?;
            rooms.push(Room { id: id.to_owned(), name: name.to_owned() });
        }

        let thing_values = list_at(root, "things", "things")?;
        if thing_values.len() > 256 {
            return Err(problem("things", "has more than 256 entries"));
        }
        let mut things = Vec::with_capacity(thing_values.len());
        let mut thing_ids = HashSet::new();
        for (index, value) in thing_values.iter().copied().enumerate() {
            let place = format!("things[{index}]");
            exact_object(value, &place, &["id", "room", "kind", "name"], &["dim_from", "dim_step"])?;
            let id = id_at(value, "id", &format!("{place}.id"))?;
            if !thing_ids.insert(id) {
                return Err(problem(&format!("{place}.id"), "is a duplicate"));
            }
            let room = id_at(value, "room", &format!("{place}.room"))?;
            if !room_ids.contains(room) {
                return Err(problem(&format!("{place}.room"), "is not a room of the home"));
            }
            let name = name_at(value, "name", &format!("{place}.name"))?;
            let kind = match value.key("kind").and_then(Value::text) {
                Some("lamp") => Kind::Lamp,
                Some("air") => Kind::Air,
                _ => {
                    return Err(problem(&format!("{place}.kind"), "must be lamp or air"));
                }
            };
            let has_from = value.key("dim_from").is_some();
            let has_step = value.key("dim_step").is_some();
            if kind != Kind::Lamp && (has_from || has_step) {
                return Err(problem(&place, "has dimming fields but is not a lamp"));
            }
            let dim = match (has_from, has_step) {
                (false, false) => None,
                (true, true) => Some(Dim {
                    from: dim_at(value, "dim_from", &format!("{place}.dim_from"))?,
                    step: dim_at(value, "dim_step", &format!("{place}.dim_step"))?,
                }),
                _ => {
                    return Err(problem(&place, "must have both dim_from and dim_step or neither"));
                }
            };
            things.push(Thing { id: id.to_owned(), room: room.to_owned(), kind, name: name.to_owned(), dim });
        }
        Ok(Self { site, rooms, things })
    }

    pub fn site(&self) -> &str {
        &self.site
    }

    pub fn has_room(&self, room: &str) -> bool {
        self.rooms.iter().any(|entry| entry.id == room)
    }

    pub fn room_of(&self, thing: &str) -> Option<&str> {
        self.things.iter().find(|entry| entry.id == thing).map(|entry| entry.room.as_str())
    }

    pub fn rooms(&self) -> &[Room] {
        &self.rooms
    }

    pub fn things(&self) -> &[Thing] {
        &self.things
    }

    pub fn thing(&self, id: &str) -> Option<&Thing> {
        self.things.iter().find(|thing| thing.id == id)
    }
}

fn reader_problem(reason: reader::Reason) -> String {
    let words = match reason {
        reader::Reason::NoJson => "is not right JSON",
        reader::Reason::TooMuch => "is more than the house reads",
        reader::Reason::KeyTwice => "has a key that stands twice in one object",
    };
    problem("home", words)
}

/// Checks the fields without needing a list of the object's keys.
fn exact_object(value: Value<'_>, place: &str, required: &[&str], optional: &[&str]) -> Result<(), String> {
    if !matches!(value.entry.kind, JsonKind::Object) {
        return Err(problem(place, "has another form"));
    }
    if required.iter().any(|key| value.key(key).is_none()) {
        return Err(problem(place, "does not have exactly the right fields"));
    }

    let mut expected = required.len();
    for key in optional {
        if value.key(key).is_some() {
            expected += 1;
        }
    }
    let mut count = 0;
    let mut rest = value.inside;
    while let Some((_, after)) = reader::first(rest) {
        count += 1;
        rest = after;
    }
    if count != expected {
        return Err(problem(place, "does not have exactly the right fields"));
    }
    Ok(())
}

fn list_at<'a>(object: Value<'a>, key: &str, place: &str) -> Result<Vec<Value<'a>>, String> {
    let list = object
        .key(key)
        .filter(|value| matches!(value.entry.kind, JsonKind::List))
        .ok_or_else(|| problem(place, "must be a list"))?;
    let mut values = Vec::new();
    let mut rest = list.inside;
    while let Some((value, after)) = reader::first(rest) {
        values.push(value);
        rest = after;
    }
    Ok(values)
}

fn id_at<'a>(object: Value<'a>, key: &str, place: &str) -> Result<&'a str, String> {
    object
        .key(key)
        .and_then(Value::text)
        .filter(|text| is_id(text))
        .ok_or_else(|| problem(place, "is not an id of the contract"))
}

fn name_at<'a>(object: Value<'a>, key: &str, place: &str) -> Result<&'a str, String> {
    object
        .key(key)
        .and_then(Value::text)
        .filter(|text| is_name(text))
        .ok_or_else(|| problem(place, "is not a name of the contract"))
}

/// Whether a site or an id has the form required by the contract.
pub fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text.bytes().enumerate().all(|(index, byte)| {
            if index == 0 {
                byte.is_ascii_lowercase() || byte.is_ascii_digit()
            } else {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-')
            }
        })
}

/// Whether a name has the form required by the contract. The door asks the same for the name of a person.
pub fn is_name(name: &str) -> bool {
    let length = name.chars().count();
    if !(1..=60).contains(&length) || name.starts_with(' ') || name.ends_with(' ') {
        return false;
    }
    name.chars().all(|letter| {
        if letter == ' ' {
            return true;
        }
        if letter.is_control() || letter.is_whitespace() {
            return false;
        }
        !matches!(
            letter as u32,
            0x00AD
                | 0x034F
                | 0x061C
                | 0x115F
                | 0x1160
                | 0x17B4
                | 0x17B5
                | 0x180E
                | 0x200B..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x206F
                | 0x3164
                | 0xFEFF
                | 0xFFA0
                | 0xFFF0..=0xFFF8
                | 0x1BCA0..=0x1BCA3
                | 0x1D173..=0x1D17A
                | 0xE0000..=0xE00FF
                | 0xE01F0..=0xE0FFF
        )
    })
}

fn dim_at(object: Value<'_>, key: &str, place: &str) -> Result<String, String> {
    let number = object
        .key(key)
        .and_then(Value::number)
        .ok_or_else(|| problem(place, "must be a number above 0 and at most 100"))?;
    canonical_dim(number).ok_or_else(|| problem(place, "must be a number above 0 and at most 100"))
}

/// Removes needless zeroes and compares the decimal without expanding it.
fn canonical_dim(raw: &str) -> Option<String> {
    if raw.starts_with('-') {
        return None;
    }
    let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
    if whole.is_empty()
        || fraction.len() > 4
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        // An exponent also leaves a non-digit in one of the two parts.
        return None;
    }

    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let fraction = fraction.trim_end_matches('0');
    if whole == "0" && fraction.is_empty() {
        return None;
    }
    if whole.len() > 3 || (whole.len() == 3 && (whole != "100" || !fraction.is_empty())) {
        return None;
    }
    if fraction.is_empty() { Some(whole.to_owned()) } else { Some(format!("{whole}.{fraction}")) }
}

fn problem(place: &str, words: &str) -> String {
    format!("{place} {words}.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn error_for(text: &str) -> String {
        Home::read(text).err().expect("the home must be refused")
    }

    #[test]
    fn dim_numbers_are_canonical() {
        assert_eq!(canonical_dim("1.2300").as_deref(), Some("1.23"));
        assert_eq!(canonical_dim("0.0001").as_deref(), Some("0.0001"));
        assert_eq!(canonical_dim("100.0000").as_deref(), Some("100"));
        assert_eq!(canonical_dim("1e-2"), None);
        assert_eq!(canonical_dim("1.00000"), None);
        assert_eq!(canonical_dim("0"), None);
        assert_eq!(canonical_dim("0.0000"), None);
        assert_eq!(canonical_dim("100.0001"), None);
        assert_eq!(canonical_dim("100.01"), None);
    }

    #[test]
    fn wrong_name_reports_place_without_contents() {
        let things: Vec<serde_json::Value> = (0..256)
            .map(|index| {
                json!({
                    "id": format!("thing-{index}"),
                    "room": "room-1",
                    "kind": "lamp",
                    "name": if index == 255 { "bad name " } else { "Lamp" }
                })
            })
            .collect();
        let text = json!({
            "site": "site-1",
            "rooms": [{"id": "room-1", "name": "Room"}],
            "things": things
        })
        .to_string();
        let error = error_for(&text);
        assert!(error.contains("things[255]"));
        assert!(!error.contains("bad name"));
        assert!(!error.contains("thing-255"));
    }

    #[test]
    fn duplicate_key_reports_reader_reason_without_contents() {
        let text = r#"{"site":"site-1","rooms":[{"id":"room-1","name":"Room"}],"things":[{"id":"thing-1","id":"thing-2","room":"room-1","kind":"lamp","name":"duplicate-marker"}]}"#;
        let error = error_for(text);
        assert_eq!(error, "home has a key that stands twice in one object.");
        assert!(!error.contains("thing-2"));
        assert!(!error.contains("duplicate-marker"));
    }

    #[test]
    fn cut_off_text_reports_reader_reason_without_contents() {
        let text = r#"{"site":"site-1","rooms":[],"things":[{"id":"thing-1","room":"room-1","kind":"lamp","name":"cut-off-marker}"#;
        let error = error_for(text);
        assert_eq!(error, "home is not right JSON.");
        assert!(!error.contains("cut-off-marker"));
    }

    #[test]
    fn oversized_home_reports_reader_reason_without_contents() {
        let mut text = String::from(r#"{"site":"size-marker","rooms":[],"things":[]}"#);
        text.push_str(&" ".repeat(300 * 1024));
        let error = error_for(&text);
        assert_eq!(error, "home is more than the house reads.");
        assert!(!error.contains("size-marker"));
    }

    #[test]
    fn id_form_is_checked_for_every_position() {
        assert!(is_id("a0._-"));
        assert!(is_id("0"));
        assert!(!is_id(""));
        assert!(!is_id("_a"));
        assert!(!is_id("A"));
        assert!(!is_id("a/b"));
        assert!(!is_id(&"a".repeat(65)));
    }
}
