// Made from hue/src/tests.rs by scripts/plain_rust.py. Change that file, not this one.
// SPDX-License-Identifier: Apache-2.0

use super::{Kind::*, Power::*, *};
use std::array::from_fn;

/// In the texts of these tests a ~ stands for this beginning of a number.
const LONG: &str = "00000000-0000-4000-8000-0000000000";

/// The answers of an invented home: two lamps in one room, and a plug in none. Only a device has a name and a type that count.
const ANSWERS: [&str; 4] = [
    r#"{"errors":[],"data":[{"id":"~01","type":"light","owner":{"rid":"~11","rtype":"device"},"on":{"on":true},
        "dimming":{"brightness":42.5,"min_dim_level":0.2},"metadata":{"name":"Old","archetype":"hue_bloom"}},
        {"id":"~02","type":"light","owner":{"rid":"~12","rtype":"device"},"on":{"on":false},"dimming":{"brightness":100.0}},
        {"id":"~03","type":"light","owner":{"rid":"~13","rtype":"device"},"on":{"on":true}}]}"#,
    r#"{"errors":[],"data":[{"id":"~11","type":"device","metadata":{"name":"Desk","archetype":"table_shade"},"product_data":{"product_archetype":"sultan_bulb"}},
        {"id":"~12","type":"device","metadata":{"name":"Bed","archetype":"hue_go"},"product_data":{"product_archetype":"hue_go"}},
        {"id":"~13","type":"device","metadata":{"name":"Lamp","archetype":"floor_shade"},"product_data":{"product_archetype":"plug"}}]}"#,
    r#"{"errors":[],"data":[{"id":"~21","type":"room","children":[{"rid":"~11","rtype":"device"},{"rid":"~12","rtype":"device"}]}]}"#,
    r#"{"errors":[],"data":[{"id":"~31","type":"zigbee_connectivity","status":"connected","owner":{"rid":"~11","rtype":"device"}},
        {"id":"~32","type":"zigbee_connectivity","status":"connected","owner":{"rid":"~12","rtype":"device"}},
        {"id":"~33","type":"zigbee_connectivity","status":"connected","owner":{"rid":"~13","rtype":"device"}}]}"#,
];

/// All that comes out of them: the beginning, three lamps and the end.
const HOME: [&str; 5] = [
    r#"Home { missing: Four { light: false, device: false, room: false, zigbee_connectivity: false }, lamps: Some(["#,
    r#"Lamp { number: "~01", device: "~11", room: Some("~21"), name: Some("Desk"), kind: SurelyALamp, dimmable: true, lowest: Some(20), power: On, brightness: Some(4250) }, "#,
    r#"Lamp { number: "~02", device: "~12", room: Some("~21"), name: Some("Bed"), kind: SurelyALamp, dimmable: true, lowest: None, power: Off, brightness: Some(10000) }, "#,
    r#"Lamp { number: "~03", device: "~13", room: None, name: Some("Lamp"), kind: Plug, dimmable: false, lowest: None, power: On, brightness: None }"#,
    r#"]), left_out: 0, more_than_the_screens_take: false }"#,
];

/// Puts something else in the place of one part, which stands there exactly once.
fn with(text: &str, old: &str, new: &str) -> String {
    assert_eq!(text.matches(old).count(), 1, "{old}");
    text.replace(old, new)
}

/// What comes out of four texts. Each has a yes or no for its connection, and one for its age.
fn look(texts: &[String; 4], marks: [(bool, bool); 4], screens_take: usize) -> Home {
    let [light, device, room, zigbee_connectivity] = from_fn(|at| Answer { bytes: texts[at].as_bytes(), good_connection: marks[at].0, new_enough: marks[at].1 });
    home(Four { light, device, room, zigbee_connectivity }, screens_take)
}

/// What comes out if something else stands between the two bars. It is the same for all that is tried there.
fn after(place: &str, tried: &[&str]) -> String {
    let [before, old, behind] = place.split('|').collect::<Vec<_>>()[..] else { panic!("two bars") };
    let mut all: Vec<_> = tried.iter().map(|new| {
        let answers = with(&ANSWERS.join("\n\n"), &[before, old, behind].concat(), &[before, new, behind].concat()).replace('~', LONG);
        let answers = from_fn(|at| answers.split("\n\n").nth(at).unwrap().to_string());
        format!("{:?}", look(&answers, [(true, true); 4], 3)).replace(LONG, "~")
    }).collect();
    all.dedup();
    assert_eq!(all.len(), 1, "{all:#?}");
    all.remove(0)
}

