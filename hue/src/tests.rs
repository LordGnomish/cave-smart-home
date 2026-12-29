// SPDX-License-Identifier: Apache-2.0

use super::{Kind::*, Power::*, *};

/// In the texts of these tests a ~ stands for this beginning of a number.
const LONG: &str = "00000000-0000-4000-8000-0000000000";

/// An invented home: two lamps in one room and a plug in none. The name and the type at the lamp itself are old and mean nothing.
const HOME: Four<&str> = Four {
    light: r#"{"errors":[],"data":[
        {"id":"~01","owner":{"rid":"~11","rtype":"device"},"on":{"on":true},"dimming":{"brightness":42.5,"min_dim_level":0.2},
            "metadata":{"name":"Old","archetype":"plug"},"type":"light"},
        {"id":"~02","owner":{"rid":"~12","rtype":"device"},"on":{"on":false},"dimming":{"brightness":100.0},"type":"light"},
        {"id":"~03","owner":{"rid":"~13","rtype":"device"},"on":{"on":true},"type":"light"}]}"#,
    device: r#"{"errors":[],"data":[
        {"id":"~11","product_data":{"product_archetype":"sultan_bulb"},"metadata":{"archetype":"table_shade","name":"Desk"},"type":"device"},
        {"id":"~12","product_data":{"product_archetype":"hue_go"},"metadata":{"archetype":"hue_go","name":"Bed"},"type":"device"},
        {"id":"~13","product_data":{"product_archetype":"plug"},"metadata":{"archetype":"table_shade","name":"Lamp"},"type":"device"}]}"#,
    room: r#"{"errors":[],"data":[
        {"id":"~21","children":[{"rid":"~11","rtype":"device"},{"rid":"~12","rtype":"device"}],"type":"room"}]}"#,
    zigbee_connectivity: r#"{"errors":[],"data":[
        {"status":"connected","owner":{"rid":"~11","rtype":"device"},"id":"~31","type":"zigbee_connectivity"},
        {"status":"connected","owner":{"rid":"~12","rtype":"device"},"id":"~32","type":"zigbee_connectivity"},
        {"status":"connected","owner":{"rid":"~13","rtype":"device"},"id":"~33","type":"zigbee_connectivity"}]}"#,
};

// What has to come out: number, device, room, name, kind, whether it can be dimmed and from where on, power, brightness.
const DESK: &str = "~01 ~11 ~21 Desk SurelyALamp dims>20 On 4250";
const BED: &str = "~02 ~12 ~21 Bed SurelyALamp dims Off 10000";
const PLUG: &str = "~03 ~13 - Lamp Plug fixed On -";
const DESK_UNKNOWN: &str = "~01 ~11 ~21 Desk SurelyALamp dims>20 Unknown -";
const DESK_WITHOUT_BRIGHTNESS: &str = "~01 ~11 ~21 Desk SurelyALamp dims>20 On -";
const DESK_WITHOUT_ROOM: &str = "~01 ~11 - Desk SurelyALamp dims>20 On 4250";

fn all_of(four: Four<String>) -> [String; 4] { [four.light, four.device, four.room, four.zigbee_connectivity] }
fn full(text: &str) -> String { text.replace('~', LONG) }
fn good(text: &String) -> Answer<'_> { Answer { bytes: text.as_bytes(), good_connection: true, new_enough: true } }

fn look(texts: &[String; 4], screens_take: usize) -> Home {
    let [light, device, room, zigbee_connectivity] = texts.each_ref().map(good);
    home(Four { light, device, room, zigbee_connectivity }, screens_take)
}

fn texts() -> [String; 4] {
    all_of(Four { light: full(HOME.light), device: full(HOME.device), room: full(HOME.room), zigbee_connectivity: full(HOME.zigbee_connectivity) })
}

fn or_dash<T: ToString>(it: &Option<T>) -> String { it.as_ref().map_or("-".to_string(), T::to_string) }

/// Each lamp in one line, and a line for everything that is not as it should be.
fn shown(home: &Home) -> Vec<String> {
    let mut lines: Vec<_> = home.lamps.iter().flatten().map(|it| {
        let dims = if it.dimmable { it.lowest.map_or("dims".to_string(), |it| format!("dims>{it}")) } else { "fixed".to_string() };
        let (room, name, brightness) = (or_dash(&it.room), or_dash(&it.name), or_dash(&it.brightness));
        format!("{} {} {room} {name} {:?} {dims} {:?} {brightness}", it.number, it.device, it.kind, it.power).replace(LONG, "~")
    }).collect();
    if home.lamps.is_none() { lines.push("no list".to_string()); }
    if home.missing != (Four { light: false, device: false, room: false, zigbee_connectivity: false }) {
        lines.push(format!("{:?}", home.missing));
    }
    if home.left_out > 0 { lines.push(format!("{} left out", home.left_out)); }
    if home.more_than_the_screens_take { lines.push("too many".to_string()); }
    lines
}

