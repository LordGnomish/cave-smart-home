use decisions::hue::{Four, Home, Kind, Lamp, Power};
use hue_reader::things::{HERE, Things, Why, Word};

const EXAMPLE: &str =
    r#"{"things": [{"thing": "lamp-1", "lamp": "a0000000-0000-4000-8000-000000000001"}]}"#;
const LAMP_1: &str = "a0000000-0000-4000-8000-000000000001";
const LAMP_2: &str = "a0000000-0000-4000-8000-000000000002";
const LAMP_3: &str = "a0000000-0000-4000-8000-000000000003";
const LAMP_4: &str = "a0000000-0000-4000-8000-000000000004";
const SECRET_THING: &str = "ownerlamp";

fn lamp_number(n: usize) -> String {
    format!("a0000000-0000-4000-8000-{n:012}")
}

fn entry(thing: &str, number: &str) -> String {
    format!(r#"{{"thing":"{thing}","lamp":"{number}"}}"#)
}

fn document(size: usize) -> String {
    let entries = (1..=size)
        .map(|n| entry(&format!("lamp-{n}"), &lamp_number(n)))
        .collect::<Vec<_>>()
        .join(",");
    format!(r#"{{"things":[{entries}]}}"#)
}

fn lamp(number: &str, kind: Kind, power: Power, brightness: Option<u16>) -> Lamp {
    Lamp {
        number: number.to_owned(),
        device: "device".to_owned(),
        room: None,
        name: None,
        kind,
        dimmable: brightness.is_some(),
        lowest: None,
        power,
        brightness,
    }
}

fn home(lamps: Option<Vec<Lamp>>) -> Home {
    let light = lamps.is_none();
    Home {
        missing: Four { light, device: false, room: false, zigbee_connectivity: false },
        lamps,
        left_out: 0,
        more_than_the_screens_take: false,
    }
}

fn home_with(lamps: Vec<Lamp>) -> Home {
    home(Some(lamps))
}

fn no_answer() -> Home {
    home(None)
}

fn two_things() -> Things {
    Things::read(&document(2)).expect("the generated two-entry list is valid")
}

fn read_count(case: &str, text: &str) -> usize {
    let things = Things::read(text).unwrap_or_else(|error| panic!("case {case}: {error}"));
    things.says(&no_answer(), 0).len()
}

fn refusal(case: &str, text: &str, place: &str) -> String {
    let error = match Things::read(text) {
        Err(error) => error,
        Ok(_) => panic!("case {case}: the input was accepted"),
    };
    assert!(error.starts_with(place), "case {case}: wrong place in {error:?}");
    // The test inputs have no escaped quotes. Every quoted value of at least eight
    // ASCII signs is treated as owner-written text; none of its eight-sign pieces
    // may occur in the refusal.
    for piece in text.split('"').skip(1).step_by(2) {
        if piece.len() < 8 || !piece.is_ascii() {
            continue;
        }
        for part in piece.as_bytes().windows(8) {
            let part = std::str::from_utf8(part).expect("the piece is ASCII");
            assert!(!error.contains(part), "case {case}: refusal leaks {part:?}: {error}");
        }
    }
    error
}

fn has_limit_reason(error: &str) -> bool {
    let error = error.to_lowercase();
    error.contains("more") || error.contains("limit") || error.contains("takes")
}

fn json_line(json: &str) -> String {
    format!("{json}\n")
}

#[test]
fn reads_example_and_size_boundaries() {
    assert_eq!(read_count("example", EXAMPLE), 1, "case example");
    assert_eq!(read_count("one entry", &document(1)), 1, "case one entry");
    assert_eq!(read_count("256 entries", &document(256)), 256, "case 256 entries");
    refusal("empty list", &document(0), "things");
    let error = refusal("257 entries", &document(257), "things");
    assert!(has_limit_reason(&error), "case 257 entries: {error}");
    let white = |size: usize| format!("{}{}", document(1), " ".repeat(size - document(1).len()));
    assert_eq!(read_count("65536 bytes", &white(65_536)), 1, "case 65536 bytes");
    let error = refusal("65537 bytes", &white(65_537), "things");
    assert!(has_limit_reason(&error), "case 65537 bytes: {error}");
}

#[test]
fn refuses_missing_extra_wrong_null_and_repeated_fields() {
    let good = entry(SECRET_THING, LAMP_1);
    let wrap = |body: String| format!(r#"{{"things":[{body}]}}"#);
    let cases = vec![
        ("things missing", "{}".to_owned(), "things"),
        ("top-level field too many", format!(r#"{{"things":[{good}],"extra":0}}"#), "things"),
        ("things another kind", r#"{"things":1}"#.to_owned(), "things"),
        ("things null", r#"{"things":null}"#.to_owned(), "things"),
        ("things repeated", format!(r#"{{"things":[{good}],"things":[{good}]}}"#), "things"),
        ("thing missing", wrap(format!(r#"{{"lamp":"{LAMP_1}"}}"#)), "things[0]"),
        ("lamp missing", wrap(format!(r#"{{"thing":"{SECRET_THING}"}}"#)), "things[0]"),
        (
            "entry field too many",
            wrap(format!(r#"{{"thing":"{SECRET_THING}","lamp":"{LAMP_1}","extra":0}}"#)),
            "things[0]",
        ),
        ("thing another kind", wrap(format!(r#"{{"thing":1,"lamp":"{LAMP_1}"}}"#)), "things[0]"),
        (
            "lamp another kind",
            wrap(format!(r#"{{"thing":"{SECRET_THING}","lamp":1}}"#)),
            "things[0]",
        ),
        ("thing null", wrap(format!(r#"{{"thing":null,"lamp":"{LAMP_1}"}}"#)), "things[0]"),
        ("lamp null", wrap(format!(r#"{{"thing":"{SECRET_THING}","lamp":null}}"#)), "things[0]"),
        (
            "thing field repeated",
            wrap(format!(r#"{{"thing":"{SECRET_THING}","thing":"other","lamp":"{LAMP_1}"}}"#)),
            "things",
        ),
        (
            "lamp field repeated",
            wrap(format!(r#"{{"thing":"{SECRET_THING}","lamp":"{LAMP_1}","lamp":"{LAMP_2}"}}"#)),
            "things",
        ),
        ("entry is a list", wrap("[]".to_owned()), "things[0]"),
        ("entry is null", wrap("null".to_owned()), "things[0]"),
    ];
    for (name, text, place) in cases {
        refusal(name, &text, place);
    }
}

#[test]
fn refuses_non_objects_and_distinguishes_reader_failures() {
    for (name, text) in [("list", "[]"), ("number", "7"), ("null", "null"), ("nothing", "")] {
        refusal(name, text, "things");
    }
    let syntax = refusal("cut off", r#"{"things":["#, "things");
    let limited = refusal("reader list limit", &document(257), "things");
    let repeated = refusal("reader repeated key", r#"{"things":[],"things":[]}"#, "things");
    assert!(syntax.to_lowercase().contains("json"), "case cut off: {syntax}");
    assert!(has_limit_reason(&limited), "case reader list limit: {limited}");
    let reason = repeated.to_lowercase();
    assert!(
        reason.contains("twice") || reason.contains("duplicate"),
        "case repeated key: {repeated}"
    );
    assert_ne!(syntax, limited, "syntax and limit refusals must have different reasons");
    assert_ne!(syntax, repeated, "syntax and repeated-key refusals must have different reasons");
    assert_ne!(limited, repeated, "limit and repeated-key refusals must have different reasons");
}

#[test]
fn enforces_thing_id_boundaries_and_alphabet() {
    let valid = [
        ("one sign", "a".to_owned()),
        ("64 signs", "a".repeat(64)),
        ("all allowed signs and digit first", "9.a_b-c".to_owned()),
    ];
    for (name, id) in valid {
        assert_eq!(read_count(name, &document_with(&id, LAMP_1)), 1, "case {name}");
    }
    let invalid = [
        ("65 signs", "a".repeat(65)),
        ("large letter", "Lamp-1".to_owned()),
        ("point first", ".lamp".to_owned()),
        ("empty", String::new()),
        ("underscore first", "_lamp".to_owned()),
        ("hyphen first", "-lamp".to_owned()),
        ("space", "lamp 1".to_owned()),
        ("other punctuation", "lamp/1".to_owned()),
    ];
    for (name, id) in invalid {
        refusal(name, &document_with(&id, LAMP_1), "things[0]");
    }
}

fn document_with(thing: &str, number: &str) -> String {
    format!(r#"{{"things":[{}]}}"#, entry(thing, number))
}

#[test]
fn enforces_lamp_number_shape() {
    for (name, number) in [
        ("example", LAMP_1),
        ("all hexadecimal letters", "abcdefab-cdef-4abc-8def-abcdefabcdef"),
        ("no version or variant requirement", "ffffffff-ffff-ffff-ffff-ffffffffffff"),
    ] {
        assert_eq!(read_count(name, &document_with(SECRET_THING, number)), 1, "case {name}");
    }
    let mut misplaced = LAMP_1.as_bytes().to_vec();
    misplaced.swap(7, 8);
    let misplaced = String::from_utf8(misplaced).expect("the number remains ASCII");
    let invalid = [
        ("35 signs", LAMP_1[..35].to_owned()),
        ("37 signs", format!("{LAMP_1}0")),
        ("large letter", LAMP_1.replacen('a', "A", 1)),
        ("g", LAMP_1.replacen('a', "g", 1)),
        ("hyphen at another place", misplaced),
        ("no hyphens", LAMP_1.replace('-', "0")),
    ];
    for (name, number) in invalid {
        refusal(name, &document_with(SECRET_THING, &number), "things[0]");
    }
}

#[test]
fn refuses_repeated_thing_and_lamp_numbers() {
    let repeated_thing = format!(
        r#"{{"things":[{},{}]}}"#,
        entry("same-thing", LAMP_1),
        entry("same-thing", LAMP_2)
    );
    refusal("thing twice", &repeated_thing, "things[1]");
    let repeated_lamp = format!(
        r#"{{"things":[{},{}]}}"#,
        entry("first-thing", LAMP_1),
        entry("second-thing", LAMP_1)
    );
    refusal("lamp twice", &repeated_lamp, "things[1]");
}

#[test]
fn refusal_places_are_zero_based_and_owner_text_stays_out() {
    let entries = [
        entry("first", LAMP_1),
        entry("second", LAMP_2),
        entry("third", LAMP_3),
        entry("owner name", LAMP_4),
    ]
    .join(",");
    let text = format!(r#"{{"things":[{entries}]}}"#);
    let error = refusal("fourth entry", &text, "things[3]");
    assert!(!error.contains("owner na"), "case fourth entry: {error}");
}

#[test]
fn silent_without_lamp_answer_or_match() {
    let things = two_things();
    let expected = vec![
        Word::Doubt { thing: "lamp-1".to_owned(), at: 5050, why: Why::Silent },
        Word::Doubt { thing: "lamp-2".to_owned(), at: 5050, why: Why::Silent },
    ];
    let homes = [
        ("no answer", no_answer()),
        ("empty lamp list", home_with(vec![])),
        ("only another number", home_with(vec![lamp(LAMP_3, Kind::SurelyALamp, Power::On, None)])),
    ];
    for (name, home) in homes {
        assert_eq!(things.says(&home, 5050), expected, "case {name}");
    }
}

#[test]
fn says_table_covers_every_kind_power_and_brightness() {
    let things = Things::read(EXAMPLE).expect("the example is valid");
    for kind in [Kind::SurelyALamp, Kind::Plug, Kind::NobodyKnows] {
        for power in [Power::Unknown, Power::Off, Power::On] {
            for brightness in [None, Some(0), Some(4250), Some(10_000)] {
                let name = format!("{kind:?}, {power:?}, brightness {brightness:?}");
                let expected = if kind == Kind::Plug {
                    Word::Doubt { thing: "lamp-1".to_owned(), at: 1200, why: Why::Unfit }
                } else if kind != Kind::SurelyALamp || power == Power::Unknown {
                    Word::Doubt { thing: "lamp-1".to_owned(), at: 1200, why: Why::Silent }
                } else {
                    Word::Report {
                        thing: "lamp-1".to_owned(),
                        at: 1200,
                        holds: 90,
                        on: power == Power::On,
                        brightness,
                    }
                };
                let home = home_with(vec![lamp(LAMP_1, kind, power, brightness)]);
                assert_eq!(things.says(&home, 1200), vec![expected], "case {name}");
            }
        }
    }
}

#[test]
fn emits_only_listed_things_in_list_order() {
    let text = format!(r#"{{"things":[{},{}]}}"#, entry("lamp-2", LAMP_2), entry("lamp-1", LAMP_1));
    let things = Things::read(&text).expect("the reversed list is valid");
    let mut third = lamp(LAMP_3, Kind::SurelyALamp, Power::On, Some(1));
    third.name = Some("unlisted-lamp".to_owned());
    let home = home_with(vec![
        lamp(LAMP_1, Kind::SurelyALamp, Power::On, Some(4250)),
        third,
        lamp(LAMP_2, Kind::SurelyALamp, Power::Off, None),
    ]);
    let words = things.says(&home, 77);
    let expected = vec![
        Word::Report { thing: "lamp-2".to_owned(), at: 77, holds: 90, on: false, brightness: None },
        Word::Report {
            thing: "lamp-1".to_owned(),
            at: 77,
            holds: 90,
            on: true,
            brightness: Some(4250),
        },
    ];
    assert_eq!(&words, &expected, "two things in list order, not bridge order");
    let lines = words.iter().map(Word::line).collect::<String>();
    let visible = format!("{words:?}{lines}");
    assert!(!visible.contains(LAMP_3), "the third lamp number escaped into the words");
    assert!(!visible.contains("unlisted-lamp"), "the third lamp name escaped into the words");
}

#[test]
fn lines_are_exact_and_serde_json_reads_the_same_values() {
    fn word_traits<T: Clone + Eq + std::fmt::Debug>() {}
    fn why_traits<T: Copy + Clone + Eq + std::fmt::Debug>() {}
    word_traits::<Word>();
    why_traits::<Why>();
    let copied = Why::Silent;
    let still_copy = copied;
    assert_eq!(copied, still_copy);

    let cases = vec![
        (
            "report on",
            Word::Report {
                thing: "lamp-1".into(),
                at: 1200,
                holds: 90,
                on: true,
                brightness: Some(4250),
            },
            json_line(
                r#"{"word":"report","thing":"lamp-1","at":1200,"holds":90,"on":true,"brightness":4250}"#,
            ),
        ),
        (
            "report off",
            Word::Report {
                thing: "lamp-2".into(),
                at: 1200,
                holds: 90,
                on: false,
                brightness: None,
            },
            json_line(
                r#"{"word":"report","thing":"lamp-2","at":1200,"holds":90,"on":false,"brightness":null}"#,
            ),
        ),
        (
            "silent",
            Word::Doubt { thing: "lamp-3".into(), at: 1200, why: Why::Silent },
            json_line(r#"{"word":"doubt","thing":"lamp-3","at":1200,"why":"silent"}"#),
        ),
        (
            "unfit",
            Word::Doubt { thing: "lamp-3".into(), at: 1200, why: Why::Unfit },
            json_line(r#"{"word":"doubt","thing":"lamp-3","at":1200,"why":"unfit"}"#),
        ),
        (
            "at zero",
            Word::Report {
                thing: "lamp-1".into(),
                at: 0,
                holds: 90,
                on: false,
                brightness: Some(0),
            },
            json_line(
                r#"{"word":"report","thing":"lamp-1","at":0,"holds":90,"on":false,"brightness":0}"#,
            ),
        ),
        (
            "large at report",
            Word::Report {
                thing: "lamp-2".into(),
                at: 9007199254740991,
                holds: 90,
                on: true,
                brightness: Some(10_000),
            },
            json_line(
                r#"{"word":"report","thing":"lamp-2","at":9007199254740991,"holds":90,"on":true,"brightness":10000}"#,
            ),
        ),
        (
            "large at doubt",
            Word::Doubt { thing: "lamp-3".into(), at: 9007199254740991, why: Why::Silent },
            json_line(r#"{"word":"doubt","thing":"lamp-3","at":9007199254740991,"why":"silent"}"#),
        ),
    ];
    for (name, word, expected) in cases {
        assert_eq!(word.clone(), word, "case {name}: clone and equality");
        let line = word.line();
        assert_eq!(line, expected, "case {name}: bytes differ");
        let parsed: serde_json::Value =
            serde_json::from_str(&line).unwrap_or_else(|error| panic!("case {name}: {error}"));
        match &word {
            Word::Report { thing, at, holds, on, brightness } => {
                assert_eq!(parsed["word"].as_str(), Some("report"), "case {name}");
                assert_eq!(parsed["thing"].as_str(), Some(thing.as_str()), "case {name}");
                assert_eq!(parsed["at"].as_u64(), Some(*at), "case {name}");
                assert_eq!(parsed["holds"].as_u64(), Some(u64::from(*holds)), "case {name}");
                assert_eq!(parsed["on"].as_bool(), Some(*on), "case {name}");
                assert_eq!(
                    parsed["brightness"].as_u64(),
                    (*brightness).map(u64::from),
                    "case {name}"
                );
            }
            Word::Doubt { thing, at, why } => {
                let why = match *why {
                    Why::Silent => "silent",
                    Why::Unfit => "unfit",
                };
                assert_eq!(parsed["word"].as_str(), Some("doubt"), "case {name}");
                assert_eq!(parsed["thing"].as_str(), Some(thing.as_str()), "case {name}");
                assert_eq!(parsed["at"].as_u64(), Some(*at), "case {name}");
                assert_eq!(parsed["why"].as_str(), Some(why), "case {name}");
            }
        }
    }
    assert_eq!(HERE, "{\"word\":\"here\"}\n", "HERE bytes");
}

#[test]
fn not_there_counts_only_missing_numbers() {
    let things = two_things();
    let cases = [
        (
            "none missing, even for a plug",
            home_with(vec![
                lamp(LAMP_1, Kind::Plug, Power::Unknown, None),
                lamp(LAMP_2, Kind::SurelyALamp, Power::On, None),
            ]),
            0,
        ),
        ("one missing", home_with(vec![lamp(LAMP_2, Kind::SurelyALamp, Power::On, None)]), 1),
        ("all missing", home_with(vec![]), 2),
        ("no lamp answer", no_answer(), 0),
    ];
    for (name, home, expected) in cases {
        assert_eq!(things.not_there(&home), expected, "case {name}");
    }
}

#[test]
fn debug_changes_with_count_but_hides_owner_values() {
    let one = Things::read(&document(1)).expect("one entry is valid");
    let two = Things::read(&document(2)).expect("two entries are valid");
    let one_debug = format!("{one:?}");
    let two_debug = format!("{two:?}");
    assert_ne!(one_debug, two_debug, "Debug must say how many things there are");
    for owner_text in ["lamp-1", "lamp-2", LAMP_1, LAMP_2] {
        assert!(!two_debug.contains(owner_text), "Debug leaked {owner_text:?}: {two_debug}");
    }
}
