//! The program around the parts: one connection to the house after the other, and as long as one
//! lives, one question to the bridge after the other.

mod house;
#[allow(unsafe_code)] // Two questions to the kernel. Everywhere else it is refused.
pub mod kernel;
pub mod log;

use decisions::hue::{Answer, Four, home};
use house::House;
use hue_reader::rounds::{Rounds, Step};
use hue_reader::things::{Things, Word};
use hue_reader::{Bridge, Question, Refusal};
use kernel::stopwatch;
use std::{convert::Infallible, path::PathBuf, thread, time::Duration};

pub struct Reader {
    pub bridge: Bridge,
    pub things: Things,
    pub socket: PathBuf,
    /// The number of the user of the house.
    pub house_user: u32,
    pub log: log::Log,
    /// The pause after `NoProof`.
    pub ten_minutes: u64,
    /// Before this moment nobody asks the bridge, also over a new connection to the house.
    pub not_before: u64,
}

impl Reader {
    /// There is no orderly end. Whoever wants this program to end kills it, at any moment.
    pub fn run(mut self) -> ! {
        let mut pause = 0;
        loop {
            let start = stopwatch();
            let Err(trouble) = self.tell_the_house();
            pause = pause_after(pause, stopwatch() - start);
            self.log.trouble(&trouble);
            thread::sleep(Duration::from_secs(pause));
        }
    }

    /// One connection to the house, up to its end. Nothing that was heard outlives it.
    fn tell_the_house(&mut self) -> Result<Infallible, String> {
        let mut house = House::connect(&self.socket, self.house_user)?;
        let mut rounds = Rounds::new();
        loop {
            match rounds.next(stopwatch()) {
                Step::WaitUntil(moment) => house.wait(moment)?,
                Step::Ask(question) => {
                    house.wait(0)?; // Nothing is asked when nobody listens any more.
                    self.ask(question, &mut rounds);
                    house.say(&self.words(&rounds))?;
                }
            }
        }
    }

    fn ask(&mut self, question: Question, rounds: &mut Rounds) {
        let asked = stopwatch();
        if asked < self.not_before {
            // This counts as a no, so the house still hears when the last answer is too old.
            return rounds.came(question, asked, None);
        }
        let answer = self.bridge.ask(question);
        let answer = answer.and_then(|it| is_good(&it).ok_or(Refusal::BadAnswer).map(|()| it));
        if let Err(refusal) = answer {
            let mut what = "The bridge has given no good answer";
            if refusal == Refusal::NoProof {
                what = "The other side could not show that it is our bridge";
                self.not_before = stopwatch() + self.ten_minutes;
            }
            self.log.trouble(&format!("{what}: {refusal:?}."));
        }
        rounds.came(question, asked, answer.ok());
    }

    /// All that is known now: a line for each thing. There is none before the lights were heard.
    fn words(&mut self, rounds: &Rounds) -> String {
        let Some(asked) = rounds.lights_asked() else { return String::new() };
        let home = home(rounds.answers(stopwatch()), 256); // This number is only for the screens.
        let count = self.things.not_there(&home);
        if count > 0 {
            let line = format!("Things of the list that no lamp at the bridge has: {count}.");
            self.log.trouble(&line);
        }
        self.things.says(&home, asked).iter().map(Word::line).collect()
    }
}

/// Whether [`home`] counts this answer: it has a list `data`, and nothing in its list `errors`. Any
/// other one must not take the place of the last good one. For [`home`] all four places are alike.
fn is_good(bytes: &[u8]) -> bool {
    let none = Answer { bytes: &[], good_connection: false, new_enough: false };
    let light = Answer { bytes, good_connection: true, new_enough: true };
    let four = Four { light, device: none, room: none, zigbee_connectivity: none };
    !home(four, 256).missing.light
}

/// The seconds until the next try, after the last pause and a connection that has lived for so
/// many milliseconds. Only one that has lived for 30 seconds was a good one.
fn pause_after(last: u64, lived: u64) -> u64 {
    if lived < 30_000 { (last * 2).clamp(1, 30) } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::pause_after;

    #[test]
    fn the_pauses_grow_until_a_connection_has_lived_for_thirty_seconds() {
        let mut pause = 0;
        let pauses = [0, 0, 29_999, 0, 0, 0, 0, 30_000, 0].map(|lived| {
            pause = pause_after(pause, lived);
            pause
        });
        assert_eq!(pauses, [1, 2, 4, 8, 16, 30, 30, 1, 2]);
    }
}
