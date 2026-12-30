//! Tests for what the house has heard, from outside: what counts, what is dropped, and what a doubt does.

use house::heard::{Heard, Moment, Report, Taken, Values, Why};
use house::home::Home;
use house::says;
use serde_json::{Value, json};
use std::collections::HashMap;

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

fn word_of(w: Why) -> &'static str {
    match w {
        Why::Silent => "silent",
        Why::Apart => "apart",
        Why::Unfit => "unfit",
    }
}

fn hundredths_text(h: i64) -> String {
    let sign = if h < 0 { "-" } else { "" };
    let a = h.unsigned_abs();
    let (whole, frac) = (a / 100, a % 100);
    let body = if frac == 0 {
        whole.to_string()
    } else if frac % 10 == 0 {
        format!("{whole}.{}", frac / 10)
    } else {
        format!("{whole}.{frac:02}")
    };
    format!("{sign}{body}")
}

fn hundredths_value(h: i64) -> Value {
    serde_json::from_str(&hundredths_text(h)).unwrap()
}

#[test]
fn an_older_report_is_dropped_and_the_same_moment_counts() {
    let h = one_lamp_home();
    let mut heard = Heard::new();
    assert_eq!(hears(&mut heard, &h, lamp("l", 5000, 60, Some(true), None)), Taken::New);
    assert_eq!(hears(&mut heard, &h, lamp("l", 4000, 60, Some(false), Some(100))), Taken::Dropped);
    let v = answer(&says::values(&h, &heard, 5000, None, "q", &|_| true));
    assert_eq!(v["things"][0]["values"]["on"], json!(true));
    assert_eq!(v["things"][0]["values"]["brightness"], Value::Null);
    assert_eq!(v["things"][0]["holds"], json!(60));
    assert_eq!(hears(&mut heard, &h, lamp("l", 5000, 30, Some(false), Some(1000))), Taken::New);
    let v = answer(&says::values(&h, &heard, 8000, None, "q", &|_| true));
    assert_eq!(v["things"][0]["values"]["on"], json!(false));
    assert_eq!(v["things"][0]["holds"], json!(30));
    assert_eq!(v["things"][0]["age"], json!(3));
    assert_eq!(hears(&mut heard, &h, lamp("l", 5000, 45, Some(false), Some(1000))), Taken::Same);
    assert_eq!(hears(&mut heard, &h, lamp("l", 5000, 45, Some(false), Some(1000))), Taken::Same);
}

#[test]
fn only_a_newer_word_takes_a_doubt_away() {
    let h = one_lamp_home();
    let mut heard = Heard::new();
    let why =
        |heard: &Heard, now| answer(&says::values(&h, heard, now, None, "q", &|_| true))["things"][0]["why"].clone();
    let good = |at| lamp("l", at, 60, Some(true), Some(500));
    assert_eq!(heard.hears(&h, good(1001), 1000), Taken::New, "one millisecond after now");
    for now in [1000, 1001, 2000, 1_000_000_000_000] {
        assert_eq!(why(&heard, now), json!("unfit"), "no time takes it away, asked at {now}");
    }
    assert_eq!(heard.hears(&h, good(999), 3000), Taken::Dropped, "a good one that is older than the wrong one");
    assert_eq!(why(&heard, 3000), json!("unfit"));
    assert_eq!(heard.hears(&h, good(3001), 3001), Taken::New, "a newer good one");
    assert_eq!(why(&heard, 3001), Value::Null);
    assert_eq!(heard.doubts(&h, "l", Why::Apart, 3000, 3000), Taken::Dropped, "a doubt that is older than the report");
    assert_eq!(why(&heard, 3001), Value::Null);
    assert_eq!(heard.doubts(&h, "l", Why::Apart, 4000, 4000), Taken::New);
    assert_eq!(heard.hears(&h, good(3999), 4001), Taken::Dropped, "a report that is older than the doubt");
    assert_eq!(why(&heard, 4001), json!("apart"));
}

