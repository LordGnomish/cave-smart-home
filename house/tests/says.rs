//! Tests for what the house says, written from the outside.
//! They use the crate only through what is pub.

use house::heard::{Heard, Moment, Report, Taken, Values};
use house::home::Home;
use house::says;
use serde_json::{Value, json};

fn jstr(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

fn room_json(id: &str, name: &str) -> String {
    format!("{{\"id\": {}, \"name\": {}}}", jstr(id), jstr(name))
}

fn thing_json(id: &str, room: &str, kind: &str, name: &str, extra: &str) -> String {
    format!(
        "{{\"id\": {}, \"room\": {}, \"kind\": {}, \"name\": {}{}}}",
        jstr(id),
        jstr(room),
        jstr(kind),
        jstr(name),
        extra
    )
}

fn home_text(site: &str, rooms: &[String], things: &[String]) -> String {
    format!("{{\"site\": {}, \"rooms\": [{}], \"things\": [{}]}}", jstr(site), rooms.join(", "), things.join(", "))
}

fn read_ok(text: &str) -> Home {
    Home::read(text).unwrap_or_else(|e| panic!("a good file was refused: {e}"))
}

fn base_home() -> Home {
    read_ok(&home_text(
        "site-1",
        &[room_json("r1", "Kitchen"), room_json("r2", "Hall")],
        &[
            thing_json("t1", "r1", "lamp", "Ceiling", ", \"dim_from\": 1, \"dim_step\": 0.5"),
            thing_json("t2", "r1", "lamp", "Desk", ""),
            thing_json("t3", "r2", "air", "Sensor", ""),
        ],
    ))
}

fn one_lamp_home() -> Home {
    read_ok(&home_text("s", &[room_json("r", "n")], &[thing_json("l", "r", "lamp", "L", "")]))
}

fn lamp(thing: &str, at: Moment, holds: u32, on: Option<bool>, brightness: Option<u16>) -> Report {
    Report { thing: thing.to_string(), at, holds, values: Values::Lamp { on, brightness } }
}

fn air(thing: &str, at: Moment, holds: u32, t: Option<i16>, h: Option<u16>, co2: Option<u16>) -> Report {
    Report { thing: thing.to_string(), at, holds, values: Values::Air { temperature: t, humidity: h, co2 } }
}

/// The house hears the report at the moment that it names.
fn hears(heard: &mut Heard, home: &Home, report: Report) -> Taken {
    let now = report.at;
    heard.hears(home, report, now)
}

fn answer(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap_or_else(|e| panic!("not right JSON ({e}): {}", String::from_utf8_lossy(bytes)))
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => false,
    }
}

fn sorted_keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
    k.sort();
    k
}

fn num_token(raw: &str, key: &str, nth: usize) -> String {
    let pat = format!("\"{key}\"");
    let mut rest = raw;
    for _ in 0..=nth {
        let i = rest.find(&pat).unwrap_or_else(|| panic!("no key {key} in the answer"));
        rest = &rest[i + pat.len()..];
        rest = rest.trim_start().strip_prefix(':').unwrap_or_else(|| panic!("no colon after {key}"));
        rest = rest.trim_start();
    }
    let end = rest.find(|c: char| c == ',' || c == '}' || c == ']' || c.is_whitespace()).unwrap_or(rest.len());
    rest[..end].to_string()
}

#[test]
fn is_word_knows_the_form_of_a_word() {
    assert!(says::is_word("abcdefghijklmnopqrstuv"));
    assert!(says::is_word("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_"));
    assert!(says::is_word("Zm9yLXRoaXMtcXVlc3Rpb24"));
    assert!(says::is_word("A-b_9A-b_9A-b_9A-b_9A-b"));
    assert!(!says::is_word(""));
    assert!(!says::is_word(&"a".repeat(21)));
    assert!(!says::is_word(&"a".repeat(65)));
    assert!(!says::is_word(&format!("{}.", "a".repeat(21))));
    assert!(!says::is_word(&format!("{} {}", "a".repeat(11), "a".repeat(11))));
    assert!(!says::is_word(&format!("{}!", "a".repeat(22))));
}

