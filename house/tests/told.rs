//! Tests for `house::told`, written from the outside: only what is `pub` is used.

use house::heard::{Moment, Values, Why};
use house::told::{Broken, Told, Word};

/// A word of `told`, in a form that can be compared and printed: `Word` itself has no derives.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Mine {
    Report { thing: String, at: Moment, holds: u32, values: Values },
    Doubt { thing: String, at: Moment, why: Why },
}

/// What one line is expected to give: some words, or Broken.
type Expect = Result<Vec<Mine>, ()>;

fn ok(words: Vec<Mine>) -> Expect {
    Ok(words)
}

fn bad() -> Expect {
    Err(())
}

fn report(thing: &str, at: Moment, holds: u32, values: Values) -> Mine {
    Mine::Report { thing: thing.to_owned(), at, holds, values }
}

fn doubt(thing: &str, at: Moment, why: Why) -> Mine {
    Mine::Doubt { thing: thing.to_owned(), at, why }
}

/// Reads a word of `told` into a `Mine`, field by field.
fn mine(word: &Word) -> Mine {
    match word {
        Word::Report(seen) => {
            Mine::Report { thing: seen.thing.clone(), at: seen.at, holds: seen.holds, values: seen.values }
        }
        Word::Doubt { thing, at, why } => Mine::Doubt { thing: thing.clone(), at: *at, why: *why },
    }
}

/// One line through a fresh `Told`: the words it gives, or Broken.
fn one_line(line: &str) -> Expect {
    let mut bytes = line.as_bytes().to_vec();
    bytes.push(b'\n');
    let mut told = Told::new(0);
    told.takes(&bytes, 0).map(|words| words.iter().map(mine).collect()).map_err(|_| ())
}

/// The fields of an object, in the order given.
fn obj(fields: &[(&str, &str)]) -> String {
    let parts: Vec<String> = fields.iter().map(|(key, value)| format!("\"{key}\":{value}")).collect();
    format!("{{{}}}", parts.join(","))
}

/// A line with one field changed.
fn with_field(fields: &[(&str, &str)], key: &str, value: &str) -> String {
    let mut changed = fields.to_vec();
    let place = changed.iter().position(|(name, _)| *name == key).expect("the field is there");
    changed[place] = (key, value);
    obj(&changed)
}

fn lamp_line(thing: &str) -> String {
    obj(&[
        ("word", "\"report\""),
        ("thing", &format!("\"{thing}\"")),
        ("at", "1"),
        ("holds", "1"),
        ("on", "true"),
        ("brightness", "1"),
    ])
}

fn doubt_line(thing: &str, why: &str) -> String {
    obj(&[("word", "\"doubt\""), ("thing", &format!("\"{thing}\"")), ("at", "1"), ("why", &format!("\"{why}\""))])
}

fn here_line() -> String {
    obj(&[("word", "\"here\"")])
}

/// The fields of the four forms.
static LAMP: [(&str, &str); 6] =
    [("word", "\"report\""), ("thing", "\"a\""), ("at", "1"), ("holds", "1"), ("on", "true"), ("brightness", "2")];
static AIR: [(&str, &str); 7] = [
    ("word", "\"report\""),
    ("thing", "\"a\""),
    ("at", "1"),
    ("holds", "1"),
    ("temperature", "5"),
    ("humidity", "6"),
    ("co2", "7"),
];
static DOUBT: [(&str, &str); 4] = [("word", "\"doubt\""), ("thing", "\"a\""), ("at", "1"), ("why", "\"silent\"")];
static HERE: [(&str, &str); 1] = [("word", "\"here\"")];

/// Runs a table of cases: each one is one line through a fresh `Told`.
fn run_cases(cases: &[(String, String, Expect)]) {
    for (name, line, expected) in cases {
        let got = one_line(line);
        match (&got, expected) {
            (Ok(got_words), Ok(want)) => assert_eq!(got_words, want, "case {name}"),
            (Err(()), Err(())) => {}
            _ => panic!("case {name}: got {got:?}, expected {expected:?}"),
        }
    }
}