#[test]
fn a_stranger_or_another_kind_is_dropped() {
    let h = base_home();
    let mut heard = Heard::new();
    assert_eq!(hears(&mut heard, &h, lamp("ghost", 0, 60, Some(true), None)), Taken::Dropped);
    assert_eq!(hears(&mut heard, &h, air("t1", 0, 60, Some(0), Some(0), Some(0))), Taken::Dropped);
    assert_eq!(hears(&mut heard, &h, lamp("t3", 0, 60, Some(true), None)), Taken::Dropped);
    assert_eq!(heard.doubts(&h, "ghost", Why::Silent, 0, 0), Taken::Dropped);
    let v = answer(&says::values(&h, &heard, 0, None, "q", &|_| true));
    for t in v["things"].as_array().unwrap() {
        assert_eq!(t["why"], json!("unseen"), "a dropped report must not change anything");
        assert_eq!(t["values"], Value::Null);
    }
}

#[test]
fn impossible_reports_make_the_thing_unfit() {
    let bads: Vec<(&str, &str, u32, Values)> = vec![
        ("lamp says nothing", "l", 60, Values::Lamp { on: None, brightness: None }),
        ("brightness over 100", "l", 60, Values::Lamp { on: None, brightness: Some(10001) }),
        ("holds zero", "l", 0, Values::Lamp { on: Some(true), brightness: None }),
        ("holds too long", "l", 86401, Values::Lamp { on: Some(true), brightness: None }),
        ("air says nothing", "a", 60, Values::Air { temperature: None, humidity: None, co2: None }),
        ("temperature under -60", "a", 60, Values::Air { temperature: Some(-6001), humidity: None, co2: None }),
        ("temperature over 100", "a", 60, Values::Air { temperature: Some(10001), humidity: None, co2: None }),
        ("humidity over 100", "a", 60, Values::Air { temperature: None, humidity: Some(10001), co2: None }),
        ("co2 over 20000", "a", 60, Values::Air { temperature: None, humidity: None, co2: Some(20001) }),
    ];
    let h = read_ok(&home_text(
        "s",
        &[room_json("r", "n")],
        &[thing_json("l", "r", "lamp", "L", ""), thing_json("a", "r", "air", "A", "")],
    ));
    for (word, thing, holds, vals) in &bads {
        let idx = if *thing == "l" { 0 } else { 1 };
        for with_good in [false, true] {
            let mut heard = Heard::new();
            if with_good {
                if *thing == "l" {
                    hears(&mut heard, &h, lamp("l", 500, 60, Some(true), Some(4250)));
                } else {
                    hears(&mut heard, &h, air("a", 500, 60, Some(-550), Some(39), Some(800)));
                }
            }
            let got =
                hears(&mut heard, &h, Report { thing: thing.to_string(), at: 1000, holds: *holds, values: *vals });
            assert_eq!(got, Taken::New, "{word}");
            let v = answer(&says::values(&h, &heard, 6000, None, "q", &|_| true));
            let t = &v["things"][idx];
            assert_eq!(t["why"], json!("unfit"), "{word}");
            if with_good {
                assert_eq!(t["holds"], json!(60), "{word}");
                assert_eq!(t["age"], json!(6), "{word}");
                if *thing == "l" {
                    assert_eq!(t["values"]["on"], json!(true));
                    assert!(same(&t["values"]["brightness"], &json!(42.5)));
                } else {
                    assert!(same(&t["values"]["temperature"], &json!(-5.5)));
                    assert!(same(&t["values"]["humidity"], &json!(0.39)));
                    assert_eq!(t["values"]["co2"], json!(800));
                }
            } else {
                assert_eq!(t["values"], Value::Null, "{word}");
                assert_eq!(t["age"], Value::Null, "{word}");
                assert_eq!(t["holds"], Value::Null, "{word}");
            }
            let got =
                hears(&mut heard, &h, Report { thing: thing.to_string(), at: 1001, holds: *holds, values: *vals });
            assert_eq!(got, Taken::Same, "{word}");
        }
    }
}