#[test]
fn values_answer_has_the_form_of_the_page() {
    let h = base_home();
    let mut heard = Heard::new();
    let ask = "Zm9yLXRoaXMtcXVlc3Rpb24";
    let raw = says::values(&h, &heard, 5000, None, ask, &|_| true);
    let v = answer(&raw);
    let exp = json!({
        "contract": "cave-home-2", "site": "site-1", "room": null, "ask": ask,
        "things": [
            {"id": "t1", "room": "r1", "kind": "lamp", "age": null, "holds": null, "values": null, "why": "unseen"},
            {"id": "t2", "room": "r1", "kind": "lamp", "age": null, "holds": null, "values": null, "why": "unseen"},
            {"id": "t3", "room": "r2", "kind": "air", "age": null, "holds": null, "values": null, "why": "unseen"}
        ]
    });
    assert!(same(&v, &exp), "answer: {}", String::from_utf8_lossy(&raw));
    assert_eq!(sorted_keys(&v), ["ask", "contract", "room", "site", "things"]);
    assert_eq!(sorted_keys(&v["things"][0]), ["age", "holds", "id", "kind", "room", "values", "why"]);
    assert_eq!(hears(&mut heard, &h, lamp("t1", 1000, 60, Some(true), Some(4250))), Taken::New);
    let raw = says::values(&h, &heard, 4000, None, ask, &|_| true);
    let v = answer(&raw);
    let t1 = &v["things"][0];
    assert_eq!(t1["age"], json!(3));
    assert_eq!(t1["holds"], json!(60));
    assert_eq!(sorted_keys(&t1["values"]), ["brightness", "on"]);
    assert_eq!(t1["values"]["on"], json!(true));
    assert!(same(&t1["values"]["brightness"], &json!(42.5)));
    assert_eq!(t1["why"], Value::Null);
    assert_eq!(v["things"][1]["why"], json!("unseen"));
    assert_eq!(v["things"][2]["values"], Value::Null);
}

#[test]
fn values_take_one_room_and_may_see_hides_a_room() {
    let h = base_home();
    let mut heard = Heard::new();
    hears(&mut heard, &h, lamp("t1", 0, 60, Some(true), None));
    let ask = "Zm9yLXRoaXMtcXVlc3Rpb24";
    let v = answer(&says::values(&h, &heard, 10, Some("r1"), ask, &|_| true));
    assert_eq!(v["room"], json!("r1"));
    let ids: Vec<&str> = v["things"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["t1", "t2"]);
    let vraw = says::values(&h, &heard, 10, None, ask, &|id| id != "r2");
    let nraw = says::names(&h, ask, &|id| id != "r2");
    let vs = String::from_utf8_lossy(&vraw);
    let ns = String::from_utf8_lossy(&nraw);
    assert!(!vs.contains("r2") && !vs.contains("t3"), "values leak the hidden room: {vs}");
    assert!(!ns.contains("r2") && !ns.contains("t3"), "names leak the hidden room: {ns}");
    let v = answer(&vraw);
    let ids: Vec<&str> = v["things"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["t1", "t2"]);
    assert_eq!(answer(&nraw)["rooms"].as_array().unwrap().len(), 1);
    let v = answer(&says::values(&h, &heard, 10, Some("r2"), ask, &|id| id != "r2"));
    assert!(v["things"].as_array().unwrap().is_empty());
}

#[test]
fn names_answer_has_the_form_of_the_page_in_file_order() {
    let h = read_ok(&home_text(
        "site-1",
        &[room_json("zz", "Last"), room_json("aa", "First")],
        &[
            thing_json("t9", "aa", "air", "Air", ""),
            thing_json("t1", "zz", "lamp", "Lamp", ", \"dim_from\": 1, \"dim_step\": 0.5"),
        ],
    ));
    let ask = "Zm9yLXRoaXMtcXVlc3Rpb24";
    let raw = says::names(&h, ask, &|_| true);
    let v = answer(&raw);
    let exp = json!({
        "contract": "cave-home-2", "site": "site-1", "ask": ask,
        "rooms": [{"id": "zz", "name": "Last"}, {"id": "aa", "name": "First"}],
        "things": [
            {"id": "t9", "room": "aa", "kind": "air", "name": "Air", "can": {}},
            {"id": "t1", "room": "zz", "kind": "lamp", "name": "Lamp", "can": {"dim_from": 1, "dim_step": 0.5}}
        ]
    });
    assert!(same(&v, &exp), "answer: {}", String::from_utf8_lossy(&raw));
    assert_eq!(sorted_keys(&v), ["ask", "contract", "rooms", "site", "things"]);
    assert_eq!(sorted_keys(&v["things"][0]), ["can", "id", "kind", "name", "room"]);
    let h = base_home();
    let v = answer(&says::names(&h, ask, &|_| true));
    assert!(same(&v["things"][0]["can"], &json!({"dim_from": 1, "dim_step": 0.5})));
    assert!(same(&v["things"][1]["can"], &json!({"dim_from": null, "dim_step": null})));
    assert!(same(&v["things"][2]["can"], &json!({})));
}