#[test]
fn the_forms_of_a_line() {
    let lamp = |on, brightness| Values::Lamp { on, brightness };
    let air = |temperature, humidity, co2| Values::Air { temperature, humidity, co2 };
    let cases = [
        (
            "a lamp, fields turned around",
            r#"{"brightness":7,"on":false,"holds":42,"at":9007199254740991,"thing":"lamp.1","word":"report"}"#,
            vec![report("lamp.1", 9_007_199_254_740_991, 42, lamp(Some(false), Some(7)))],
        ),
        (
            "a lamp, white space between the signs",
            r#"{ "word" : "report" , "thing" : "a" , "at" : 5 , "holds" : 1 , "on" : true , "brightness" : null }"#,
            vec![report("a", 5, 1, lamp(Some(true), None))],
        ),
        (
            "a lamp, on and brightness null",
            r#"{"on":null,"brightness":null,"holds":9,"at":8,"thing":"b","word":"report"}"#,
            vec![report("b", 8, 9, lamp(None, None))],
        ),
        (
            "an id with every kind of sign",
            r#"{"thing":"a.b-c_d9","word":"report","at":0,"holds":0,"on":false,"brightness":65535}"#,
            vec![report("a.b-c_d9", 0, 0, lamp(Some(false), Some(65535)))],
        ),
        (
            "air, fields turned around, below zero",
            r#"{"co2":600,"humidity":45,"temperature":-12,"holds":3,"at":77,"thing":"air-1","word":"report"}"#,
            vec![report("air-1", 77, 3, air(Some(-12), Some(45), Some(600)))],
        ),
        (
            "air, every value null",
            r#"{"word":"report","thing":"b","at":1,"holds":2,"temperature":null,"humidity":null,"co2":null}"#,
            vec![report("b", 1, 2, air(None, None, None))],
        ),
        (
            "air, the limits of the fields",
            r#"{"word":"report","thing":"c","at":3,"holds":4,"temperature":32767,"humidity":65535,"co2":0}"#,
            vec![report("c", 3, 4, air(Some(32767), Some(65535), Some(0)))],
        ),
        (
            "silent, fields turned around",
            r#"{"why":"silent","at":12,"thing":"c","word":"doubt"}"#,
            vec![doubt("c", 12, Why::Silent)],
        ),
        ("unfit", r#"{"word":"doubt","thing":"d","at":13,"why":"unfit"}"#, vec![doubt("d", 13, Why::Unfit)]),
        ("here, with every white space but the new line", " \r { \"word\"\t:\t\"here\" } \r ", vec![]),
    ];
    run_cases(&cases.map(|(name, line, words)| (name.to_owned(), line.to_owned(), ok(words))));
}

#[test]
fn the_same_bytes_in_pieces_of_every_size() {
    let lines = [lamp_line("p1"), here_line(), doubt_line("p2", "silent")];
    let all = format!("{}\n{}\n{}\n", lines[0], lines[1], lines[2]);
    let want =
        vec![report("p1", 1, 1, Values::Lamp { on: Some(true), brightness: Some(1) }), doubt("p2", 1, Why::Silent)];

    let mut told = Told::new(0);
    let seen = told.takes(all.as_bytes(), 0).expect("three right lines in one piece");
    assert_eq!(seen.iter().map(mine).collect::<Vec<_>>(), want, "three lines in one piece");

    let mut told = Told::new(0);
    let mut got: Vec<Mine> = Vec::new();
    for line in &lines {
        let bytes = format!("{line}\n");
        let seen = told.takes(bytes.as_bytes(), 0).expect("one line at a time");
        got.extend(seen.iter().map(mine));
    }
    assert_eq!(got, want, "the same bytes in single ones");

    let bytes = all.as_bytes();
    for cut in 0..=bytes.len() {
        let mut told = Told::new(0);
        let first = told.takes(&bytes[..cut], 0).expect("the first piece is right");
        let second = told.takes(&bytes[cut..], 1).expect("the second piece is right");
        let got: Vec<Mine> = first.iter().chain(second.iter()).map(mine).collect();
        assert_eq!(got, want, "cut at every place, cut = {cut}");
    }
}

#[test]
fn half_a_line_and_nothing_more() {
    let mut told = Told::new(0);
    let seen = told.takes(b"{\"word\":\"rep", 0).expect("half a line is no Broken");
    assert!(seen.is_empty(), "half a line: no word");
    let rest = b"ort\",\"thing\":\"a\",\"at\":1,\"holds\":1,\"on\":true,\"brightness\":2}\n";
    let seen = told.takes(rest, 1).expect("the line is whole now");
    let want = vec![report("a", 1, 1, Values::Lamp { on: Some(true), brightness: Some(2) })];
    assert_eq!(seen.iter().map(mine).collect::<Vec<_>>(), want, "the word of the whole line");
    let seen = told.takes(b"", 2).expect("no bytes at all");
    assert!(seen.is_empty(), "no bytes: no word and no Broken");
}

#[test]
fn fields_missing_extra_of_another_kind_null_or_twice() {
    let forms: [(&str, &[(&str, &str)]); 4] = [("lamp", &LAMP), ("air", &AIR), ("doubt", &DOUBT), ("here", &HERE)];
    let mut cases: Vec<(String, String, Expect)> = Vec::new();
    for (form, fields) in forms {
        for (skip, &(name, _)) in fields.iter().enumerate() {
            let rest: Vec<(&str, &str)> =
                fields.iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, field)| *field).collect();
            cases.push((format!("{form} without {name}"), obj(&rest), bad()));
        }
        let mut more = fields.to_vec();
        more.push(("extra", "1"));
        cases.push((format!("{form} with one field more"), obj(&more), bad()));
        let mut twice = fields.to_vec();
        twice.push(fields[0]);
        cases.push((format!("{form} with {} twice", fields[0].0), obj(&twice), bad()));
        for (i, &(key, _)) in fields.iter().enumerate() {
            let other = match key {
                "word" | "thing" | "why" => "7",
                _ => "\"x\"",
            };
            let mut changed = fields.to_vec();
            changed[i] = (key, other);
            cases.push((format!("{form} with {key} of another kind"), obj(&changed), bad()));
        }
        for (i, &(key, _)) in fields.iter().enumerate() {
            let null_is_allowed = matches!(key, "on" | "brightness" | "temperature" | "humidity" | "co2");
            if !null_is_allowed {
                let mut changed = fields.to_vec();
                changed[i] = (key, "null");
                cases.push((format!("{form} with {key} null"), obj(&changed), bad()));
            }
        }
    }
    run_cases(&cases);
}

