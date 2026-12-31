// Made from hue/src/lib.rt by scripts/plain_rust.py. Change that file, not this one.
// SPDX-License-Identifier: Apache-2.0
//! What the four answers of a Hue bridge say about the lamps of a home.
//!
//! This only reads what is handed in. It has no clock, no network and no file. What a lamp says is decided in
//! src/hue_lamp.rt. The names come from people, so they are handed on as they are and never looked into.

#[cfg(test)]
mod tests;

use crate::hue_lamp::{hue_brightness_usable, hue_power_class};
use crate::json::{BRIDGE, Document, Value, first, hundredths, read};

/// One of each for the four questions to the bridge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Four<T> { pub light: T, pub device: T, pub room: T, pub zigbee_connectivity: T }

/// An answer of the bridge. One that did not come has no bytes.
#[derive(Clone, Copy)]
pub struct Answer<'a> { pub bytes: &'a [u8], pub good_connection: bool, pub new_enough: bool }

/// A plug may hold something that gets hot, so it is not safe to switch it like a lamp. The same goes for what nobody knows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { SurelyALamp, Plug, NobodyKnows }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Power { Unknown, Off, On }

/// A lamp of the home, or something else that the bridge switches like one. A brightness is in hundredths of a percent.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lamp {
    /// Its number at the bridge, and that of its device. Several lamps can be in one device.
    pub number: String, pub device: String,
    /// The number of its room. A device that is named twice, as in two rooms, has none.
    pub room: Option<String>,
    /// The name that a person has given to its device.
    pub name: Option<String>, pub kind: Kind,
    /// The lowest brightness is the one to which it can be dimmed, if it says so.
    pub dimmable: bool, pub lowest: Option<u16>,
    /// A lamp that is off keeps its brightness.
    pub power: Power, pub brightness: Option<u16>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Home {
    /// An answer is missing also if it came over a bad connection, is too old, is no JSON, has errors, or has another form.
    pub missing: Four<bool>,
    /// In the order of the bridge. Without the answer to `light` there is no list.
    pub lamps: Option<Vec<Lamp>>,
    /// How many lines of the answer to `light` are not in the list. A lamp that stands there twice is two lines.
    pub left_out: usize, pub more_than_the_screens_take: bool,
}

// Rattle throws a value away only if its type says that it may.
impl Drop for Lamp {
    fn drop(&mut self) {}
}
impl Drop for Home {
    fn drop(&mut self) {}
}

/// Each line of an answer has a number, and it says something about it: a lamp, a device, or just a word.
type Lines<'a, T> = &'a [(&'a str, T)];
#[derive(Clone, Copy)]
struct Light<'a> { device: &'a str, on: Option<bool>, dimmable: bool, lowest: Option<u16>, brightness: Option<u16> }
#[derive(Clone, Copy)]
struct Device<'a> { name: Option<&'a str>, kind: Kind }

/// The types of the maker that are lamps. A type that is not in here is one that nobody knows.
const LAMPS: [&str; 51] = [
    "bollard", "candle_bulb", "ceiling_horizontal", "ceiling_round", "ceiling_square", "ceiling_tube", "christmas_tree",
    "classic_bulb", "double_spot", "edison_bulb", "ellipse_bulb", "flexible_lamp", "flood_bulb", "floor_lantern",
    "floor_shade", "ground_spot", "hue_bloom", "hue_centris", "hue_go", "hue_iris", "hue_lightstrip", "hue_lightstrip_pc",
    "hue_lightstrip_tv", "hue_play", "hue_signe", "hue_tube", "large_globe_bulb", "luster_bulb", "pendant_long",
    "pendant_round", "pendant_spot", "recessed_ceiling", "recessed_floor", "single_spot", "small_globe_bulb", "spot_bulb",
    "string_light", "sultan_bulb", "table_shade", "table_wash", "triangle_bulb", "twilight", "up_and_down",
    "up_and_down_down", "up_and_down_up", "vintage_bulb", "vintage_candle_bulb", "wall_lantern", "wall_shade", "wall_spot",
    "wall_washer",
];

