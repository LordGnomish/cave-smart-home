use house::heard::{Heard, Moment, Taken, Values, Why};
use house::home::{Home, Kind};
use house::invented::{HOME, Invented, Said};
use house::says;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const HOUR: Moment = 3_600_000;
const TWO_HOURS: Moment = 2 * HOUR;
const ASK: &str = "0123456789012345678901";
type Word = (String, Moment, String);

fn drain(invented: &mut Invented, now: Moment, output: &mut Vec<Said>) {
    loop {
        let batch = invented.until(now);
        assert!(batch.len() <= 1000, "a call returned too many words");
        if batch.is_empty() {
            return;
        }
        output.extend(batch);
    }
}

fn story(chance: u64, calls: &[Moment]) -> Vec<Said> {
    let mut invented = Invented::new(chance, 0);
    let mut output = Vec::new();
    for &now in calls {
        drain(&mut invented, now, &mut output);
    }
    output
}

fn fingerprint(said: Said) -> Word {
    match said {
        Said::Report(report) => (report.thing, report.at, format!("{}:{:?}", report.holds, report.values)),
        Said::Doubt { thing, at, why } => (thing, at, format!("{why:?}")),
    }
}

fn fingerprints(said: Vec<Said>) -> Vec<Word> {
    said.into_iter().map(fingerprint).collect()
}

fn where_when(said: &Said) -> (&str, Moment) {
    match said {
        Said::Report(report) => (&report.thing, report.at),
        Said::Doubt { thing, at, .. } => (thing, *at),
    }
}

fn is_wrong_lamp_word(said: &Said, at: Moment) -> bool {
    matches!(said, Said::Report(report) if report.thing == "lamp-11" && report.at == at
        && matches!(report.values, Values::Lamp { brightness: Some(12_000), .. }))
}

#[test]
fn chunking_does_not_change_an_hour_and_caps_each_call() {
    let whole = fingerprints(story(9, &[HOUR]));
    let seconds: Vec<Moment> = (1000..=HOUR).step_by(1000).collect();
    assert_eq!(whole, fingerprints(story(9, &seconds)));

    let mut calls = Vec::new();
    let (mut now, mut random) = (0, 7_u64);
    while now < HOUR {
        random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        now = (now + 1000 + random % 23_000).min(HOUR);
        calls.push(now);
    }
    assert_eq!(whole, fingerprints(story(9, &calls)));
    assert!(whole.windows(2).all(|pair| pair[0].1 <= pair[1].1));
}

#[test]
fn a_year_is_drained_a_thousand_at_a_time_and_time_cannot_go_back() {
    const YEAR: Moment = 365 * 24 * HOUR;
    let mut invented = Invented::new(10, 0);
    for _ in 0..3 {
        assert_eq!(invented.until(YEAR).len(), 1000);
    }
    assert!(invented.until(YEAR - 1).is_empty());
    let mut last = Invented::new(5, u64::MAX - 100_000);
    assert_eq!(last.until(u64::MAX - 100_000).len(), 14);
    assert!(last.until(u64::MAX).len() > 40, "near the largest moment nothing stops");
}

#[test]
fn two_hours_pass_through_heard_with_only_the_planted_doubts() {
    let home = Home::read(HOME).expect("HOME is valid");
    let mut heard = Heard::new();
    let (mut unfit, mut silent) = (false, false);
    for said in story(17, &[TWO_HOURS]) {
        let wrong = is_wrong_lamp_word(&said, where_when(&said).1);
        let doubt = matches!(&said, Said::Doubt { .. });
        let (id, at) = where_when(&said);
        let id = id.to_owned();
        let taken = match said {
            Said::Report(report) => heard.hears(&home, report, at),
            Said::Doubt { thing, at, why } => heard.doubts(&home, &thing, why, at, at),
        };
        assert_ne!(taken, Taken::Dropped, "{id} at {at}");
        if id == "lamp-11" {
            unfit = wrong;
        } else if id == "lamp-12" {
            silent = doubt;
        }

        let bytes = says::values(&home, &heard, at, None, ASK, &|_| true);
        let answer: Value = serde_json::from_slice(&bytes).expect("values JSON");
        for thing in answer["things"].as_array().expect("a thing list") {
            let why = thing["why"].as_str();
            match thing["id"].as_str().expect("an id") {
                "lamp-11" => assert_eq!(why == Some("unfit"), unfit, "lamp-11 at {at}: {why:?}"),
                "lamp-12" => assert_eq!(why == Some("silent"), silent, "lamp-12 at {at}: {why:?}"),
                _ => assert!(why != Some("unfit") && why != Some("silent")),
            }
        }
    }
}