#[test]
fn a_report_with_the_fields_of_both_kinds_or_of_neither() {
    let with = |form: &[(&str, &str)], more: &[(&str, &str)]| obj(&[form, more].concat());
    run_cases(&[
        ("a lamp and one field of the air".into(), with(&LAMP, &AIR[4..5]), bad()),
        ("a lamp and all fields of the air".into(), with(&LAMP, &AIR[4..]), bad()),
        ("air and one field of a lamp".into(), with(&AIR, &LAMP[4..5]), bad()),
        ("a report of neither kind".into(), with(&LAMP[..4], &[]), bad()),
    ]);
}

#[test]
fn words_and_shapes_that_are_not_a_form() {
    let cases: Vec<(String, String, Expect)> = vec![
        ("another word".into(), obj(&[("word", "\"hello\"")]), bad()),
        ("a word with a large letter".into(), obj(&[("word", "\"Report\"")]), bad()),
        (
            "a doubt with a large letter".into(),
            obj(&[("word", "\"Doubt\""), ("thing", "\"a\""), ("at", "1"), ("why", "\"silent\"")]),
            bad(),
        ),
        (
            "a why that is apart".into(),
            obj(&[("word", "\"doubt\""), ("thing", "\"a\""), ("at", "1"), ("why", "\"apart\"")]),
            bad(),
        ),
        ("an empty line".into(), String::new(), bad()),
        ("two objects in one line".into(), format!("{}{}", here_line(), here_line()), bad()),
        ("a list".into(), "[{\"word\":\"here\"}]".into(), bad()),
        ("an empty list".into(), "[]".into(), bad()),
        ("an object inside an object".into(), obj(&[("word", "\"here\""), ("x", "{}")]), bad()),
        ("a list inside an object".into(), obj(&[("word", "\"here\""), ("x", "[1]")]), bad()),
        ("a number alone".into(), "7".into(), bad()),
        ("a text alone".into(), "\"here\"".into(), bad()),
        ("null alone".into(), "null".into(), bad()),
    ];
    run_cases(&cases);
}

