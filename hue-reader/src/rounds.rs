//! When the bridge is asked again, and for how long its last answer counts.

use crate::Question;
use decisions::hue::{Answer, Four};

/// So the reader knows what is a lamp before it hears the first one.
const ORDER: [Question; 4] =
    [Question::Devices, Question::Connections, Question::Rooms, Question::Lights];
const FIRST_PAUSE: u64 = 2_000;
const LIGHTS_FRESH: u64 = 15_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Ask(Question),
    WaitUntil(u64),
}

struct LastAnswer {
    bytes: Vec<u8>,
    asked: u64,
}

#[derive(Default)]
struct Round {
    due: u64,
    last: Option<LastAnswer>,
}

impl Round {
    fn answer(&self, now: u64, fresh_for: u64) -> Answer<'_> {
        match &self.last {
            Some(last) => Answer {
                bytes: &last.bytes,
                good_connection: true,
                // One that says it comes from the future is not new. Nobody knows how old it is.
                new_enough: now.checked_sub(last.asked).is_some_and(|age| age < fresh_for),
            },
            None => Answer { bytes: &[], good_connection: false, new_enough: false },
        }
    }
}

pub struct Rounds {
    rounds: Four<Round>,
    pause_until: u64,
    next_pause: u64,
}

impl Rounds {
    pub fn new() -> Rounds {
        Rounds {
            rounds: Four {
                light: Round::default(),
                device: Round::default(),
                room: Round::default(),
                zigbee_connectivity: Round::default(),
            },
            pause_until: 0,
            next_pause: FIRST_PAUSE,
        }
    }

    /// What the program does now. It does one thing after the other, so it says how a question went before it asks here
    /// again. Nothing here remembers that a question is out.
    pub fn next(&self, now: u64) -> Step {
        // Of two that are due since the same moment, this is the first one in the order.
        let first = ORDER.into_iter().min_by_key(|question| self.round(*question).due);
        let first = first.unwrap_or(Question::Lights);
        let due = self.round(first).due.max(self.pause_until);
        if due <= now { Step::Ask(first) } else { Step::WaitUntil(due) }
    }

    /// How a question went that was asked at this moment. Some is a whole answer of our bridge that can be read, and
    /// nothing else: it takes the place of the one before. After none there is a pause for all four, because it is the same
    /// bridge, and it gets longer each time in a row.
    pub fn came(&mut self, question: Question, asked: u64, answer: Option<Vec<u8>>) {
        match answer {
            Some(bytes) => {
                self.next_pause = FIRST_PAUSE;
                let round = self.round_mut(question);
                round.due = asked.saturating_add(again_after(question));
                round.last = Some(LastAnswer { bytes, asked });
            }
            None => {
                let end = asked.saturating_add(self.next_pause);
                self.next_pause = later_pause(self.next_pause);
                self.pause_until = end;
                self.round_mut(question).due = end;
            }
        }
    }

    /// What the bridge has said last, for [`decisions::hue::home`].
    pub fn answers(&self, now: u64) -> Four<Answer<'_>> {
        Four {
            light: self.rounds.light.answer(now, LIGHTS_FRESH),
            device: self.rounds.device.answer(now, 3_600_000),
            room: self.rounds.room.answer(now, 3_600_000),
            zigbee_connectivity: self.rounds.zigbee_connectivity.answer(now, 90_000),
        }
    }

    /// So a word to the house is never younger than what the lamp has said.
    pub fn lights_asked(&self) -> Option<u64> {
        self.rounds.light.last.as_ref().map(|last| last.asked)
    }

    /// When the last good answer about the lights stops to count.
    pub fn lights_old_at(&self) -> Option<u64> {
        self.rounds.light.last.as_ref().map(|last| last.asked.saturating_add(LIGHTS_FRESH))
    }

    /// Forgets every answer, but not when a question is due or how long the next pause is.
    pub fn forget(&mut self) {
        for question in ORDER {
            self.round_mut(question).last = None;
        }
    }

    fn round(&self, question: Question) -> &Round {
        match question {
            Question::Lights => &self.rounds.light,
            Question::Rooms => &self.rounds.room,
            Question::Devices => &self.rounds.device,
            Question::Connections => &self.rounds.zigbee_connectivity,
        }
    }

    fn round_mut(&mut self, question: Question) -> &mut Round {
        match question {
            Question::Lights => &mut self.rounds.light,
            Question::Rooms => &mut self.rounds.room,
            Question::Devices => &mut self.rounds.device,
            Question::Connections => &mut self.rounds.zigbee_connectivity,
        }
    }
}