/// What has to come out: this one change, and all the rest as before.
fn but(old: &str, new: &str) -> String { with(&HOME.concat(), old, new) }
fn unknown() -> String { but("On, brightness: Some(4250)", "Unknown, brightness: None") }
fn without_desk(left_out: usize) -> String { with(&but(HOME[1], ""), "left_out: 0", &format!("left_out: {left_out}")) }
fn desk_is(kind: &str) -> String { but(r#""Desk"), kind: SurelyALamp"#, &format!(r#""Desk"), kind: {kind}"#)) }

/// Whether nothing is made up if something else comes instead of one answer, of two, and of more.
fn is_missing(instead: impl Fn(&str) -> String, good_connection: bool, new_enough: bool) -> bool {
    let answers = ANSWERS.map(|it| it.replace('~', LONG));
    (0..16).all(|some| {
        let gone: [bool; 4] = from_fn(|at| some >> at & 1 == 1);
        let mut right = look(&answers, [(true, true); 4], 3);
        right.missing = Four { light: gone[0], device: gone[1], room: gone[2], zigbee_connectivity: gone[3] };
        for it in right.lamps.iter_mut().flatten() {
            if gone[1] { (it.name, it.kind) = (None, NobodyKnows); }
            if gone[2] { it.room = None; }
            if gone[3] { (it.power, it.brightness) = (Unknown, None); }
        }
        if gone[0] { right.lamps = None; }
        let now = from_fn(|at| if gone[at] { instead(&answers[at]) } else { answers[at].clone() });
        look(&now, gone.map(|gone| if gone { (good_connection, new_enough) } else { (true, true) }), 3) == right
    })
}

/// Each example is what is asked, and what the answer has to be.
macro_rules! examples {
    ($($name:ident: $($asked:expr => $answer:expr),+;)+) => { $(#[test] fn $name() { $(assert_eq!($asked, $answer);)+ })+ };
}

examples! {
    what_is_right_comes_out_as_it_is_also_with_two_lamps_in_one_device:
        after(r#""name":"|Old|""#, &["Old", "Bed"]) => HOME.concat(),
        after(r#""type":"light","owner":{"rid":"|~12|""#, &["~11"]) => with(&but("~12", "~11"), "Bed", "Desk");
    every_answer_missing_alone_and_in_every_pair:
        is_missing(|_| String::new(), true, true) => true;
    an_answer_over_a_bad_connection_too_old_no_json_with_errors_or_in_another_form:
        [is_missing(|it| it.into(), false, true), is_missing(|it| it.into(), true, false)] => [true; 2],
        [("{", ""), ("[]", r#"[{"description":"x"}]"#), (r#""errors":[],"#, ""), ("[]", "null"), ("data", "date"), (r#"a":["#, r#"a":{},"x":["#)]
            .map(|(old, new)| is_missing(|it| it.replacen(old, new, 1), true, true)) => [true; 6];
    an_answer_of_the_first_version_of_the_interface:
        [r#"{"1":{"state":{"on":true,"bri":254,"reachable":true},"type":"Extended color light","name":"Desk"}}"#,
            r#"[{"error":{"type":1,"address":"/","description":"unauthorized user"}}]"#].map(|it| is_missing(|_| it.into(), true, true)) => [true; 2];
    every_word_but_exactly_connected:
        after(r#"|"connected"|,"owner":{"rid":"~11"#, &[r#""Connected""#, r#""connected ""#, r#""connectivity_issue""#, r#""disconnected""#,
            r#""unidirectional_incoming""#, r#""""#, "1", "true", "null"]) => unknown();
    no_line_about_the_connection_and_two_of_them:
        after(r#""status":"connected","owner":{"rid":"|~11","rtype":"device|""#, &[r#"~14","rtype":"device"#, r#"~11","rtype":"room"#]) => unknown(),
        after(r#"{"id":"~31","type":"|zigbee_connectivity|""#, &["light"]) => unknown(),
        // The second line counts whatever it says, also if it says nothing.
        after(r#"||{"id":"~31","#, &[r#"{"type":"zigbee_connectivity","status":"connected","owner":{"rid":"~11","rtype":"device"}},"#,
            r#"{"type":"zigbee_connectivity","status":"disconnected","owner":{"rid":"~11","rtype":"device"}},"#,
            r#"{"type":"zigbee_connectivity","owner":{"rid":"~11","rtype":"device"}},"#]) => unknown();
    on_is_a_text_and_on_is_missing:
        after("|\"on\":{\"on\":true}|,\n", &[r#""on":{"on":"true"}"#, r#""on":{}"#, r#""off":{"on":true}"#, r#""on":true"#, r#""on":{"on":1}"#]) => unknown();
    dimming_is_there_without_a_brightness:
        after(r#"|"brightness":42.5,|"#, &[""]) => but("Some(4250)", "None"),
        after(r#"{|"brightness":100.0|}"#, &["", r#""min_dim_level":null"#]) => but("Some(10000)", "None"),
        after(r#"|{"brightness":100.0}|"#, &["[100.0]", "true"]) => with(&but("Some(10000)", "None"), r#""Bed"), kind: SurelyALamp, dimmable: true"#,
            r#""Bed"), kind: SurelyALamp, dimmable: false"#);
    a_brightness_of_100_01_and_of_minus_1:
        after("|42.5|", &["100.01", "-1", r#""42.5""#, "655.36", "697.86"]) => but("Some(4250)", "None"),
        ["100", "0", "0.394"].map(|it| after("|42.5|", &[it])) => ["10000", "0", "39"].map(|it| but("4250", it)),
        after("|0.2|", &["100.01", "-0.2", r#""0.2""#]) => but("Some(20)", "None"),
        after("|0.2|", &["100"]) => but("Some(20)", "Some(10000)");
    the_same_lamp_twice_with_different_values:
        // It is there twice also if only one of the two lines is right.
        after(r#"||{"id":"~02","#, &[r#"{"id":"~01","type":"light","owner":{"rid":"~11","rtype":"device"},"on":{"on":false}},"#, r#"{"id":"~01"},"#]) => without_desk(2);
    a_lamp_without_a_right_number_or_a_device:
        after(r#"|"~01"|"#, &[r#""~0""#, r#""~011""#, r#""~0A""#, r#""~0g""#, r#""""#, "1", "null", r#""00000000_0000-4000-8000-000000000001""#,
            r#""0000000-00000-4000-8000-000000000001""#]) => without_desk(1),
        after(r#""~01","type":"light",|"owner":{"rid":"~11","rtype":"device"},|"#, &["", r#""owner":{"rid":"~11","rtype":"room"},"#,
            r#""owner":{"rid":"11","rtype":"device"},"#, r#""owner":{"rid":"~14","rtype":"device"},"#]) => without_desk(1),
        // Its device stands there twice, or as something else.
        after(r#"{"id":"~11","type":"|device|""#, &[r#"device"},{"id":"~11","type":"device"#, "room"]) => without_desk(1),
        // This is no lamp, and these are not even lines.
        after(r#""~01","type":"|light|""#, &["button"]) => without_desk(1),
        after(r#"||{"id":"~02","#, &["null,7,"]) => but("left_out: 0", "left_out: 2");
    a_room_that_names_a_device_that_is_not_there:
        after(r#"[||{"rid":"~11""#, &[r#"{"rid":"~14","rtype":"device"},"#]) => HOME.concat();
    a_device_in_two_rooms:
        after(r#"||{"id":"~21""#, &[r#"{"id":"~22","type":"room","children":[{"rid":"~11","rtype":"device"}]},"#])
            => but(r#"~11", room: Some("~21")"#, r#"~11", room: None"#);
    a_zone_that_looks_like_a_room:
        after(r#"||{"id":"~21""#, &[r#"{"id":"~22","type":"zone","children":[{"rid":"~11","rtype":"device"}]},"#]) => HOME.concat(),
        after(r#""|~21","type":"room|""#, &[r#"~21","type":"zone"#, r#"21","type":"room"#]) => HOME.concat().replace(r#"Some("~21")"#, "None"),
        after(r#"[{"rid":"~11","rtype":"|device|""#, &["light"]) => but(r#"~11", room: Some("~21")"#, r#"~11", room: None"#);
    a_name_is_handed_on_as_it_is:
        ["", "plug", "Steckdose Büro", r#"Işık \"1\"\n"#].iter().all(|it| after("|Desk|", &[it]) == but("Desk", it)) => true,
        after(r#"|"Desk"|"#, &["7", "null"]) => but(r#"Some("Desk")"#, "None");
    a_plug_whatever_else_it_is_called:
        [after("|sultan_bulb|", &["plug"]), after("|table_shade|", &["plug"])] => [desk_is("Plug"), desk_is("Plug")];
    what_nobody_knows_is_not_surely_a_lamp:
        after(r#"|"sultan_bulb"|"#, &["null", r#""unknown_archetype""#, r#""Plug""#, r#""heater""#, r#""bridge_v2""#, r#""""#]) => desk_is("NobodyKnows"),
        after(r#"|"table_shade"|"#, &["null", r#""unknown_archetype""#, r#""heater""#]) => HOME.concat();
    each_type_of_a_lamp:
        after("|sultan_bulb|", &LAMPS) => HOME.concat(),
        // One wrong letter in the list makes another sum.
        LAMPS.concat().bytes().zip(1..).map(|(letter, place)| u32::from(letter) * place).sum::<u32>() => 19_732_608;
}

/// These are a hundred of our homes in one.
#[test]
fn three_hundred_lamps_are_more_than_the_screens_take() {
    let hundred = |it: &str, between: &str| {
        (0..100).map(|home| it.replace('~', &format!("{home:08}{}", &LONG[8..]))).collect::<Vec<_>>().join(between)
    };
    let answers = ANSWERS.map(|it| {
        let (start, lines) = it.split_at(r#"{"errors":[],"data":["#.len());
        start.to_string() + &hundred(lines.strip_suffix("]}").unwrap(), ",") + "]}"
    });
    for (screens_take, too_many) in [(299, "take: true"), (300, "take: false")] {
        let right = [HOME[0], &hundred(&HOME[1..4].concat(), ", "), &HOME[4].replace("take: false", too_many)].concat();
        assert_eq!(format!("{:?}", look(&answers, [(true, true); 4], screens_take)), right);
    }
}