#[test]
fn two_days_of_values_stay_within_their_limits_and_steps() {
    let home = Home::read(HOME).expect("HOME is valid");
    let mut previous: HashMap<String, Values> = HashMap::new();
    for said in story(19, &[48 * HOUR]) {
        let Said::Report(report) = said else { continue };
        if matches!(report.values, Values::Lamp { brightness: Some(12_000), .. }) {
            assert_eq!(report.thing, "lamp-11");
            continue;
        }
        match report.values {
            Values::Lamp { on, brightness } => {
                assert_eq!(report.holds, 90);
                assert!(on.is_some());
                let thing = home.thing(&report.thing).expect("a known lamp");
                if let Some(dim) = &thing.dim {
                    let value = brightness.expect("brightness stays known while off");
                    let from = (dim.from.parse::<f64>().unwrap() * 100.0).round() as u16;
                    let step = (dim.step.parse::<f64>().unwrap() * 100.0).round() as u16;
                    assert!((from..=10_000).contains(&value));
                    assert_eq!(value % step, 0, "{} at {}", report.thing, report.at);
                } else {
                    assert_eq!(report.thing, "lamp-4");
                    assert!(brightness.is_none());
                }
            }
            Values::Air { temperature, humidity, co2 } => {
                assert_eq!(report.holds, 180);
                let temperature = temperature.expect("temperature");
                let humidity = humidity.expect("humidity");
                assert!((1700..=2500).contains(&temperature));
                assert!((3500..=6500).contains(&humidity));
                assert_eq!(co2.is_none(), report.thing == "air-3");
                if let Some(value) = co2 {
                    assert!((400..=1400).contains(&value));
                }
                if let Some(Values::Air { temperature: old_t, humidity: old_h, co2: old_c }) =
                    previous.get(&report.thing).copied()
                {
                    assert!((i32::from(temperature) - i32::from(old_t.unwrap())).abs() <= 20);
                    assert!((i32::from(humidity) - i32::from(old_h.unwrap())).abs() <= 100);
                    if let (Some(now), Some(before)) = (co2, old_c) {
                        assert!((i32::from(now) - i32::from(before)).abs() <= 40);
                    }
                }
            }
        }
        previous.insert(report.thing, report.values);
    }
}

#[test]
fn the_three_failures_repeat_at_their_moments() {
    let words = story(23, &[TWO_HOURS]);
    for start in [180_000, HOUR + 180_000] {
        assert!(words.iter().any(|said| matches!(said,
            Said::Doubt { thing, at, why: Why::Silent } if thing == "lamp-12" && *at == start)));
        assert!(words.iter().all(|said| {
            let (id, at) = where_when(said);
            id != "lamp-12" || at <= start || at >= start + 120_000
        }));
        assert!(words.iter().any(|said| matches!(said,
            Said::Report(report) if report.thing == "lamp-12" && report.at == start + 120_000)));
    }

    let mut air2 = words.iter().filter_map(|said| match said {
        Said::Report(report) if report.thing == "air-2" => Some(report.at),
        _ => None,
    });
    assert_eq!(air2.next(), Some(45_000));
    assert!(air2.any(|at| at == HOUR + 45_000));

    for at in [420_000, HOUR + 420_000] {
        assert!(words.iter().any(|said| is_wrong_lamp_word(said, at)));
        let next = words
            .iter()
            .filter_map(|said| match said {
                Said::Report(report) if report.thing == "lamp-11" && report.at > at => Some(report),
                _ => None,
            })
            .min_by_key(|report| report.at)
            .expect("a word after the wrong one");
        assert!(next.at <= at + 25_000);
        assert!(matches!(next.values, Values::Lamp { brightness: Some(value), .. } if value <= 10_000));
    }
}

#[test]
fn a_wrong_word_and_a_person_at_the_lamp_in_the_same_moment() {
    // With this number somebody uses lamp-11 at exactly the moment of its first wrong word.
    let words = story(447_470, &[TWO_HOURS]);
    let of_the_lamp: Vec<&Said> = words.iter().filter(|said| where_when(said) == ("lamp-11", 420_000)).collect();
    assert!(matches!(of_the_lamp[..], [wrong] if is_wrong_lamp_word(wrong, 420_000)), "the wrong word stands alone");
    assert!(words.iter().any(|said| where_when(said) == ("lamp-11", 420_001)), "the person comes right after it");
}

