//! The two JSON answers of cave-home-2.

use crate::heard::{Heard, Moment, Values as ReportValues};
use crate::home::{Home, Kind, Thing};
use std::collections::HashSet;

/// Whether a question word has the form required by the contract.
pub fn is_word(ask: &str) -> bool {
    (22..=64).contains(&ask.len())
        && ask.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn values(
    home: &Home,
    heard: &Heard,
    now: Moment,
    room: Option<&str>,
    ask: &str,
    may_see: &dyn Fn(&str) -> bool,
) -> Vec<u8> {
    let visible: HashSet<String> = match room {
        Some(id) if home.has_room(id) && may_see(id) => HashSet::from([id.to_owned()]),
        Some(_) => HashSet::new(),
        None => visible_rooms(home, may_see),
    };

    let mut output = String::new();
    output.push_str("{\"contract\":");
    push_text(&mut output, "cave-home-2");
    output.push_str(",\"site\":");
    push_text(&mut output, home.site());
    output.push_str(",\"room\":");
    match room {
        Some(id) => push_text(&mut output, id),
        None => output.push_str("null"),
    }
    output.push_str(",\"ask\":");
    push_text(&mut output, ask);
    output.push_str(",\"things\":[");
    let mut first = true;
    for thing in home.things().iter().filter(|thing| visible.contains(thing.room.as_str())) {
        start_item(&mut output, &mut first);
        thing_values(&mut output, heard, now, thing);
    }
    output.push_str("]}");
    output.into_bytes()
}

pub fn names(home: &Home, ask: &str, may_see: &dyn Fn(&str) -> bool) -> Vec<u8> {
    let visible = visible_rooms(home, may_see);
    let mut output = String::new();
    output.push_str("{\"contract\":");
    push_text(&mut output, "cave-home-2");
    output.push_str(",\"site\":");
    push_text(&mut output, home.site());
    output.push_str(",\"ask\":");
    push_text(&mut output, ask);
    output.push_str(",\"rooms\":[");

    let mut first = true;
    for room in home.rooms().iter().filter(|room| visible.contains(room.id.as_str())) {
        start_item(&mut output, &mut first);
        output.push_str("{\"id\":");
        push_text(&mut output, &room.id);
        output.push_str(",\"name\":");
        push_text(&mut output, &room.name);
        output.push('}');
    }

    output.push_str("],\"things\":[");
    let mut first = true;
    for thing in home.things().iter().filter(|thing| visible.contains(thing.room.as_str())) {
        start_item(&mut output, &mut first);
        output.push_str("{\"id\":");
        push_text(&mut output, &thing.id);
        output.push_str(",\"room\":");
        push_text(&mut output, &thing.room);
        output.push_str(",\"kind\":");
        push_text(&mut output, thing.kind.as_str());
        output.push_str(",\"name\":");
        push_text(&mut output, &thing.name);
        output.push_str(",\"can\":");
        capabilities(&mut output, thing);
        output.push('}');
    }
    output.push_str("]}");
    output.into_bytes()
}

fn visible_rooms(home: &Home, may_see: &dyn Fn(&str) -> bool) -> HashSet<String> {
    home.rooms().iter().filter(|room| may_see(&room.id)).map(|room| room.id.clone()).collect()
}

fn start_item(output: &mut String, first: &mut bool) {
    if *first {
        *first = false;
    } else {
        output.push(',');
    }
}

fn thing_values(output: &mut String, heard: &Heard, now: Moment, thing: &Thing) {
    let standing = heard.standing(&thing.id);
    let from_future = standing.memory.is_some_and(|memory| memory.at > now);

    output.push_str("{\"id\":");
    push_text(output, &thing.id);
    output.push_str(",\"room\":");
    push_text(output, &thing.room);
    output.push_str(",\"kind\":");
    push_text(output, thing.kind.as_str());
    output.push_str(",\"age\":");
    whole_or_null(output, standing.memory.map(|memory| age_in_seconds(now, memory.at)));
    output.push_str(",\"holds\":");
    whole_or_null(output, standing.memory.map(|memory| u64::from(memory.holds)));
    output.push_str(",\"values\":");
    match standing.memory {
        Some(memory) => stored_values(output, memory.values),
        None => output.push_str("null"),
    }
    output.push_str(",\"why\":");
    let why = if from_future { Some("unfit") } else { standing.why() };
    match why {
        Some(word) => push_text(output, word),
        None => output.push_str("null"),
    }
    output.push('}');
}

fn stored_values(output: &mut String, values: ReportValues) {
    output.push('{');
    match values {
        ReportValues::Lamp { on, brightness } => {
            output.push_str("\"on\":");
            match on {
                Some(on) => output.push_str(if on { "true" } else { "false" }),
                None => output.push_str("null"),
            }
            output.push_str(",\"brightness\":");
            scaled_or_null(output, brightness.map(i32::from));
        }
        ReportValues::Air { temperature, humidity, co2 } => {
            output.push_str("\"temperature\":");
            scaled_or_null(output, temperature.map(i32::from));
            output.push_str(",\"humidity\":");
            scaled_or_null(output, humidity.map(i32::from));
            output.push_str(",\"co2\":");
            whole_or_null(output, co2.map(u64::from));
        }
    }
    output.push('}');
}

fn capabilities(output: &mut String, thing: &Thing) {
    match thing.kind {
        Kind::Air => output.push_str("{}"),
        Kind::Lamp => match &thing.dim {
            Some(dim) => {
                output.push_str("{\"dim_from\":");
                output.push_str(&dim.from);
                output.push_str(",\"dim_step\":");
                output.push_str(&dim.step);
                output.push('}');
            }
            None => output.push_str("{\"dim_from\":null,\"dim_step\":null}"),
        },
    }
}

fn whole_or_null(output: &mut String, value: Option<u64>) {
    match value {
        Some(value) => output.push_str(&value.to_string()),
        None => output.push_str("null"),
    }
}

fn scaled_or_null(output: &mut String, value: Option<i32>) {
    match value {
        Some(value) => output.push_str(&scaled_text(value)),
        None => output.push_str("null"),
    }
}

fn age_in_seconds(now: Moment, at: Moment) -> u64 {
    if now <= at {
        return 0;
    }
    let elapsed = now - at;
    let seconds = elapsed / 1000 + u64::from(elapsed % 1000 != 0);
    seconds.min(1_000_000_000)
}

/// Formats hundredths without using a floating-point number.
fn scaled_text(value: i32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let absolute = value.unsigned_abs();
    let whole = absolute / 100;
    let fraction = absolute % 100;
    match fraction {
        0 => format!("{sign}{whole}"),
        value if value % 10 == 0 => format!("{sign}{whole}.{}", value / 10),
        value => format!("{sign}{whole}.{value:02}"),
    }
}

/// Writes one JSON string, including every escape its contents need.
fn push_text(output: &mut String, text: &str) {
    const HEX: &[u8; 16] = b"0123456789abcdef";

    output.push('"');
    for letter in text.chars() {
        match letter {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{0}'..='\u{1f}' => {
                let code = letter as usize;
                output.push_str("\\u00");
                output.push(char::from(HEX[code >> 4]));
                output.push(char::from(HEX[code & 0x0f]));
            }
            _ => output.push(letter),
        }
    }
    output.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heard::{Report, Taken};
    use serde_json::{Value, json};

    fn one_room_home() -> Home {
        Home::read(
            r#"{"site":"site-1","rooms":[{"id":"room-1","name":"Room"}],"things":[{"id":"lamp-1","room":"room-1","kind":"lamp","name":"Lamp"}]}"#,
        )
        .expect("the home is valid")
    }

    #[test]
    fn numbers_are_exact_at_their_edges() {
        let cases = [
            (0, "0"),
            (1, "0.01"),
            (10, "0.1"),
            (39, "0.39"),
            (4250, "42.5"),
            (-5, "-0.05"),
            (-550, "-5.5"),
            (-6000, "-60"),
            (10000, "100"),
        ];
        for (value, wanted) in cases {
            assert_eq!(scaled_text(value), wanted);
        }

        let mut air = String::new();
        stored_values(&mut air, ReportValues::Air { temperature: Some(-6000), humidity: Some(0), co2: Some(20000) });
        assert_eq!(air, r#"{"temperature":-60,"humidity":0,"co2":20000}"#);

        let mut lamp = String::new();
        stored_values(&mut lamp, ReportValues::Lamp { on: Some(false), brightness: Some(10000) });
        assert_eq!(lamp, r#"{"on":false,"brightness":100}"#);
    }

    #[test]
    fn denied_and_unknown_rooms_return_empty_answers() {
        let home = one_room_home();
        let heard = Heard::new();
        let ask = "0123456789012345678901";

        let denied_values: Value =
            serde_json::from_slice(&values(&home, &heard, 0, None, ask, &|_| false)).expect("right JSON");
        assert_eq!(denied_values["things"], json!([]));
        let denied_names: Value =
            serde_json::from_slice(&names(&home, ask, &|room| room == "missing")).expect("right JSON");
        assert_eq!(denied_names["rooms"], json!([]));
        assert_eq!(denied_names["things"], json!([]));

        let missing: Value =
            serde_json::from_slice(&values(&home, &heard, 0, Some("missing"), ask, &|_| true)).expect("right JSON");
        assert_eq!(missing["room"], "missing");
        assert_eq!(missing["things"], json!([]));
    }

    #[test]
    fn question_text_is_escaped_and_kept_exactly() {
        let home = one_room_home();
        let heard = Heard::new();
        let unusual = "\"\\\n\u{1}\u{2028}🏠";

        let answer: Value =
            serde_json::from_slice(&values(&home, &heard, 0, Some(unusual), unusual, &|_| true)).expect("right JSON");
        assert_eq!(answer["ask"], unusual);
        assert_eq!(answer["room"], unusual);
        assert_eq!(answer["things"], json!([]));

        let answer: Value = serde_json::from_slice(&names(&home, unusual, &|_| false)).expect("right JSON");
        assert_eq!(answer["ask"], unusual);
    }

    #[test]
    fn a_report_from_after_now_is_unfit_until_now_reaches_it() {
        let home = one_room_home();
        let mut heard = Heard::new();
        let taken = heard.hears(
            &home,
            Report {
                thing: "lamp-1".to_owned(),
                at: 1_001,
                holds: 60,
                values: ReportValues::Lamp { on: Some(true), brightness: Some(4250) },
            },
        );
        assert_eq!(taken, Taken::New);
        let ask = "0123456789012345678901";

        let future: Value =
            serde_json::from_slice(&values(&home, &heard, 1_000, None, ask, &|_| true)).expect("right JSON");
        assert_eq!(future["things"][0]["age"], 0);
        assert_eq!(future["things"][0]["why"], "unfit");
        assert_eq!(future["things"][0]["values"]["brightness"], json!(42.5));

        let reached: Value =
            serde_json::from_slice(&values(&home, &heard, 1_001, None, ask, &|_| true)).expect("right JSON");
        assert_eq!(reached["things"][0]["age"], 0);
        assert_eq!(reached["things"][0]["why"], Value::Null);
        assert_eq!(reached["things"][0]["values"], future["things"][0]["values"]);
    }
}