/// Puts the four answers together. `screens_take` is how many lamps the contract with the screens takes.
pub fn home(answers: Four<Answer<'_>>, screens_take: usize) -> Home
{
    let (mut light, mut device, mut room, mut connection) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let lights: Option<Vec<_>> = lines(answers.light, &mut light).map(|it| it.into_iter().map(about_a_lamp).collect());
    let devices: Option<Vec<_>> = lines(answers.device, &mut device).map(|it| it.into_iter().filter_map(about_a_device).collect());
    let rooms: Option<Vec<_>> = lines(answers.room, &mut room).map(|it| it.into_iter().map(about_a_room).collect::<Vec<_>>().concat());
    let connections: Option<Vec<_>> =
        lines(answers.zigbee_connectivity, &mut connection).map(|it| it.into_iter().filter_map(about_a_connection).collect());
    let missing = Four {
        light: lights.is_none(), device: devices.is_none(), room: rooms.is_none(), zigbee_connectivity: connections.is_none(),
    };
    let (rooms, connections) = (rooms.unwrap_or_default(), connections.unwrap_or_default());
    let found = lights.as_deref().map(|lights| lamps(lights, devices.as_deref(), &rooms, &connections));
    let (lamps, left_out) = found.map_or((None, 0), |(lamps, left_out)| (Some(lamps), left_out));
    let more_than_the_screens_take = lamps.as_ref().is_some_and(|it| screens_take < it.len());
    Home { missing, lamps, left_out, more_than_the_screens_take }
}

/// The lines of an answer, out of the document that it leaves behind. There are none if the answer does not count.
fn lines<'a>(answer: Answer<'_>, document: &'a mut Document) -> Option<Vec<Value<'a>>>
{
    if !answer.good_connection || !answer.new_enough { return None; }
    *document = read(answer.bytes, BRIDGE).ok()?;
    let (whole, _) = first(document)?;
    if all(whole.key("errors")?)?.is_empty() { all(whole.key("data")?) } else { None }
}

/// Everything that stands in a list. There is nothing if it is no list.
fn all(list: Value<'_>) -> Option<Vec<Value<'_>>> {
    if !matches!(list.entry.kind, crate::json::Kind::List) { return None; }
    let (mut all, mut rest) = (Vec::new(), list.inside);
    for _ in list.inside {
        let Some((value, after)) = first(rest) else { break };
        all.push(value);
        rest = after;
    }
    Some(all)
}

/// The number in a line about a lamp, and what the line says. It says nothing if it is not right.
fn about_a_lamp(line: Value<'_>) -> (&str, Option<Light<'_>>) {
    let dimming = line.key("dimming").filter(|it| matches!(it.entry.kind, crate::json::Kind::Object));
    let percent = |key: &str| u16::try_from(hundredths(dimming?.key(key)?.number()?)?).ok();
    let device = line.key("owner").and_then(|it| number(it, "rid", "rtype", "device"));
    let light = device.filter(|_| number(line, "id", "type", "light").is_some()).map(|device| Light {
        device, dimmable: dimming.is_some(), brightness: percent("brightness"),
        on: line.key("on").and_then(|it| it.key("on")).and_then(Value::truth),
        lowest: percent("min_dim_level").filter(|it| *it <= 10_000),
    });
    (text(line, "id").unwrap_or_default(), light)
}

/// The number of a device, and what the line says about it.
fn about_a_device(line: Value<'_>) -> Option<(&str, Device<'_>)> {
    let under = |key: &str, inner: &str| text(line.key(key)?, inner);
    let kind = kind(&LAMPS, under("product_data", "product_archetype"), under("metadata", "archetype"));
    Some((number(line, "id", "type", "device")?, Device { name: under("metadata", "name"), kind }))
}

/// The number of each device in a room, and the number of the room. A zone is no room.
fn about_a_room(line: Value<'_>) -> Vec<(&str, &str)> {
    let Some(room) = number(line, "id", "type", "room") else { return Vec::new() };
    let children = line.key("children").and_then(all).unwrap_or_default();
    children.into_iter().filter_map(|it| Some((number(it, "rid", "rtype", "device")?, room))).collect()
}

/// The number of the device that a connection belongs to, and the word that the line says about it.
fn about_a_connection(line: Value<'_>) -> Option<(&str, &str)> {
    let word = text(line, "status").filter(|_| text(line, "type") == Some("zigbee_connectivity"));
    Some((number(line.key("owner")?, "rid", "rtype", "device")?, word.unwrap_or_default()))
}

/// The number under this key, if the other key says that it belongs to this type. It is a UUID in small letters.
fn number<'a>(it: Value<'a>, key: &str, type_key: &str, kind: &str) -> Option<&'a str> {
    let is_uuid = |it: &&str| it.len() == 36 && it.bytes().zip("00000000-0000-0000-0000-000000000000".bytes())
        .all(|(byte, like)| if like == b'-' { byte == like } else { matches!(byte, b'0'..=b'9' | b'a'..=b'f') });
    text(it, key).filter(is_uuid).filter(|_| text(it, type_key) == Some(kind))
}