#[test]
fn a_doubt_stays_until_the_thing_is_heard_again() {
    let h = one_lamp_home();
    let mut heard = Heard::new();
    hears(&mut heard, &h, lamp("l", 1000, 60, Some(true), Some(4250)));
    assert_eq!(heard.doubts(&h, "l", Why::Apart, 1500, 1500), Taken::New);
    let v = answer(&says::values(&h, &heard, 4600, None, "q", &|_| true));
    let t = &v["things"][0];
    assert_eq!(t["why"], json!("apart"));
    assert_eq!(t["values"]["on"], json!(true));
    assert_eq!(t["age"], json!(4));
    assert_eq!(t["holds"], json!(60));
    assert_eq!(heard.doubts(&h, "l", Why::Apart, 4600, 4600), Taken::Same);
    assert_eq!(hears(&mut heard, &h, lamp("l", 5000, 60, Some(true), Some(4250))), Taken::New);
    let v = answer(&says::values(&h, &heard, 5000, None, "q", &|_| true));
    assert_eq!(v["things"][0]["why"], Value::Null);
    let mut heard = Heard::new();
    assert_eq!(heard.doubts(&h, "l", Why::Silent, 0, 0), Taken::New);
    let v = answer(&says::values(&h, &heard, 0, None, "q", &|_| true));
    let t = &v["things"][0];
    assert_eq!(t["why"], json!("silent"));
    assert_eq!(t["values"], Value::Null);
    assert_eq!(t["age"], Value::Null);
    assert_eq!(heard.doubts(&h, "l", Why::Silent, 0, 0), Taken::Same);
    assert_eq!(heard.doubts(&h, "l", Why::Unfit, 0, 0), Taken::New);
}

