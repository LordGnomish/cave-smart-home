//! Reports from devices and doubts about them.

use crate::home::{Home, Kind};
use std::collections::HashMap;

/// Milliseconds on a stopwatch that cannot be set.
pub type Moment = u64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Values {
    Lamp { on: Option<bool>, brightness: Option<u16> },
    Air { temperature: Option<i16>, humidity: Option<u16>, co2: Option<u16> },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    Silent,
    Apart,
    Unfit,
}

impl Why {
    fn word(self) -> &'static str {
        match self {
            Self::Silent => "silent",
            Self::Apart => "apart",
            Self::Unfit => "unfit",
        }
    }
}

pub struct Report {
    pub thing: String,
    pub at: Moment,
    pub holds: u32,
    pub values: Values,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taken {
    New,
    Same,
    Dropped,
}

#[derive(Clone, Copy)]
pub(crate) struct Memory {
    pub at: Moment,
    pub holds: u32,
    pub values: Values,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Standing {
    pub memory: Option<Memory>,
    doubt: Option<Why>,
}

impl Standing {
    pub(crate) fn why(&self) -> Option<&'static str> {
        if let Some(why) = self.doubt {
            Some(why.word())
        } else if self.memory.is_none() {
            Some("unseen")
        } else {
            None
        }
    }
}

/// What the house has taken for each thing.
#[derive(Default)]
pub struct Heard {
    standings: HashMap<String, Standing>,
}

impl Heard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn hears(&mut self, home: &Home, report: Report) -> Taken {
        let Some(thing) = home.thing(&report.thing) else {
            return Taken::Dropped;
        };
        let right_kind =
            matches!((thing.kind, &report.values), (Kind::Lamp, Values::Lamp { .. }) | (Kind::Air, Values::Air { .. }));
        if !right_kind {
            return Taken::Dropped;
        }

        let before = self.standing(&report.thing);
        if before.memory.is_some_and(|memory| report.at < memory.at) {
            return Taken::Dropped;
        }

        let valid = (1..=86400).contains(&report.holds) && valid_values(&report.values);
        let after = if valid {
            let standing = Standing {
                memory: Some(Memory { at: report.at, holds: report.holds, values: report.values }),
                doubt: None,
            };
            self.standings.insert(report.thing, standing);
            standing
        } else {
            let standing = self.standings.entry(report.thing).or_default();
            standing.doubt = Some(Why::Unfit);
            *standing
        };
        if picture(before) == picture(after) { Taken::Same } else { Taken::New }
    }

    pub fn doubts(&mut self, home: &Home, thing: &str, why: Why) -> Taken {
        if home.thing(thing).is_none() {
            return Taken::Dropped;
        }
        let before = self.standing(thing);
        let standing = self.standings.entry(thing.to_owned()).or_default();
        standing.doubt = Some(why);
        let after = *standing;
        if picture(before) == picture(after) { Taken::Same } else { Taken::New }
    }

    pub(crate) fn standing(&self, thing: &str) -> Standing {
        self.standings.get(thing).copied().unwrap_or_default()
    }
}

fn valid_values(values: &Values) -> bool {
    match *values {
        Values::Lamp { on, brightness } => {
            (on.is_some() || brightness.is_some()) && brightness.is_none_or(|value| value <= 10000)
        }
        Values::Air { temperature, humidity, co2 } => {
            (temperature.is_some() || humidity.is_some() || co2.is_some())
                && temperature.is_none_or(|value| (-6000..=10000).contains(&value))
                && humidity.is_none_or(|value| value <= 10000)
                && co2.is_none_or(|value| value <= 20000)
        }
    }
}

fn picture(standing: Standing) -> (Option<Values>, Option<&'static str>) {
    (standing.memory.map(|memory| memory.values), standing.why())
}