#[test]
fn numbers_and_dim_are_written_as_people_write_them() {
    let brs: [(u16, &str); 5] = [(4250, "42.5"), (3900, "39"), (5, "0.05"), (0, "0"), (10000, "100")];
    let mut things = Vec::new();
    for i in 0..5 {
        things.push(thing_json(&format!("l{i}"), "r", "lamp", "L", ", \"dim_from\": 1.2300, \"dim_step\": 0.5000"));
    }
    things.push(thing_json("a1", "r", "air", "A", ""));
    things.push(thing_json("a2", "r", "air", "A", ""));
    let h = read_ok(&home_text("s", &[room_json("r", "n")], &things));
    let mut heard = Heard::new();
    for (i, (b, _)) in brs.iter().enumerate() {
        hears(&mut heard, &h, lamp(&format!("l{i}"), 0, 86400, None, Some(*b)));
    }
    hears(&mut heard, &h, air("a1", 0, 1, Some(-550), Some(39), Some(20000)));
    hears(&mut heard, &h, air("a2", 0, 1, Some(-5), Some(0), Some(0)));
    let raw = String::from_utf8(says::values(&h, &heard, 1_000_000_000_000, None, "q", &|_| true)).unwrap();
    for (i, (_, want)) in brs.iter().enumerate() {
        assert_eq!(num_token(&raw, "brightness", i), *want, "brightness of lamp {i}");
        assert_eq!(num_token(&raw, "age", i), "1000000000");
        assert_eq!(num_token(&raw, "holds", i), "86400");
        assert_eq!(num_token(&raw, "on", i), "null");
    }
    assert_eq!(num_token(&raw, "temperature", 0), "-5.5");
    assert_eq!(num_token(&raw, "humidity", 0), "0.39");
    assert_eq!(num_token(&raw, "co2", 0), "20000");
    assert_eq!(num_token(&raw, "temperature", 1), "-0.05");
    assert_eq!(num_token(&raw, "humidity", 1), "0");
    let raw = String::from_utf8(says::names(&h, "q", &|_| true)).unwrap();
    assert_eq!(num_token(&raw, "dim_from", 0), "1.23");
    assert_eq!(num_token(&raw, "dim_step", 0), "0.5");
    let h = read_ok(&home_text(
        "s",
        &[room_json("r", "n")],
        &[
            thing_json("l2", "r", "lamp", "L2", ", \"dim_from\": 100.0, \"dim_step\": 0.0001"),
            thing_json("l3", "r", "lamp", "L3", ", \"dim_from\": 33.3333, \"dim_step\": 100"),
        ],
    ));
    let raw = String::from_utf8(says::names(&h, "q", &|_| true)).unwrap();
    assert_eq!(num_token(&raw, "dim_from", 0), "100");
    assert_eq!(num_token(&raw, "dim_step", 0), "0.0001");
    assert_eq!(num_token(&raw, "dim_from", 1), "33.3333");
    assert_eq!(num_token(&raw, "dim_step", 1), "100");
}

#[test]
fn age_is_rounded_up_and_capped() {
    let h = one_lamp_home();
    let mut heard = Heard::new();
    assert_eq!(hears(&mut heard, &h, lamp("l", 1000, 60, Some(true), None)), Taken::New);
    for (delta, want) in [(0u64, 0u64), (1, 1), (999, 1), (1000, 1), (1001, 2)] {
        let v = answer(&says::values(&h, &heard, 1000 + delta, None, "q", &|_| true));
        assert_eq!(v["things"][0]["age"], json!(want), "delta {delta} ms");
    }
    for delta in [999_999_999_999u64, 1_000_000_000_000, 1_000_000_000_001, 5_000_000_000_000] {
        let v = answer(&says::values(&h, &heard, 1000 + delta, None, "q", &|_| true));
        assert_eq!(v["things"][0]["age"], json!(1_000_000_000), "delta {delta} ms");
    }
}