#[test]
fn a_doubt_from_the_future_counts_as_one_of_now() {
    let h = one_lamp_home();
    for (name, at) in [("a second later", 6000), ("the largest moment", Moment::MAX)] {
        let mut heard = Heard::new();
        assert_eq!(heard.doubts(&h, "l", Why::Silent, at, 5000), Taken::New, "{name}");
        assert_eq!(
            hears(&mut heard, &h, lamp("l", 4999, 60, Some(true), None)),
            Taken::Dropped,
            "{name}: older than now"
        );
        assert_eq!(hears(&mut heard, &h, lamp("l", 5000, 60, Some(true), None)), Taken::New, "{name}: heard again");
        let v = answer(&says::values(&h, &heard, 5000, None, "q", &|_| true));
        assert_eq!(v["things"][0]["why"], Value::Null, "{name}: the doubt is gone");
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn opt_u16(rng: &mut Rng, top: u64, bad: u64) -> Option<u16> {
    match rng.below(10) {
        0..=6 => Some(rng.below(top) as u16),
        7 => Some((top + rng.below(bad)) as u16),
        _ => None,
    }
}

fn opt_temp(rng: &mut Rng) -> Option<i16> {
    match rng.below(10) {
        0..=6 => Some((rng.below(16001) as i64 - 6000) as i16),
        7 => Some((-6001 - rng.below(2000) as i64) as i16),
        8 => Some((10001 + rng.below(2000)) as i16),
        _ => None,
    }
}

/// A moment for the next word about a thing: the one of the last word, an older one, a newer one, or one after now.
fn moment(rng: &mut Rng, last: Moment, now: Moment) -> Moment {
    match rng.below(20) {
        0..=3 => last,
        4..=6 => last.saturating_sub(1 + rng.below(5000)),
        7 => now + 1 + rng.below(60_000),
        _ => last + rng.below(now - last + 1),
    }
}

struct M {
    room: &'static str,
    air: bool,
    last_at: Option<Moment>,
    last_word: Moment,
    holds: Option<u32>,
    vals: Option<Values>,
    doubt: Option<Why>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Shown {
    Null,
    Word(Why),
    Unseen,
}

fn shown(m: &M) -> Shown {
    match (m.last_at.is_some(), m.doubt) {
        (true, Some(w)) => Shown::Word(w),
        (true, None) => Shown::Null,
        (false, Some(w)) => Shown::Word(w),
        (false, None) => Shown::Unseen,
    }
}

fn vals_bad(v: &Values) -> bool {
    match v {
        Values::Lamp { on, brightness } => {
            (on.is_none() && brightness.is_none()) || brightness.is_some_and(|b| b > 10000)
        }
        Values::Air { temperature, humidity, co2 } => {
            (temperature.is_none() && humidity.is_none() && co2.is_none())
                || temperature.is_some_and(|t| !(-6000..=10000).contains(&t))
                || humidity.is_some_and(|h| h > 10000)
                || co2.is_some_and(|c| c > 20000)
        }
    }
}

fn model_hears(ms: &mut HashMap<&str, M>, thing: &str, at: Moment, holds: u32, vals: Values, now: Moment) -> Taken {
    let Some(m) = ms.get_mut(thing) else { return Taken::Dropped };
    if matches!(vals, Values::Air { .. }) != m.air || at < m.last_word {
        return Taken::Dropped;
    }
    let before = shown(m);
    m.last_word = at.min(now);
    if at > now || holds == 0 || holds > 86400 || vals_bad(&vals) {
        m.doubt = Some(Why::Unfit);
        if shown(m) != before { Taken::New } else { Taken::Same }
    } else {
        let changed = m.vals != Some(vals);
        m.last_at = Some(at);
        m.holds = Some(holds);
        m.vals = Some(vals);
        m.doubt = None;
        if changed || shown(m) != before { Taken::New } else { Taken::Same }
    }
}

fn model_doubts(ms: &mut HashMap<&str, M>, thing: &str, why: Why, at: Moment) -> Taken {
    let Some(m) = ms.get_mut(thing) else { return Taken::Dropped };
    if at < m.last_word {
        return Taken::Dropped;
    }
    let before = shown(m);
    (m.last_word, m.doubt) = (at, Some(why));
    if shown(m) != before { Taken::New } else { Taken::Same }
}

fn expected_values(ms: &HashMap<&str, M>, now: Moment, room: Option<&str>, ask: &str) -> Value {
    let mut things = Vec::new();
    for id in ["a1", "a2", "l1", "l2", "l3"] {
        let m = &ms[id];
        if room.is_some_and(|room| room != m.room) || m.room == "r2" {
            continue; // may_see says no to r2
        }
        let (age, why) = match m.last_at {
            None => (
                Value::Null,
                match m.doubt {
                    Some(w) => json!(word_of(w)),
                    None => json!("unseen"),
                },
            ),
            Some(at) => {
                if at > now {
                    (json!(0), json!("unfit"))
                } else {
                    let d = now - at;
                    let age = (d / 1000 + u64::from(d % 1000 != 0)).min(1_000_000_000);
                    let why = match m.doubt {
                        Some(w) => json!(word_of(w)),
                        None => Value::Null,
                    };
                    (json!(age), why)
                }
            }
        };
        let holds = m.holds.map(|h| json!(h)).unwrap_or(Value::Null);
        let vals = match &m.vals {
            None => Value::Null,
            Some(Values::Lamp { on, brightness }) => json!({
                "on": on,
                "brightness": brightness.map(|b| hundredths_value(b as i64)).unwrap_or(Value::Null),
            }),
            Some(Values::Air { temperature, humidity, co2 }) => json!({
                "temperature": temperature.map(|t| hundredths_value(t as i64)).unwrap_or(Value::Null),
                "humidity": humidity.map(|h| hundredths_value(h as i64)).unwrap_or(Value::Null),
                "co2": co2.map(|c| json!(c)).unwrap_or(Value::Null),
            }),
        };
        things.push(json!({
            "id": id, "room": m.room, "kind": if m.air { "air" } else { "lamp" },
            "age": age, "holds": holds, "values": vals, "why": why,
        }));
    }
    json!({ "contract": "cave-home-2", "site": "site-9", "room": room, "ask": ask, "things": things })
}

fn expected_names(ask: &str) -> Value {
    json!({
        "contract": "cave-home-2", "site": "site-9", "ask": ask,
        "rooms": [{"id": "r1", "name": "One"}, {"id": "r3", "name": "Three"}],
        "things": [
            {"id": "a1", "room": "r1", "kind": "air", "name": "AirOne", "can": {}},
            {"id": "l1", "room": "r1", "kind": "lamp", "name": "LampOne", "can": {"dim_from": 1, "dim_step": 0.5}},
            {"id": "l2", "room": "r3", "kind": "lamp", "name": "LampTwo", "can": {"dim_from": null, "dim_step": null}}
        ]
    })
}

const THINGS: [&str; 6] = ["a1", "a2", "l1", "l2", "l3", "ghost"];

#[test]
fn a_thousand_reports_and_doubts_against_a_small_model() {
    let h = read_ok(&home_text(
        "site-9",
        &[room_json("r1", "One"), room_json("r2", "Two"), room_json("r3", "Three")],
        &[
            thing_json("a1", "r1", "air", "AirOne", ""),
            thing_json("a2", "r2", "air", "AirTwo", ""),
            thing_json("l1", "r1", "lamp", "LampOne", ", \"dim_from\": 1, \"dim_step\": 0.5"),
            thing_json("l2", "r3", "lamp", "LampTwo", ""),
            thing_json("l3", "r2", "lamp", "LampThree", ""),
        ],
    ));
    let mut ms: HashMap<&str, M> = HashMap::new();
    for (id, room, is_air) in
        [("a1", "r1", true), ("a2", "r2", true), ("l1", "r1", false), ("l2", "r3", false), ("l3", "r2", false)]
    {
        ms.insert(id, M { room, air: is_air, last_at: None, last_word: 0, holds: None, vals: None, doubt: None });
    }
    let mut heard = Heard::new();
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let ask = "Zm9yLXRoaXMtcXVlc3Rpb24";
    let exp_names = expected_names(ask);
    let mut now: Moment = 1_000_000;
    for step in 0..1000 {
        now += rng.below(3000);
        if rng.below(100) < 70 {
            let thing = THINGS[rng.below(THINGS.len() as u64) as usize];
            let at = moment(&mut rng, ms.get(thing).map_or(0, |m| m.last_word), now);
            let holds = if rng.below(10) == 0 {
                [0u32, 86401, 90000][rng.below(3) as usize]
            } else {
                1 + rng.below(86400) as u32
            };
            let vals = match (ms.get(thing).map(|m| m.air), rng.below(10) == 0) {
                (Some(is_air), true) => {
                    if is_air {
                        Values::Lamp { on: Some(true), brightness: Some(1) }
                    } else {
                        Values::Air { temperature: Some(0), humidity: Some(0), co2: Some(0) }
                    }
                }
                (Some(true), false) => Values::Air {
                    temperature: opt_temp(&mut rng),
                    humidity: opt_u16(&mut rng, 10001, 2000),
                    co2: opt_u16(&mut rng, 20001, 10000),
                },
                (Some(false), false) => Values::Lamp {
                    on: if rng.below(10) == 0 { None } else { Some(rng.below(2) == 0) },
                    brightness: opt_u16(&mut rng, 10001, 2000),
                },
                (None, _) => Values::Lamp { on: Some(true), brightness: None },
            };
            let want = model_hears(&mut ms, thing, at, holds, vals, now);
            let got = heard.hears(&h, Report { thing: thing.to_string(), at, holds, values: vals }, now);
            assert_eq!(got, want, "step {step}: hears {thing} at {at}");
        } else {
            let thing = THINGS[rng.below(THINGS.len() as u64) as usize];
            let why = [Why::Silent, Why::Apart, Why::Unfit][rng.below(3) as usize];
            let at = moment(&mut rng, ms.get(thing).map_or(0, |m| m.last_word), now);
            let want = model_doubts(&mut ms, thing, why, at.min(now));
            let got = heard.doubts(&h, thing, why, at, now);
            assert_eq!(got, want, "step {step}: doubts {thing}");
        }
        let room: Option<&str> = if step % 7 == 3 { Some(if step % 14 == 3 { "r1" } else { "r3" }) } else { None };
        let raw = says::values(&h, &heard, now, room, ask, &|id| id != "r2");
        let want = expected_values(&ms, now, room, ask);
        assert!(same(&answer(&raw), &want), "step {step}: values answer: {}", String::from_utf8_lossy(&raw));
        let raw = says::names(&h, ask, &|id| id != "r2");
        assert!(same(&answer(&raw), &exp_names), "step {step}: names answer");
    }
}