#[test]
fn numbers_that_are_not_whole_or_do_not_fit() {
    // The reader takes these as numbers, so it is told that refuses them: they are not digits only.
    let limits = decisions::json::Limits { bytes: 1024, deep: 1, values: 16, in_a_list: 1, keys: 8, in_a_text: 64 };
    for text in ["1.0", "1e3", "1E3", "-0"] {
        let document = decisions::json::read(text.as_bytes(), limits).expect("the reader takes it as a number");
        let (value, _) = decisions::json::first(&document).expect("one value");
        assert!(value.number().is_some(), "{text} is a number for the reader");
    }
    let long_text = format!("\"{}\"", "a".repeat(65));
    let too_long = decisions::json::read(long_text.as_bytes(), limits);
    assert!(matches!(too_long, Err(decisions::json::Reason::TooMuch)), "a text of 65 bytes is over the limit");

    let mut cases: Vec<(String, String, Expect)> = Vec::new();
    let mut add = |field: &str, form: &[(&str, &str)], value: &str, expected: Expect| {
        cases.push((format!("{field} = {value}"), with_field(form, field, value), expected));
    };
    let lamp = |at: Moment, holds: u32, level: u16| {
        report("a", at, holds, Values::Lamp { on: Some(true), brightness: Some(level) })
    };
    let air = |heat: i16, wet: u16, gas: u16| {
        report("a", 1, 1, Values::Air { temperature: Some(heat), humidity: Some(wet), co2: Some(gas) })
    };
    let over = ["12345678901234567890", "1.0", "1e3", "-1", "-0", "01"];
    add("at", &LAMP, "0", ok(vec![lamp(0, 1, 2)]));
    add("at", &LAMP, "9007199254740991", ok(vec![lamp(9007199254740991, 1, 2)]));
    add("at", &LAMP, "9007199254740992", bad());
    for value in over {
        add("at", &LAMP, value, bad());
    }
    add("holds", &LAMP, "0", ok(vec![lamp(1, 0, 2)]));
    add("holds", &LAMP, "4294967295", ok(vec![lamp(1, 4294967295, 2)]));
    add("holds", &LAMP, "4294967296", bad());
    for value in over {
        add("holds", &LAMP, value, bad());
    }
    add("brightness", &LAMP, "0", ok(vec![lamp(1, 1, 0)]));
    add("brightness", &LAMP, "65535", ok(vec![lamp(1, 1, 65535)]));
    add("brightness", &LAMP, "65536", bad());
    for value in over {
        add("brightness", &LAMP, value, bad());
    }
    add("temperature", &AIR, "0", ok(vec![air(0, 6, 7)]));
    add("temperature", &AIR, "32767", ok(vec![air(32767, 6, 7)]));
    add("temperature", &AIR, "-32768", ok(vec![air(-32768, 6, 7)]));
    for value in ["32768", "-32769", "12345678901234567890", "1.0", "1e3", "01"] {
        add("temperature", &AIR, value, bad());
    }
    add("humidity", &AIR, "65535", ok(vec![air(5, 65535, 7)]));
    add("humidity", &AIR, "65536", bad());
    add("humidity", &AIR, "-1", bad());
    add("co2", &AIR, "65535", ok(vec![air(5, 6, 65535)]));
    add("co2", &AIR, "65536", bad());
    add("co2", &AIR, "-0", bad());
    add("at", &DOUBT, "9007199254740991", ok(vec![doubt("a", 9007199254740991, Why::Silent)]));
    add("at", &DOUBT, "9007199254740992", bad());
    run_cases(&cases);
}

#[test]
fn ids_of_the_contract() {
    let id64 = format!("a{}", "b".repeat(63));
    let id65 = format!("a{}", "b".repeat(64));
    let mut cases: Vec<(String, String, Expect)> = Vec::new();
    cases.push((
        "an id of 64 signs".into(),
        with_field(&LAMP, "thing", &format!("\"{id64}\"")),
        ok(vec![report(&id64, 1, 1, Values::Lamp { on: Some(true), brightness: Some(2) })]),
    ));
    cases.push(("an id of 65 signs".into(), with_field(&LAMP, "thing", &format!("\"{id65}\"")), bad()));
    cases.push(("an id with a large letter".into(), with_field(&LAMP, "thing", "\"Lamp\""), bad()));
    cases.push(("an empty id".into(), with_field(&LAMP, "thing", "\"\""), bad()));
    cases.push(("an id that starts with a dash".into(), with_field(&LAMP, "thing", "\"-a\""), bad()));
    run_cases(&cases);
}