fn text<'a>(it: Value<'a>, key: &str) -> Option<&'a str> { it.key(key)?.text() }

/// It is a plug as soon as the maker or a person says so. Only the maker makes it a lamp, with one of the types in `lamps`,
/// because a person can choose the type of a lamp for a plug.
fn kind(lamps: &[&str], by_the_maker: Option<&str>, by_a_person: Option<&str>) -> Kind
{
    match (by_the_maker, by_a_person) {
        (Some("plug"), _) | (_, Some("plug")) => Kind::Plug,
        (Some(it), _) if lamps.contains(&it) => Kind::SurelyALamp,
        _ => Kind::NobodyKnows,
    }
}

/// One lamp for each line that is right, in the same order, and how many lines are left out.
fn lamps(lights: Lines<Option<Light>>, devices: Option<Lines<Device>>, rooms: Lines<&str>, connections: Lines<&str>) -> (Vec<Lamp>, usize)
{
    let mut lamps = Vec::new();
    for &(number, _) in lights {
        if let Some(Some(light)) = the_only(lights, number)
            && let Some(lamp) = lamp(number, light, devices, rooms, connections) { lamps.push(lamp); }
    }
    let left_out = lights.len() - lamps.len();
    (lamps, left_out)
}

/// One lamp. There is none if an answer about devices does not name its device exactly once.
fn lamp(number: &str, light: Light, devices: Option<Lines<Device>>, rooms: Lines<&str>, connections: Lines<&str>) -> Option<Lamp>
{
    let device = devices.and_then(|devices| the_only(devices, light.device));
    if devices.is_some() && device.is_none() { return None; }
    let connected = the_only(connections, light.device) == Some("connected");
    let (on_present, on) = (light.on.is_some(), light.on == Some(true));
    let (brightness_present, brightness) = (light.brightness.is_some(), light.brightness.unwrap_or(0));
    // What is too old or came over a bad connection does not get this far, and only one line has this number.
    let power = hue_power_class(true, connected, true, true, on_present, on);
    let usable = hue_brightness_usable(true, connected, true, true, on_present, on, light.dimmable, brightness_present, brightness);
    Some(Lamp {
        number: String::from(number), device: String::from(light.device),
        room: the_only(rooms, light.device).map(String::from),
        name: device.and_then(|it| it.name).map(String::from), kind: device.map_or(Kind::NobodyKnows, |it| it.kind),
        dimmable: light.dimmable, lowest: light.lowest,
        power: match power { 2 => Power::On, 1 => Power::Off, _ => Power::Unknown }, brightness: usable.then_some(brightness),
    })
}

/// What the only line with this number says. There is nothing if no line has it, or more than one.
fn the_only<T: Copy>(lines: Lines<T>, number: &str) -> Option<T>
{
    let mut found = None;
    for &(about, it) in lines {
        if about == number {
            if found.is_some() { return None; }
            found = Some(it);
        }
    }
    found
}
