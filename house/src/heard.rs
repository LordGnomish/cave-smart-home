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
    /// The moment of the last word about this thing, whether it was right or a doubt.
    last: Moment,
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

    /// `now` is the moment at which the house takes the report. A report that is older than the last word about its
    /// thing changes nothing. One that cannot be true is a doubt, also when it says that it comes from after `now`.
    pub fn hears(&mut self, home: &Home, report: Report, now: Moment) -> Taken {
        let kind = home.thing(&report.thing).map(|thing| thing.kind);
        let right_kind = matches!(
            (kind, &report.values),
            (Some(Kind::Lamp), Values::Lamp { .. }) | (Some(Kind::Air), Values::Air { .. })
        );
        if !right_kind {
            return Taken::Dropped;
        }
        let can_be_true = report.at <= now && (1..=86400).contains(&report.holds) && valid_values(&report.values);
        if !can_be_true {
            return self.doubts(home, &report.thing, Why::Unfit, report.at, now);
        }
        let memory = Memory { at: report.at, holds: report.holds, values: report.values };
        self.changes(&report.thing, report.at, |standing| (standing.memory, standing.doubt) = (Some(memory), None))
    }

    /// From this moment on the house does not stand behind what the thing has said, until it is heard again. One that says
    /// that it comes from after `now` counts as one of `now`. Otherwise no report could take it away before that moment.
    pub fn doubts(&mut self, home: &Home, thing: &str, why: Why, at: Moment, now: Moment) -> Taken {
        if home.thing(thing).is_none() {
            return Taken::Dropped;
        }
        self.changes(thing, at.min(now), |standing| standing.doubt = Some(why))
    }

    fn changes(&mut self, thing: &str, at: Moment, change: impl FnOnce(&mut Standing)) -> Taken {
        let standing = self.standings.entry(thing.to_owned()).or_default();
        if at < standing.last {
            return Taken::Dropped;
        }
        let before = picture(*standing);
        standing.last = at;
        change(standing);
        if picture(*standing) == before { Taken::Same } else { Taken::New }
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

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = r#"{"site":"site-1","rooms":[{"id":"room-1","name":"Room"}],
        "things":[{"id":"lamp-1","room":"room-1","kind":"lamp","name":"Lamp"}]}"#;

    fn report(at: Moment, brightness: u16) -> Report {
        let values = Values::Lamp { on: Some(true), brightness: Some(brightness) };
        Report { thing: "lamp-1".to_owned(), at, holds: 60, values }
    }

    /// A story: what comes in, at which moment, what the house says to it, and the doubt that is left.
    #[test]
    fn only_a_newer_word_that_is_right_takes_a_doubt_away() {
        let home = Home::read(HOME).expect("the home is right");
        let mut heard = Heard::new();
        let story = [
            ("a good one", report(100, 4000), 100, Taken::New, None),
            ("one from after now", report(201, 5000), 200, Taken::New, Some("unfit")),
            (
                "the time of that one has come, and nothing was heard",
                report(199, 5000),
                300,
                Taken::Dropped,
                Some("unfit"),
            ),
            ("a good one that is older than the wrong one", report(150, 6000), 301, Taken::Dropped, Some("unfit")),
            ("a good one from the same moment as the wrong one", report(200, 6000), 302, Taken::New, None),
            ("a wrong one", report(400, 10_001), 400, Taken::New, Some("unfit")),
            ("an old wrong one", report(100, 10_001), 401, Taken::Dropped, Some("unfit")),
            ("a new good one", report(402, 6000), 402, Taken::New, None),
        ];
        for (word, report, now, taken, why) in story {
            assert_eq!(heard.hears(&home, report, now), taken, "{word}");
            assert_eq!(heard.standing("lamp-1").why(), why, "{word}");
        }
        assert_eq!(heard.doubts(&home, "lamp-1", Why::Silent, 500, 500), Taken::New);
        assert_eq!(heard.hears(&home, report(499, 7000), 501), Taken::Dropped, "it was heard before the line broke");
        assert_eq!(heard.doubts(&home, "lamp-1", Why::Apart, 499, 499), Taken::Dropped, "an older doubt");
        assert_eq!(heard.standing("lamp-1").why(), Some("silent"));
        assert_eq!(heard.standing("lamp-1").memory.map(|memory| memory.at), Some(402), "what was known stays");
    }
}