#[test]
fn bytes_that_are_not_utf8_and_signs_cut_in_two() {
    let mut told = Told::new(0);
    assert!(matches!(told.takes(b"{\"word\":\"here\"}\xff\n", 0), Err(Broken)), "a byte that is no UTF-8");
    let mut told = Told::new(0);
    let seen = told.takes(b"{\"word\":\"here\"}\xff", 0).expect("the line is not whole yet");
    assert!(seen.is_empty(), "no word and no Broken before the line is whole");
    assert!(matches!(told.takes(b"\n", 1), Err(Broken)), "the line is no UTF-8 when it is whole");

    let mut told = Told::new(0);
    assert!(matches!(told.takes(b"{\"word\":\"here\"}\x00\n", 0), Err(Broken)), "a sign 0");

    let whole: &[u8] =
        "{\"word\":\"report\",\"thing\":\"aé\",\"at\":1,\"holds\":1,\"on\":true,\"brightness\":2}\n".as_bytes();
    let cut = whole.iter().position(|&byte| byte == 0xa9).expect("the second byte of the sign é");
    let mut told = Told::new(0);
    let seen = told.takes(&whole[..cut], 0).expect("cut in the middle of a sign: no Broken yet");
    assert!(seen.is_empty(), "no word before the line is whole");
    assert!(matches!(told.takes(&whole[cut..], 1), Err(Broken)), "the line is Broken when it is whole");
    assert!(matches!(Told::new(0).takes(whole, 0), Err(Broken)), "the same line in one piece");
}

#[test]
fn a_wrong_line_stops_the_connection_for_good() {
    let mut told = Told::new(0);
    let first = format!("{}\n", lamp_line("a"));
    let seen = told.takes(first.as_bytes(), 0).expect("the first line is right");
    let want = vec![report("a", 1, 1, Values::Lamp { on: Some(true), brightness: Some(1) })];
    assert_eq!(seen.iter().map(mine).collect::<Vec<_>>(), want, "the word of the first line");
    assert_eq!(told.things(), vec!["a".to_owned()], "things after the first line");

    let mut same_bytes = format!("{}\n{}\n", lamp_line("b"), lamp_line("c"));
    same_bytes.push_str("{\"word\":\"nope\"}\n");
    assert!(
        matches!(told.takes(same_bytes.as_bytes(), 1), Err(Broken)),
        "two right lines and a wrong one in the same bytes: Broken and no word"
    );
    let again = format!("{}\n", lamp_line("d"));
    assert!(matches!(told.takes(again.as_bytes(), 2), Err(Broken)), "after that a right line: Broken again");
    assert!(matches!(told.takes(b"", 3), Err(Broken)), "whatever comes: Broken");
    assert!(matches!(told.takes(b"{\"word\":\"here\"}\n", 4), Err(Broken)), "even a here line: Broken");
    assert_eq!(told.things(), vec!["a".to_owned()], "things still names what was known before");
}

#[test]
fn things_once_in_order_and_at_most_256() {
    let mut told = Told::new(0);
    let (silent, unfit) = (doubt_line("m", "silent"), doubt_line("a", "unfit"));
    let lines = [silent, lamp_line("a"), here_line(), lamp_line("z"), unfit, lamp_line("b"), String::new()];
    let seen = told.takes(lines.join("\n").as_bytes(), 0).expect("all six lines are right");
    assert_eq!(seen.len(), 5, "the here line gives no word");
    assert_eq!(told.things(), vec!["a", "b", "m", "z"], "each thing once, in the order of the ids, byte by byte");

    let mut told = Told::new(0);
    let all: String = (0..256).map(|i| lamp_line(&format!("t{i:03}")) + "\n").collect();
    let seen = told.takes(all.as_bytes(), 0).expect("256 lines are right");
    assert_eq!(seen.len(), 256);
    let want: Vec<String> = (0..256).map(|i| format!("t{i:03}")).collect();
    assert_eq!(told.things(), want, "256 things, in order");
    let known = format!("{}\n", lamp_line("t000"));
    assert_eq!(
        told.takes(known.as_bytes(), 1).map(|words| words.len()),
        Ok(1),
        "a word about a known thing is still right"
    );
    let new = format!("{}\n", lamp_line("t256"));
    assert!(matches!(told.takes(new.as_bytes(), 2), Err(Broken)), "a word about a 257th thing is Broken");
    assert_eq!(told.things(), want, "the things stay known after a Broken");
    assert!(matches!(told.takes(known.as_bytes(), 3), Err(Broken)), "every call after: Broken");
}

