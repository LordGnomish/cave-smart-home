//! How often somebody who has not signed in may knock at the door.

use crate::heard::Moment;
use std::collections::HashMap;
use std::fmt;

const ONE_ADDRESS: u64 = 10;
const ONE_ADDRESS_EVERY: Moment = 500;
const ALL_TOGETHER: u64 = 30;
const ALL_TOGETHER_EVERY: Moment = 100;
const ADDRESS_LIMIT: usize = 64;
const MOST_ADDRESSES: usize = 64;

#[derive(Clone, Copy)]
struct Reserve {
    full_at: Moment,
    /// How many were taken since then.
    taken: u64,
}

impl Reserve {
    fn full(now: Moment) -> Self {
        Self { full_at: now, taken: 0 }
    }

    /// How many are left now. It is counted from the moment at which it was last full, however often somebody looks.
    fn left(&mut self, now: Moment, most: u64, every: Moment) -> u64 {
        let left = (most + (now - self.full_at) / every).saturating_sub(self.taken).min(most);
        if left == most {
            *self = Self::full(now);
        }
        left
    }
}

/// How often the house answers somebody who has not signed in.
pub struct Measure {
    by_address: HashMap<String, Reserve>,
    together: Reserve,
    latest: Moment,
}

impl Measure {
    /// Makes a measure whose reserves are full.
    pub fn new() -> Self {
        Self { by_address: HashMap::new(), together: Reserve::full(0), latest: 0 }
    }

    /// Says whether one more question from `address` may be answered at `now`.
    pub fn lets(&mut self, address: &str, now: Moment) -> bool {
        if address.len() > ADDRESS_LIMIT {
            return false;
        }
        let now = now.max(self.latest);
        self.latest = now;
        self.by_address.retain(|_, reserve| reserve.left(now, ONE_ADDRESS, ONE_ADDRESS_EVERY) < ONE_ADDRESS);
        let mut reserve = match self.by_address.get(address) {
            Some(known) => *known,
            // All together are let so seldom that it never comes to this. But nobody has to calculate that to be sure.
            None if self.by_address.len() >= MOST_ADDRESSES => return false,
            None => Reserve::full(now),
        };
        let own = reserve.left(now, ONE_ADDRESS, ONE_ADDRESS_EVERY);
        let together = self.together.left(now, ALL_TOGETHER, ALL_TOGETHER_EVERY);
        if own == 0 || together == 0 {
            return false;
        }
        reserve.taken += 1;
        self.together.taken += 1;
        self.by_address.insert(address.to_owned(), reserve);
        true
    }
}

impl Default for Measure {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for Measure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Measure remembers {} addresses", self.by_address.len())
    }
}

#[cfg(test)]
mod tests {
    use super::{Measure, Reserve};

    #[test]
    fn debug_does_not_name_the_address() {
        let mut measure = Measure::new();
        assert!(measure.lets("the-door", 0));
        let text = format!("{measure:?}");
        assert!(!text.contains("the-door"));
        assert!(text.contains('1'));
    }

    #[test]
    fn address_of_64_and_65_bytes_and_an_empty_one() {
        let mut measure = Measure::new();
        let sixty_four_bytes = "ä".repeat(32);
        let mut sixty_five_bytes = sixty_four_bytes.clone();
        sixty_five_bytes.push('a');
        assert_eq!(sixty_four_bytes.len(), 64);
        assert_eq!(sixty_five_bytes.len(), 65);
        assert!(measure.lets(&sixty_four_bytes, 0));
        assert!(!measure.lets(&sixty_five_bytes, 0));
        for _ in 0..10 {
            assert!(measure.lets("", 0));
        }
        assert!(!measure.lets("", 0));
    }

    #[test]
    fn a_new_address_is_refused_when_64_are_remembered_and_a_known_one_is_let() {
        let mut measure = Measure::new();
        for number in 0..63 {
            measure.by_address.insert(number.to_string(), Reserve { full_at: 0, taken: 1 });
        }
        assert!(measure.lets("the 64th", 0));
        assert!(!measure.lets("the 65th", 0));
        assert!(measure.lets("the 64th", 0) && measure.lets("7", 0));
        assert!(measure.lets("the 65th", 500), "all but two are forgotten");
    }

    #[test]
    fn largest_moment_and_one_more_after_it() {
        let mut measure = Measure::new();
        assert!(measure.lets("door", u64::MAX));
        assert!(measure.lets("door", u64::MAX));
    }
}