impl Default for Rounds {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for Rounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Rounds { .. }")
    }
}

fn again_after(question: Question) -> u64 {
    match question {
        Question::Lights => 5_000,
        Question::Connections => 30_000,
        Question::Devices | Question::Rooms => 600_000,
    }
}

fn later_pause(pause: u64) -> u64 {
    match pause {
        2_000 => 4_000,
        4_000 => 8_000,
        8_000 => 16_000,
        _ => 30_000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_does_not_expose_an_answer() {
        let mut rounds = Rounds::new();
        rounds.came(Question::Lights, 7, Some(vec![1, 2, 3]));
        assert_eq!(format!("{rounds:?}"), "Rounds { .. }");
    }

    #[test]
    fn near_u64_max_with_all_questions_due_does_not_stop() {
        let mut rounds = Rounds::new();
        let asked = u64::MAX - 1;
        for question in ORDER {
            rounds.came(question, asked, Some(Vec::new()));
        }
        rounds.came(Question::Lights, asked, None);
        assert_eq!(rounds.next(asked), Step::WaitUntil(u64::MAX));
        assert_eq!(rounds.next(u64::MAX), Step::Ask(Question::Devices));
    }

    #[test]
    fn an_answer_from_the_future_is_not_new_enough() {
        let mut rounds = Rounds::new();
        rounds.came(Question::Lights, 40, Some(vec![1]));
        for (now, new_enough) in [(39, false), (40, true), (41, true)] {
            let light = rounds.answers(now).light;
            assert_eq!((light.new_enough, light.bytes), (new_enough, [1].as_slice()), "at {now}");
        }
    }

    #[test]
    fn an_empty_answer_is_a_good_answer() {
        let mut rounds = Rounds::new();
        rounds.came(Question::Lights, 40, Some(vec![]));
        let answers = rounds.answers(40);
        assert!(answers.light.bytes.is_empty());
        assert!(answers.light.good_connection);
        assert!(answers.light.new_enough);
        assert_eq!(rounds.lights_asked(), Some(40));
    }

    #[test]
    fn lights_old_at_follows_the_last_good_answer() {
        let mut rounds = Rounds::new();
        assert_eq!(rounds.lights_old_at(), None);
        rounds.came(Question::Lights, 100, None);
        assert_eq!(rounds.lights_old_at(), None);
        rounds.came(Question::Lights, 200, Some(vec![1]));
        assert_eq!(rounds.lights_old_at(), Some(15_200));
        rounds.came(Question::Lights, 300, None);
        assert_eq!(rounds.lights_old_at(), Some(15_200));
        rounds.came(Question::Lights, 400, Some(vec![2]));
        assert_eq!(rounds.lights_old_at(), Some(15_400));
    }

    #[test]
    fn forget_keeps_the_timetable_and_drops_every_answer() {
        let mut rounds = Rounds::new();
        for question in ORDER {
            rounds.came(question, 100, Some(vec![1]));
        }
        let next = rounds.next(0);
        rounds.forget();
        assert_eq!(rounds.next(0), next);
        assert_eq!(rounds.lights_asked(), None);
        assert_eq!(rounds.lights_old_at(), None);
        let answers = rounds.answers(100);
        for answer in [&answers.light, &answers.device, &answers.room, &answers.zigbee_connectivity]
        {
            assert!(!answer.good_connection);
            assert!(answer.bytes.is_empty());
        }
    }
}