#[test]
fn quiet_after_thirty_thousand() {
    let told = Told::new(1_000);
    assert!(!told.is_quiet(1_000 + 29_999), "29999 after new");
    assert!(told.is_quiet(1_000 + 30_000), "30000 after new");
    assert!(!told.is_quiet(999), "a now before it counts as the same moment");

    let mut told = Told::new(0);
    let seen = told.takes(b"{\"word\":\"he", 20_000).expect("half a line");
    assert!(seen.is_empty());
    assert!(!told.is_quiet(29_999), "half a line does not count: 29999 after new");
    assert!(told.is_quiet(30_000), "half a line does not count: 30000 after new");

    let mut told = Told::new(0);
    told.takes(format!("{}\n", lamp_line("a")).as_bytes(), 5_000).expect("a right line");
    assert!(!told.is_quiet(5_000 + 29_999), "29999 after a right line");
    assert!(told.is_quiet(5_000 + 30_000), "30000 after a right line");
    assert!(!told.is_quiet(4_999), "a now before it counts as the same moment");

    let mut told = Told::new(0);
    told.takes(format!("{}\n", here_line()).as_bytes(), 8_000).expect("a here line");
    assert!(!told.is_quiet(8_000 + 29_999), "29999 after a here");
    assert!(told.is_quiet(8_000 + 30_000), "30000 after a here");

    let mut told = Told::new(0);
    for moment in [1_000, 9_000, 5_000] {
        told.takes(format!("{}\n", lamp_line("a")).as_bytes(), moment).expect("a right line");
        assert!(!told.is_quiet(moment + 29_999), "29999 after the last right line at {moment}");
        assert!(told.is_quiet(moment + 30_000), "30000 after the last right line at {moment}");
    }
}

#[test]
fn more_than_1024_bytes_without_a_new_line() {
    let mut told = Told::new(0);
    let seen = told.takes(&vec![b' '; 1024], 0).expect("1024 bytes without a new line: no Broken yet");
    assert!(seen.is_empty());
    assert!(matches!(told.takes(b" ", 1), Err(Broken)), "1025 bytes without a new line: Broken");
    assert!(matches!(told.takes(b"\n", 2), Err(Broken)), "after that, whatever comes");

    let body = lamp_line("a");
    let line = format!("{body}{}", " ".repeat(1024 - body.len()));
    assert_eq!(line.len(), 1024, "the line is exactly 1024 bytes");
    let mut told = Told::new(0);
    let seen = told.takes(format!("{line}\n").as_bytes(), 0).expect("a line of 1024 bytes is right");
    assert_eq!(seen.len(), 1, "one word from the long line");
    assert_eq!(told.things(), vec!["a".to_owned()]);

    let long = format!("{body}{}", " ".repeat(1025 - body.len()));
    assert!(matches!(Told::new(0).takes(long.as_bytes(), 0), Err(Broken)), "1025 bytes in one piece: Broken");
    let mut told = Told::new(0);
    let seen = told.takes(&long.as_bytes()[..1024], 0).expect("1024 bytes: no Broken yet");
    assert!(seen.is_empty());
    assert!(matches!(told.takes(&long.as_bytes()[1024..], 1), Err(Broken)), "the 1025th byte: Broken");

    let mut told = Told::new(0);
    assert!(matches!(told.takes(&vec![b'x'; 600], 0), Ok(seen) if seen.is_empty()));
    assert!(matches!(told.takes(&vec![b'x'; 500], 1), Err(Broken)), "1100 bytes over two calls: Broken");

    let mut told = Told::new(0);
    let mut bytes = format!("{}\n", lamp_line("a")).into_bytes();
    bytes.extend("x".repeat(1100).bytes());
    assert!(matches!(told.takes(&bytes, 0), Err(Broken)), "a right line and then too many bytes: Broken");
    assert!(told.things().is_empty(), "the word before it in the same bytes is lost with it");
}

/// A small rule of chance, and no other crate.
struct Chance(u64);

