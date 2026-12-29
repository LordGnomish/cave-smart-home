//! The owner says at the machine itself that its clock is right. He needs this when the house has once believed a time
//! that was too late. The time of the house never goes back, so it would answer nobody until that time has come.

use super::clocks;
use house::book::Book;
use house::keep::Keeper;
use std::io::{self, Write};

const MONTHS: &str = "January February March April May June July August September October November December";
const DAYS: [u64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// Only a yes changes the book. Everything else, and everything that goes wrong, is an error.
pub fn says_that_the_clock_is_right(mut keeper: Keeper, mut book: Book, clock_is_set: bool) -> Result<(), String> {
    let now = clocks::time().ok_or("clock: it stands before 1970.")?;
    let mut question = format!("This machine shows {}. That is the time of London in winter.\n", in_words(now));
    if clocks::look(clock_is_set).machine.is_none() {
        question += "Its kernel says that nobody has set the clock yet. Until then the house answers nobody.\n";
    }
    question += "Is the time right? Then write yes, and everybody has to sign in again: ";
    let (mut screen, mut answer) = (io::stdout(), String::new());
    let shown = screen.write_all(question.as_bytes()).and_then(|()| screen.flush());
    let heard = shown.and_then(|()| io::stdin().read_line(&mut answer));
    heard.map_err(|error| format!("question: {}.", error.kind()))?;
    if answer.trim_end_matches('\n') != "yes" {
        return Err("Nothing was changed.".to_owned());
    }
    // This is the time that he has seen, however long he has looked at it.
    book.the_owner_says_it_is(now);
    keeper.keep(&book.write()).map_err(|no| format!("book: {no}"))
}

/// A moment as people write it, in UTC.
fn in_words(moment: u64) -> String {
    let (hour, minute, mut days) = (moment / 3_600_000 % 24, moment / 60_000 % 60, moment / 86_400_000);
    let mut year = 1970_u64;
    loop {
        let is_leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        for (month, length) in MONTHS.split(' ').zip(DAYS) {
            let length = length + u64::from(is_leap && month == "February");
            if days < length {
                return format!("{} {month} {year}, {hour:02}:{minute:02} UTC", days + 1);
            }
            days -= length;
        }
        year += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::in_words;

    #[test]
    fn a_moment_is_written_as_people_write_it() {
        let cases = [
            (0, "1 January 1970, 00:00 UTC"),
            (951_825_599_999, "29 February 2000, 11:59 UTC"),
            (4_107_542_400_000, "1 March 2100, 00:00 UTC"),
        ];
        for (moment, words) in cases {
            assert_eq!(in_words(moment), words);
        }
    }
}
