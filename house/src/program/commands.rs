//! What only the owner can do, and only at the machine itself. Up to now that is his word that the clock is right. He needs
//! it when the house has once believed a time that was too late. The time of the house never goes back, so it would answer
//! nobody until that time has come.

use super::kernel::{self, Clock};
use house::book_2::Book;
use house::keep::Keeper;
use house::settings::{Settings, Which};
use house::two_files::{self, TwoFiles};
use house::written::Written;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

const MONTHS: &str = "January February March April May June July August September October November December";
const DAYS: [u64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

const SAME_DISK: &str = "last_book: it lies on the same disk as the book, so one backup brings both back.";
/// Both files, each with its keeper, and the book that counts. The house and its command begin with it.
pub fn opens_the_book(settings: &Settings) -> Result<(TwoFiles, Written), String> {
    lie_on_two_disks(settings)?;
    let (book_keeper, book) = Keeper::open(settings.book()).map_err(|no| format!("book: {no}"))?;
    let (last_keeper, last) = Keeper::open(settings.last_book()).map_err(|no| format!("last_book: {no}"))?;
    let (files, text) =
        TwoFiles::starts(&book, &last, keeps(book_keeper), keeps(last_keeper)).map_err(|no| match no {
            two_files::No::SecondFile => "last_book: it is not right, so nobody knows which book is the last one.",
            two_files::No::OldBook => "book: it is older than the last one of this house.",
            two_files::No::OtherBook => "book: it is not the last one of this house.",
            two_files::No::Disk => "last_book: The disk refused it.",
        })?;
    let written = Written::read(&text).map_err(|sentence| format!("book: {sentence}"))?;
    Ok((files, written))
}

fn keeps(mut keeper: Keeper) -> two_files::Keep {
    Box::new(move |text| keeper.keep(text).is_ok())
}

/// Two people can try the invented home on any machine. Everybody else has a second disk that no backup holds.
fn lie_on_two_disks(settings: &Settings) -> Result<(), String> {
    let disk = |place: &str, way: &Path| {
        let folder = way.parent().ok_or_else(|| format!("{place}: it lies in no folder."))?;
        fs::metadata(folder).map(|about| about.dev()).map_err(|error| format!("{place}: {}.", error.kind()))
    };
    let is_the_same = disk("book", settings.book())? == disk("last_book", settings.last_book())?;
    if is_the_same && settings.home() != Which::Invented { Err(SAME_DISK.to_owned()) } else { Ok(()) }
}

pub fn the_clock_is_right(settings: &Settings, clock: &Clock) -> Result<(), String> {
    let (mut files, written) = opens_the_book(settings)?;
    let mut book = Book::new(written);
    let now = kernel::time().ok_or("clock: it stands before 1970.")?;
    let mut question = format!("This machine shows {}. That is the time of London in winter.\n", in_words(now));
    if clock.look().machine.is_none() {
        question += "Its kernel says that nobody has set the clock. The house needs that once after each boot.\n";
    }
    question += "When that is right, everybody has to sign in again.\n";
    says_yes(&question)?;
    // This is the time that he has seen, however long he has looked at it.
    book.the_owner_says_it_is(now);
    if files.keeps(&book.written().write()) { Ok(()) } else { Err("book: The disk refused it.".to_owned()) }
}

fn says(text: &str) -> Result<(), String> {
    let mut screen = io::stdout();
    screen
        .write_all(text.as_bytes())
        .and_then(|()| screen.flush())
        .map_err(|error| format!("screen: {}.", error.kind()))
}

/// Only the word yes goes on. Everything else, and everything that goes wrong, is an error.
fn says_yes(explains: &str) -> Result<(), String> {
    says(&format!("{explains}Write yes to go on: "))?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer).map_err(|error| format!("question: {}.", error.kind()))?;
    if answer.trim_end_matches('\n') == "yes" { Ok(()) } else { Err("Nothing was changed.".to_owned()) }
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