/// The answer is made for an earlier moment than the one at which the house took the report. The stopwatch of the house
/// never does that, so this is only the second lock. A report that was from after now when it came is another case: it
/// stays unfit whatever the time says, see tests/heard.rs.
#[test]
fn a_report_from_after_now_looks_unfit() {
    let h = one_lamp_home();
    let mut heard = Heard::new();
    assert_eq!(hears(&mut heard, &h, lamp("l", 6000, 60, Some(true), Some(500))), Taken::New);
    let raw = String::from_utf8(says::values(&h, &heard, 5999, None, "q", &|_| true)).unwrap();
    let v = answer(raw.as_bytes());
    assert_eq!(v["things"][0]["age"], json!(0));
    assert_eq!(v["things"][0]["why"], json!("unfit"));
    assert_eq!(v["things"][0]["holds"], json!(60));
    assert_eq!(num_token(&raw, "brightness", 0), "5");
    let v = answer(&says::values(&h, &heard, 6000, None, "q", &|_| true));
    assert_eq!(v["things"][0]["age"], json!(0));
    assert_eq!(v["things"][0]["why"], Value::Null);
    let mut heard = Heard::new();
    hears(&mut heard, &h, lamp("l", 3_600_001, 60, Some(true), None));
    let v = answer(&says::values(&h, &heard, 0, None, "q", &|_| true));
    assert_eq!(v["things"][0]["age"], json!(0));
    assert_eq!(v["things"][0]["why"], json!("unfit"));
    let v = answer(&says::values(&h, &heard, 7_200_001, None, "q", &|_| true));
    assert_eq!(v["things"][0]["age"], json!(3600));
    assert_eq!(v["things"][0]["why"], Value::Null);
    let mut heard = Heard::new();
    hears(&mut heard, &h, lamp("l", 10_000, 60, Some(true), None));
    assert_eq!(hears(&mut heard, &h, lamp("l", 9_000, 60, None, None)), Taken::Dropped);
    let v = answer(&says::values(&h, &heard, 12_000, None, "q", &|_| true));
    assert_eq!(v["things"][0]["why"], Value::Null);
    assert_eq!(v["things"][0]["values"]["on"], json!(true));
    assert_eq!(v["things"][0]["age"], json!(2));
}

#[test]
fn hard_signs_in_ask_and_room_come_back_unchanged() {
    let h = base_home();
    let mut heard = Heard::new();
    hears(&mut heard, &h, lamp("t1", 0, 60, Some(true), None));
    let ask = "a\"b\\c\nd\u{1}e\u{1f}f\u{2028}g😀h";
    let room = "r\"o\\o\nm\u{1}\u{2028}😀";
    let v = answer(&says::values(&h, &heard, 10, None, ask, &|_| true));
    assert_eq!(v["ask"].as_str().unwrap(), ask);
    assert_eq!(v["room"], Value::Null);
    let v = answer(&says::values(&h, &heard, 10, Some(room), ask, &|_| true));
    assert_eq!(v["ask"].as_str().unwrap(), ask);
    assert_eq!(v["room"].as_str().unwrap(), room);
    let v = answer(&says::values(&h, &heard, 10, Some("r1"), ask, &|_| true));
    assert_eq!(v["room"].as_str().unwrap(), "r1");
    assert_eq!(v["ask"].as_str().unwrap(), ask);
    assert_eq!(v["things"].as_array().unwrap().len(), 2);
    let v = answer(&says::names(&h, ask, &|_| true));
    assert_eq!(v["ask"].as_str().unwrap(), ask);
}

#[test]
fn a_home_at_all_limits_stays_under_the_byte_limit() {
    let rooms: Vec<String> =
        (0..64).map(|i| room_json(&format!("r{i:03}{}", "z".repeat(60)), &"😀".repeat(60))).collect();
    let things: Vec<String> = (0..256)
        .map(|i| {
            let id = format!("t{i:03}{}", "z".repeat(60));
            let room = format!("r{:03}{}", i % 64, "z".repeat(60));
            let (kind, extra) =
                if i % 2 == 0 { ("lamp", ", \"dim_from\": 99.9999, \"dim_step\": 0.0001") } else { ("air", "") };
            thing_json(&id, &room, kind, &"😀".repeat(60), extra)
        })
        .collect();
    let h = read_ok(&home_text("s", &rooms, &things));
    let mut heard = Heard::new();
    for i in 0..256 {
        let id = format!("t{i:03}{}", "z".repeat(60));
        if i % 2 == 0 {
            hears(&mut heard, &h, lamp(&id, 0, 86400, Some(true), Some(10000)));
        } else {
            hears(&mut heard, &h, air(&id, 0, 86400, Some(10000), Some(10000), Some(20000)));
        }
    }
    let ask = "q".repeat(30);
    let vraw = says::values(&h, &heard, 1_000_000_000_000, None, &ask, &|_| true);
    let nraw = says::names(&h, &ask, &|_| true);
    assert!(vraw.len() < 262144, "values answer is {} bytes", vraw.len());
    assert!(nraw.len() < 262144, "names answer is {} bytes", nraw.len());
    let v = answer(&vraw);
    let n = answer(&nraw);
    assert_eq!(v["things"].as_array().unwrap().len(), 256);
    assert_eq!(n["rooms"].as_array().unwrap().len(), 64);
    assert_eq!(n["things"].as_array().unwrap().len(), 256);
    let vs = String::from_utf8_lossy(&vraw);
    let ns = String::from_utf8_lossy(&nraw);
    for i in 0..256 {
        let id = format!("t{i:03}{}", "z".repeat(60));
        assert!(vs.contains(&id) && ns.contains(&id), "thing {i} is missing");
    }
    for i in 0..64 {
        let id = format!("r{i:03}{}", "z".repeat(60));
        assert!(ns.contains(&id), "room {i} is missing");
    }
}