#[test]
fn healthy_things_never_stay_quiet_too_long() {
    let mut last = HashMap::new();
    for said in story(29, &[TWO_HOURS]) {
        let Said::Report(report) = said else { continue };
        if report.thing == "lamp-12" {
            continue;
        }
        let limit = if report.thing.starts_with("lamp-") { 25_000 } else { 60_000 };
        if let Some(previous) = last.insert(report.thing.clone(), report.at) {
            assert!(report.at - previous <= limit, "{} at {}", report.thing, report.at);
        } else if report.thing != "air-2" {
            assert_eq!(report.at, 0, "{} speaks at the beginning", report.thing);
        }
    }
}

#[test]
fn another_chance_tells_another_story() {
    assert_ne!(fingerprints(story(1, &[HOUR])), fingerprints(story(2, &[HOUR])));
}

#[test]
fn home_description_has_the_promised_rooms_and_capabilities() {
    let home = Home::read(HOME).expect("HOME is valid");
    assert_eq!(home.rooms().len(), 4);
    assert_eq!(home.things().len(), 15);
    for room in home.rooms() {
        let things: Vec<_> = home.things().iter().filter(|thing| thing.room == room.id).collect();
        let lamps = things.iter().filter(|thing| thing.kind == Kind::Lamp).count();
        let airs = things.iter().filter(|thing| thing.kind == Kind::Air).count();
        let names: HashSet<_> = things.iter().map(|thing| thing.name.as_str()).collect();
        assert!(lamps >= 2);
        assert_eq!(airs, if room.id == "room-3" { 0 } else { 1 });
        assert_eq!(names.len(), things.len());
    }
    for thing in home.things().iter().filter(|thing| thing.kind == Kind::Lamp) {
        if thing.id == "lamp-4" {
            assert!(thing.dim.is_none());
        } else {
            let step = &thing.dim.as_ref().expect("dimming fields").step;
            assert!(step == "1" || step == "0.5");
        }
    }
}

#[test]
fn everything_but_one_thermometer_speaks_in_the_first_moment() {
    let mut invented = Invented::new(31, HOUR);
    let first = invented.until(HOUR);
    let spoken: Vec<&str> = first.iter().map(|said| where_when(said).0).collect();
    let home = Home::read(HOME).expect("HOME is valid");
    let order: Vec<&str> = home.things().iter().map(|thing| thing.id.as_str()).filter(|id| *id != "air-2").collect();
    assert_eq!(spoken, order);
    assert!(first.iter().all(|said| where_when(said).1 == HOUR));
    let on = |wanted| {
        first.iter().any(|said| {
            matches!(said, Said::Report(report) if matches!(report.values, Values::Lamp { on, .. } if on == Some(wanted)))
        })
    };
    assert!(on(true) && on(false), "the lamps are not all the same");
}

#[test]
fn a_later_beginning_tells_the_same_story_later() {
    let mut later = Invented::new(9, 5 * HOUR);
    let mut words = Vec::new();
    drain(&mut later, 6 * HOUR, &mut words);
    let moved: Vec<Word> =
        fingerprints(story(9, &[HOUR])).into_iter().map(|(id, at, word)| (id, at + 5 * HOUR, word)).collect();
    assert_eq!(fingerprints(words), moved);
}

#[test]
fn somebody_uses_every_lamp_every_two_to_eight_minutes() {
    let mut last: HashMap<String, (Moment, Values)> = HashMap::new();
    let (mut switched, mut dimmed) = (0, 0);
    for said in story(37, &[24 * HOUR]) {
        if is_wrong_lamp_word(&said, where_when(&said).1) {
            continue;
        }
        let Said::Report(report) = said else { continue };
        let Values::Lamp { on, brightness } = report.values else { continue };
        let Some((since, Values::Lamp { on: was_on, brightness: was })) = last.get(&report.thing).copied() else {
            last.insert(report.thing, (report.at, report.values));
            continue;
        };
        if report.values == (Values::Lamp { on: was_on, brightness: was }) {
            // Nobody can use lamp-12 while it does not answer, and the waiting begins anew when it is back.
            let longest = if report.thing == "lamp-12" { 480_000 + 120_000 + 480_000 } else { 480_000 };
            assert!(report.at - since <= longest, "nobody used {} until {}", report.thing, report.at);
            continue;
        }
        assert!(since == 0 || report.at - since >= 120_000, "{} was used twice before {}", report.thing, report.at);
        assert!((on == was_on) != (brightness == was), "one use is one change: {} at {}", report.thing, report.at);
        if on == was_on {
            dimmed += 1
        } else {
            switched += 1
        }
        last.insert(report.thing, (report.at, report.values));
    }
    assert!(switched > 1000 && dimmed > 1000, "{switched} switched, {dimmed} dimmed");
}