impl Chance {
    fn below(&mut self, top: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % top
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u64) as usize]
    }

    /// null one time in five, and otherwise this number.
    fn or_null<T: Copy + ToString>(&mut self, number: T) -> (String, Option<T>) {
        if self.below(5) == 0 { ("null".to_owned(), None) } else { (number.to_string(), Some(number)) }
    }
}

/// A right line, and the word that it gives.
fn right_line(chance: &mut Chance) -> (String, Option<Mine>) {
    let id = chance.one_of(&["a1", "b2", "c3", "d4", "e5", "f6", "g7", "h8"]);
    let (at, holds) = (chance.below(1_000_000), chance.below(86_400) as u32);
    let begin = format!(r#"{{"word":"report","thing":"{id}","at":{at},"holds":{holds}"#);
    let mut any = || chance.below(65_536) as u16;
    let (one, two, three) = (any(), any(), any());
    match chance.below(4) {
        0 => {
            let (on, is_on) = chance.one_of(&[("true", Some(true)), ("false", Some(false)), ("null", None)]);
            let (text, brightness) = chance.or_null(one);
            let values = Values::Lamp { on: is_on, brightness };
            (format!(r#"{begin},"on":{on},"brightness":{text}}}"#), Some(report(id, at, holds, values)))
        }
        1 => {
            let (heat, temperature) = chance.or_null(one.cast_signed());
            let ((wet, humidity), (gas, co2)) = (chance.or_null(two), chance.or_null(three));
            let values = Values::Air { temperature, humidity, co2 };
            let line = format!(r#"{begin},"temperature":{heat},"humidity":{wet},"co2":{gas}}}"#);
            (line, Some(report(id, at, holds, values)))
        }
        2 => {
            let (word, why) = chance.one_of(&[("silent", Why::Silent), ("unfit", Why::Unfit)]);
            (format!(r#"{{"word":"doubt","thing":"{id}","at":{at},"why":"{word}"}}"#), Some(doubt(id, at, why)))
        }
        _ => (here_line(), None),
    }
}

/// A line that is nearly right: one sign of it is gone, or there twice, or it is too long.
fn wrong_line(chance: &mut Chance) -> String {
    let (mut line, _) = right_line(chance);
    match chance.below(3) {
        0 => drop(line.remove(chance.one_of(&[0, 1, line.len() - 1]))),
        1 => line.push('}'),
        _ => line.push_str(&" ".repeat(1025 - line.len())),
    }
    line
}

#[test]
fn ten_thousand_lines_by_chance_over_many_connections() {
    let mut chance = Chance(0x9E37_79B9_7F4A_7C15);
    let (mut lines, mut words, mut connections) = (0, 0, 0);
    while lines < 10_000 {
        connections += 1;
        // Every word with the place where its line ends. After them comes a wrong line and one more right one.
        let (mut bytes, mut wanted) = (Vec::new(), Vec::new());
        for _ in 0..chance.below(60) {
            let (line, word) = right_line(&mut chance);
            bytes.extend(line.into_bytes());
            bytes.push(b'\n');
            wanted.extend(word.map(|word| (bytes.len(), word)));
            lines += 1;
        }
        let right = bytes.len();
        bytes.extend(format!("{}\n{}\n", wrong_line(&mut chance), here_line()).into_bytes());

        let (mut told, mut done, mut is_broken) = (Told::new(0), 0, false);
        while done < bytes.len() {
            let end = bytes.len().min(done + 1 + chance.below(300) as usize);
            let name = format!("connection {connections}, bytes {done} to {end}");
            match told.takes(&bytes[done..end], 0) {
                Ok(got) => {
                    assert!(!is_broken, "{name}: a word after a wrong line");
                    let new: Vec<Mine> = wanted
                        .iter()
                        .filter(|(at, _)| (done + 1..=end).contains(at))
                        .map(|(_, word)| word.clone())
                        .collect();
                    assert_eq!(got.iter().map(mine).collect::<Vec<_>>(), new, "{name}");
                    words += new.len();
                }
                Err(Broken) => {
                    assert!(end > right, "{name}: every line up to {right} is right");
                    is_broken = true;
                }
            }
            done = end;
        }
        assert!(is_broken, "connection {connections}: the wrong line went through");
    }
    assert!(words > 5_000 && connections > 200, "a dull play: {words} words, {connections} connections");
}