/// What comes out after a change in one place of the four answers.
fn after(old: &str, new: &str) -> Vec<String> {
    let (old, new) = (full(old), full(new));
    let before = texts();
    assert_eq!(before.iter().map(|it| it.matches(&old).count()).sum::<usize>(), 1, "{old} stands in one place");
    shown(&look(&before.map(|it| it.replace(&old, &new)), 3))
}

/// The type of the device of the first lamp, as the maker and as a person says it.
fn kind_of(by_the_maker: &str, by_a_person: &str) -> String {
    after(r#""sultan_bulb"},"metadata":{"archetype":"table_shade""#, &format!(r#"{by_the_maker}}},"metadata":{{"archetype":{by_a_person}"#))[0]
        .split(' ').nth(4).unwrap().to_string()
}

/// Each example is what is asked, and what the answer has to be.
macro_rules! examples {
    ($($name:ident: $($asked:expr => $answer:expr),+;)+) => { $(#[test] fn $name() { $(assert_eq!($asked, $answer);)+ })+ };
}

examples! {
    what_is_right_comes_out_as_it_is:
        shown(&look(&texts(), 3)) => [DESK, BED, PLUG];
    connected_in_another_way_and_every_other_word:
        [r#""Connected""#, r#""connected ""#, r#""connectivity_issue""#, r#""disconnected""#, r#""unidirectional_incoming""#, r#""""#, "1", "true", "null"]
            .map(|word| after(r#""connected","owner":{"rid":"~11"#, &format!(r#"{word},"owner":{{"rid":"~11"#)))
            => [[DESK_UNKNOWN, BED, PLUG]; 9];
    no_line_about_a_connection_two_lines_and_one_of_another_type:
        after(r#"{"rid":"~11","rtype":"device"},"id":"~31""#, r#"{"rid":"~14","rtype":"device"},"id":"~31""#) => [DESK_UNKNOWN, BED, PLUG],
        after(r#"{"rid":"~11","rtype":"device"},"id":"~31""#, r#"{"rid":"~11","rtype":"room"},"id":"~31""#) => [DESK_UNKNOWN, BED, PLUG],
        ["connected", "disconnected"].map(|word| after(r#"{"status":"connected","owner":{"rid":"~11""#, &format!(
            r#"{{"status":"{word}","owner":{{"rid":"~11","rtype":"device"}}}},{{"status":"connected","owner":{{"rid":"~11""#)))
            => [[DESK_UNKNOWN, BED, PLUG]; 2],
        after(r#""~31","type":"zigbee_connectivity""#, r#""~31","type":"light""#) => [DESK_UNKNOWN, BED, PLUG];
    on_is_a_text_and_on_is_missing:
        [r#""on":{"on":"true"}"#, r#""on":{}"#, r#""on":true"#, r#""off":{"on":true}"#, r#""on":{"on":1}"#]
            .map(|on| after(r#""on":{"on":true},"dimming""#, &format!(r#"{on},"dimming""#))) => [[DESK_UNKNOWN, BED, PLUG]; 5];
    dimming_is_there_without_a_brightness:
        after(r#""brightness":42.5,"#, "") => [DESK_WITHOUT_BRIGHTNESS, BED, PLUG],
        after(r#"{"brightness":100.0}"#, "{}") => [DESK, "~02 ~12 ~21 Bed SurelyALamp dims Off -", PLUG],
        // What is no object is no dimming.
        after(r#"{"brightness":100.0}"#, "[100.0]") => [DESK, "~02 ~12 ~21 Bed SurelyALamp fixed Off -", PLUG];
    a_brightness_of_100_01_and_of_minus_1_and_the_last_right_ones:
        ["100.01", "-1", r#""42.5""#, "655.36", "697.86", "4250000"].map(|it| after("42.5", it)) => [[DESK_WITHOUT_BRIGHTNESS, BED, PLUG]; 6],
        ["100", "0", "0.394"].map(|it| after("42.5", it)[0].rsplit(' ').next().unwrap().to_string()) => ["10000", "0", "39"];
    the_lowest_brightness_that_cannot_be:
        ["100.01", "-0.2", "\"0.2\"", "655.56"].map(|it| after("0.2", it)[0].clone()) => ["~01 ~11 ~21 Desk SurelyALamp dims On 4250"; 4],
        after("0.2", "100")[0] => DESK.replace("dims>20", "dims>10000");
    the_same_lamp_twice_with_different_values:
        after(r#"{"id":"~02","#, r#"{"id":"~01","owner":{"rid":"~11","rtype":"device"},"on":{"on":false},"type":"light"},{"id":"~02","#) => [BED, PLUG, "2 left out"],
        // It is the same lamp also if only one of the two lines is right.
        after(r#"{"id":"~02","#, r#"{"id":"~01"},{"id":"~02","#) => [BED, PLUG, "2 left out"];
    a_lamp_whose_number_is_no_uuid:
        ["~0", "~011", "~0A", "~0g", "", " ~01", "00000000_0000-4000-8000-000000000001", "0000000-00000-4000-8000-000000000001"]
            .map(|id| after(r#""id":"~01""#, &format!(r#""id":"{id}""#))) => [[BED, PLUG, "1 left out"]; 8],
        ["1", "null", "[]"].map(|id| after(r#""id":"~01""#, &format!(r#""id":{id}"#))) => [[BED, PLUG, "1 left out"]; 3];
    a_lamp_that_belongs_to_no_device:
        after(r#""owner":{"rid":"~11","rtype":"device"},"on""#, r#""on""#) => [BED, PLUG, "1 left out"],
        after(r#""~11","rtype":"device"},"on""#, r#""~11","rtype":"room"},"on""#) => [BED, PLUG, "1 left out"],
        after(r#""~11","rtype":"device"},"on""#, r#""11","rtype":"device"},"on""#) => [BED, PLUG, "1 left out"],
        // Nobody knows this device, and of this one there are two.
        after(r#""~11","rtype":"device"},"on""#, r#""~14","rtype":"device"},"on""#) => [BED, PLUG, "1 left out"],
        after(r#"{"id":"~12","product_data""#, r#"{"id":"~11","type":"device"},{"id":"~12","product_data""#) => [BED, PLUG, "1 left out"];
    a_line_in_the_answer_about_lamps_that_is_something_else:
        after(r#""archetype":"plug"},"type":"light""#, r#""archetype":"plug"},"type":"button""#) => [BED, PLUG, "1 left out"],
        after(r#"{"id":"~02","#, r#"null,7,{"id":"~02","#) => [DESK, BED, PLUG, "2 left out"];
    several_lamps_in_one_device:
        after(r#""~12","rtype":"device"},"on""#, r#""~11","rtype":"device"},"on""#)
            => [DESK, "~02 ~11 ~21 Desk SurelyALamp dims Off 10000", PLUG];
    a_room_that_names_a_device_that_is_not_there:
        after(r#"[{"rid":"~11""#, r#"[{"rid":"~14","rtype":"device"},{"rid":"~11""#) => [DESK, BED, PLUG];
    a_device_in_two_rooms:
        after(r#"{"id":"~21""#, r#"{"id":"~22","children":[{"rid":"~11","rtype":"device"}],"type":"room"},{"id":"~21""#) => [DESK_WITHOUT_ROOM, BED, PLUG];
    a_zone_that_looks_like_a_room:
        after(r#"{"id":"~21""#, r#"{"id":"~22","children":[{"rid":"~11","rtype":"device"}],"type":"zone"},{"id":"~21""#) => [DESK, BED, PLUG],
        after(r#""type":"room""#, r#""type":"zone""#) => [DESK_WITHOUT_ROOM, "~02 ~12 - Bed SurelyALamp dims Off 10000", PLUG];
    a_room_without_a_right_number_and_a_child_that_is_no_device:
        after(r#"{"id":"~21""#, r#"{"id":"21""#) => [DESK_WITHOUT_ROOM, "~02 ~12 - Bed SurelyALamp dims Off 10000", PLUG],
        after(r#"[{"rid":"~11","rtype":"device""#, r#"[{"rid":"~11","rtype":"light""#) => [DESK_WITHOUT_ROOM, BED, PLUG];
    a_name_is_handed_on_as_it_is:
        ["", "plug", "Steckdose Büro", "Işık \\\"1\\\"\\n", "💡"].map(|name| after("\"Desk\"", &format!("\"{name}\""))[0].clone())
            => ["", "plug", "Steckdose Büro", "Işık \"1\"\n", "💡"].map(|name| DESK.replace("Desk", name)),
        after("\"Desk\"", "7")[0] => DESK.replace("Desk", "-");
    a_plug_is_never_a_lamp:
        [("\"plug\"", "\"table_shade\""), ("\"sultan_bulb\"", "\"plug\""), ("null", "\"plug\"")].map(|(maker, person)| kind_of(maker, person)) => ["Plug"; 3];
    what_nobody_knows_is_not_surely_a_lamp:
        ["null", "\"unknown_archetype\"", "\"Plug\"", "\"heater\"", "\"bridge_v2\"", "\"\"", "[]"].map(|maker| kind_of(maker, "\"table_shade\"")) => ["NobodyKnows"; 7],
        ["null", "\"unknown_archetype\"", "\"heater\""].map(|person| kind_of("\"sultan_bulb\"", person)) => ["SurelyALamp"; 3];
    an_answer_of_the_first_version_of_the_interface:
        [r#"{"1":{"state":{"on":true,"bri":254,"reachable":true},"type":"Extended color light","name":"Desk"}}"#,
            r#"[{"error":{"type":1,"address":"/","description":"unauthorized user"}}]"#].map(|light| {
            let [_, device, room, connection] = texts();
            look(&[light.to_string(), device, room, connection], 3)
        }).map(|home| (home.lamps.is_none(), home.missing.light, home.missing.device)) => [(true, true, false); 2];
}

/// Each of the four, each pair, and all other ways too. An answer can be missing for many reasons, and all are the same.
#[test]
fn every_answer_missing_alone_and_in_every_pair() {
    let (texts, whole) = (texts(), look(&texts(), 3));
    let bad = |bytes: &'static str| Answer { bytes: bytes.as_bytes(), good_connection: true, new_enough: true };
    for reason in 0..11 {
        for missing in (0..16).map(|ways| [1, 2, 4, 8].map(|one| ways & one > 0)) {
            let mut answers = texts.each_ref().map(good);
            for (answer, is_missing) in answers.iter_mut().zip(missing) {
                let right = str::from_utf8(answer.bytes).unwrap();
                if is_missing {
                    match reason {
                        0 => answer.good_connection = false,
                        1 => answer.new_enough = false,
                        2 => answer.bytes = &answer.bytes[..answer.bytes.len() - 1],
                        3 => *answer = bad(right.replacen("[]", r#"[{"description":"x"}]"#, 1).leak()),
                        4 => *answer = bad(right.replacen(r#""errors":[],"#, "", 1).leak()),
                        5 => *answer = bad(right.replacen(r#""errors":[]"#, r#""errors":null"#, 1).leak()),
                        _ => *answer = bad(["", "{}", "[]", r#"{"errors":[]}"#, r#"{"errors":[],"data":{}}"#][reason - 6]),
                    }
                }
            }
            let [light, device, room, zigbee_connectivity] = answers;
            let home = home(Four { light, device, room, zigbee_connectivity }, 3);
            assert_eq!([home.missing.light, home.missing.device, home.missing.room, home.missing.zigbee_connectivity], missing);
            let mut lamps = whole.lamps.clone().unwrap();
            for it in &mut lamps {
                if missing[1] { (it.name, it.kind) = (None, NobodyKnows); }
                if missing[2] { it.room = None; }
                if missing[3] { (it.power, it.brightness) = (Unknown, None); }
            }
            assert_eq!(home.lamps, if missing[0] { None } else { Some(lamps) });
            assert_eq!((home.left_out, home.more_than_the_screens_take), (0, false));
        }
    }
}

/// So many lamps, each in a device of its own, with five of them in a room.
fn many(lamps: usize) -> [String; 4] {
    let list = |all: usize, line: &dyn Fn(usize) -> String| format!(r#"{{"errors":[],"data":[{}]}}"#, (0..all).map(line).collect::<Vec<_>>().join(","));
    let id = |kind: usize, it: usize| format!("00000000-0000-4000-8000-{kind}{it:011}");
    let device = |it| format!(r#"{{"rid":"{}","rtype":"device"}}"#, id(1, it));
    [
        list(lamps, &|it| format!(r#"{{"id":"{}","owner":{},"on":{{"on":{}}},"type":"light"}}"#, id(0, it), device(it), it % 2 == 0)),
        list(lamps, &|it| format!(r#"{{"id":"{}","metadata":{{"name":"{it}"}},"type":"device"}}"#, id(1, it))),
        list(lamps.div_ceil(5), &|room| {
            let children: Vec<_> = (room * 5..lamps.min(room * 5 + 5)).map(device).collect();
            format!(r#"{{"id":"{}","children":[{}],"type":"room"}}"#, id(2, room), children.join(","))
        }),
        list(lamps, &|it| format!(r#"{{"owner":{},"status":"connected","type":"zigbee_connectivity"}}"#, device(it))),
    ]
}

#[test]
fn three_hundred_lamps_are_more_than_the_screens_take() {
    for (screens_take, too_many) in [(299, true), (300, false), (0, true), (usize::MAX, false)] {
        let home = look(&many(300), screens_take);
        let lamps = home.lamps.as_ref().unwrap();
        assert_eq!((lamps.len(), home.left_out, home.more_than_the_screens_take), (300, 0, too_many));
        for (at, lamp) in lamps.iter().enumerate() {
            assert!(lamp.number.ends_with(&format!("0{at:011}")) && lamp.device.ends_with(&format!("1{at:011}")));
            assert!(lamp.room.as_ref().unwrap().ends_with(&format!("2{:011}", at / 5)) && lamp.name == Some(at.to_string()));
            assert_eq!(lamp.power, if at % 2 == 0 { On } else { Off });
        }
    }
}
