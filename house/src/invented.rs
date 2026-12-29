//! A home that does not exist. It speaks like real devices, so that people can try the panel and the app before anything
//! touches a real lamp. Three things go wrong in it on purpose: lamp-11, lamp-12 and air-2.

use crate::heard::{Moment, Report, Values, Why};

pub const HOME: &str = r#"{"site":"site-1",
"rooms":[{"id":"room-1","name":"Kitchen"},{"id":"room-2","name":"Living room"},
{"id":"room-3","name":"Hall"},{"id":"room-4","name":"Bedroom"}],
"things":[
{"id":"lamp-1","room":"room-1","kind":"lamp","name":"Ceiling","dim_from":1,"dim_step":1},
{"id":"lamp-2","room":"room-1","kind":"lamp","name":"Counter","dim_from":5,"dim_step":0.5},
{"id":"lamp-3","room":"room-1","kind":"lamp","name":"Dining table","dim_from":10,"dim_step":1},
{"id":"lamp-4","room":"room-2","kind":"lamp","name":"Ceiling"},
{"id":"lamp-5","room":"room-2","kind":"lamp","name":"Reading lamp","dim_from":1,"dim_step":0.5},
{"id":"lamp-6","room":"room-2","kind":"lamp","name":"Floor lamp","dim_from":5,"dim_step":1},
{"id":"lamp-7","room":"room-3","kind":"lamp","name":"Ceiling","dim_from":1,"dim_step":1},
{"id":"lamp-8","room":"room-3","kind":"lamp","name":"Wall light","dim_from":5,"dim_step":0.5},
{"id":"lamp-9","room":"room-3","kind":"lamp","name":"Cupboard","dim_from":1,"dim_step":1},
{"id":"lamp-10","room":"room-4","kind":"lamp","name":"Ceiling","dim_from":5,"dim_step":0.5},
{"id":"lamp-11","room":"room-4","kind":"lamp","name":"Bedside","dim_from":1,"dim_step":1},
{"id":"lamp-12","room":"room-4","kind":"lamp","name":"Reading lamp","dim_from":5,"dim_step":0.5},
{"id":"air-1","room":"room-1","kind":"air","name":"Air"},
{"id":"air-2","room":"room-2","kind":"air","name":"Air"},
{"id":"air-3","room":"room-4","kind":"air","name":"Air"}]}"#;

const LAMP_WORD: u64 = 25_000;
const AIR_WORD: u64 = 60_000;
const NEVER: u64 = u64::MAX;
const GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
/// The lowest brightness and the step of each lamp, in hundredths of a percent, as they stand in `HOME`. lamp-4 has none.
const DIMS: [(u16, u16); 12] = [
    (100, 100),
    (500, 50),
    (1000, 100),
    (0, 0),
    (100, 50),
    (500, 100),
    (100, 100),
    (500, 50),
    (100, 100),
    (500, 50),
    (100, 100),
    (500, 50),
];

pub struct Invented {
    beginning: Moment,
    asked: Moment,
    things: Vec<Device>,
}

pub enum Said {
    Report(Report),
    Doubt { thing: String, at: Moment, why: Why },
}

enum Device {
    Lamp(Lamp),
    Air(Air),
}

struct Lamp {
    chance: Chance,
    on: bool,
    brightness: Option<u16>,
    from: u16,
    step: u16,
    next_word: u64,
    next_change: u64,
    /// When it says its next wrong word. Only lamp-11 does that.
    odd: u64,
    /// When it stops answering the next time, and when it is back. Only lamp-12 does that.
    silence: u64,
    back: Option<u64>,
}

struct Air {
    chance: Chance,
    temperature: i16,
    humidity: u16,
    co2: Option<u16>,
    next: u64,
}

struct Chance(u64);

impl Invented {
    pub fn new(chance: u64, now: Moment) -> Invented {
        let things = (0..15)
            .map(|index| {
                if index < 12 {
                    Device::Lamp(Lamp::new(index, chance))
                } else {
                    Device::Air(Air::new(index - 12, chance))
                }
            })
            .collect();
        Self { beginning: now, asked: now, things }
    }

    /// All words up to this moment, at most 1000 of them. The rest comes with the next calls.
    pub fn until(&mut self, now: Moment) -> Vec<Said> {
        if now < self.asked {
            return Vec::new();
        }
        self.asked = now;
        let limit = now.saturating_sub(self.beginning);
        let mut output = Vec::new();
        while output.len() < 1000 {
            let (at, index) = self.next_event();
            if at > limit {
                break;
            }
            let moment = self.beginning + at;
            let said = match &mut self.things[index] {
                Device::Lamp(lamp) => lamp.speak(index, at, moment),
                Device::Air(air) => air.speak(index - 12, at, moment),
            };
            output.push(said);
        }
        output
    }

    fn next_event(&self) -> (u64, usize) {
        let mut best = (NEVER, 0);
        for (index, device) in self.things.iter().enumerate() {
            let at = match device {
                Device::Lamp(lamp) => lamp.next(),
                Device::Air(air) => air.next,
            };
            // Keeping the first equal moment gives the order of HOME.
            if at < best.0 {
                best = (at, index);
            }
        }
        best
    }
}

impl Chance {
    fn new(seed: u64, thing: usize) -> Self {
        Self(seed.wrapping_add(GAMMA.wrapping_mul(thing as u64 + 1)))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(GAMMA);
        let mut number = self.0;
        number = (number ^ (number >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        number = (number ^ (number >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        number ^ (number >> 31)
    }

    fn below(&mut self, limit: u64) -> u64 {
        self.next() % limit
    }
}

fn id(kind: &str, index: usize) -> String {
    format!("{kind}-{}", index + 1)
}

fn action_wait(chance: &mut Chance) -> u64 {
    120_000 + chance.below(360_001)
}

fn brightness(from: u16, step: u16, chance: &mut Chance) -> u16 {
    let choices = u64::from((10_000 - from) / step) + 1;
    from + step * chance.below(choices) as u16
}

fn moved(value: i32, reach: i32, low: i32, high: i32, chance: &mut Chance) -> i32 {
    let delta = chance.below((reach * 2 + 1) as u64) as i32 - reach;
    (value + delta).clamp(low, high)
}

impl Lamp {
    fn new(index: usize, seed: u64) -> Self {
        let mut chance = Chance::new(seed, index);
        let on = chance.below(2) == 0;
        let (from, step) = DIMS[index];
        let current = if from == 0 { None } else { Some(brightness(from, step, &mut chance)) };
        let next_change = action_wait(&mut chance);
        Self {
            chance,
            on,
            brightness: current,
            from,
            step,
            next_word: 0,
            next_change,
            odd: if index == 10 { 420_000 } else { NEVER },
            silence: if index == 11 { 180_000 } else { NEVER },
            back: None,
        }
    }

    fn next(&self) -> u64 {
        if let Some(back) = self.back {
            back
        } else {
            self.next_word.min(self.next_change).min(self.odd).min(self.silence)
        }
    }

    fn speak(&mut self, index: usize, at: u64, moment: Moment) -> Said {
        if self.back == Some(at) {
            self.back = None;
            self.silence += 600_000;
            self.next_word = at + LAMP_WORD;
            self.next_change = at + action_wait(&mut self.chance);
            return self.report(index, moment, self.brightness);
        }
        if index == 11 && self.silence == at {
            self.back = Some(at + 120_000);
            return Said::Doubt { thing: id("lamp", index), at: moment, why: Why::Silent };
        }
        if index == 10 && self.odd == at {
            self.odd += 900_000;
            self.next_word = at + LAMP_WORD;
            // A coincident human action must not immediately hide the bad word.
            if self.next_change <= at {
                self.next_change = at + 1;
            }
            return self.report(index, moment, Some(12_000));
        }
        if self.next_change == at {
            self.change(at);
        }
        self.next_word = at + LAMP_WORD;
        self.report(index, moment, self.brightness)
    }

    fn change(&mut self, at: u64) {
        match self.brightness {
            Some(old) if self.chance.below(2) == 0 => {
                let mut new = brightness(self.from, self.step, &mut self.chance);
                if new == old {
                    new = if old == self.from { old + self.step } else { old - self.step };
                }
                self.brightness = Some(new);
            }
            _ => self.on = !self.on,
        }
        self.next_change = at + action_wait(&mut self.chance);
    }

    fn report(&self, index: usize, at: Moment, brightness: Option<u16>) -> Said {
        Said::Report(Report {
            thing: id("lamp", index),
            at,
            holds: 90,
            values: Values::Lamp { on: Some(self.on), brightness },
        })
    }
}

impl Air {
    fn new(index: usize, seed: u64) -> Self {
        let mut chance = Chance::new(seed, index + 12);
        let temperature = 1700 + chance.below(801) as i16;
        let humidity = 3500 + chance.below(3001) as u16;
        let co2 = if index == 2 { None } else { Some(400 + chance.below(1001) as u16) };
        Self { chance, temperature, humidity, co2, next: if index == 1 { 45_000 } else { 0 } }
    }

    fn speak(&mut self, index: usize, at: u64, moment: Moment) -> Said {
        let said = Said::Report(Report {
            thing: id("air", index),
            at: moment,
            holds: 180,
            values: Values::Air { temperature: Some(self.temperature), humidity: Some(self.humidity), co2: self.co2 },
        });
        self.next = at + AIR_WORD;
        self.temperature = moved(i32::from(self.temperature), 20, 1700, 2500, &mut self.chance) as i16;
        self.humidity = moved(i32::from(self.humidity), 100, 3500, 6500, &mut self.chance) as u16;
        if let Some(co2) = self.co2 {
            self.co2 = Some(moved(i32::from(co2), 40, 400, 1400, &mut self.chance) as u16);
        }
        said
    }
}
