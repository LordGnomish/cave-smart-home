//! What only the owner can do, and only at the machine itself: the first book of a home, a link for its very first person, one
//! for himself when he has lost every key, a book out of a backup, and his word that the clock is right. And the question
//! whether the house is well, which root may ask too.

use super::kernel::{self, Clock};
use super::{machine, reads};
use house::book_2::Book;
use house::door_says;
use house::forms::mark;
use house::keep::{self, Keeper};
use house::settings::{Settings, Which};
use house::two_files::{self, TwoFiles};
use house::written::Written;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

const MONTHS: &str = "January February March April May June July August September October November December";
const DAYS: [u64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

const FROM_A_BACKUP: &str = "The command book-from-backup makes a new pair out of a backup. Then the people stay, and \
    everybody has to sign in again.";
const ONE_IS_MISSING: &str = "book: one of its two files is there, and the other one is not.";
const SAME_DISK: &str = "last_book: it lies on the same disk as the book, so one backup brings both back.";
const NO_CLOCK: &str = "clock: nobody has set it since this machine has started. A new book needs the right time.";
const ONLY_THE_USER: &str = "user: only the user of the program can say this, for example with sudo -u.";

/// Both files, each with its keeper, and the book that counts. The house and every command begin with it.
pub fn opens_the_book(settings: &Settings) -> Result<(TwoFiles, Written), String> {
    lie_on_two_disks(settings)?;
    let (book_keeper, book) = Keeper::open(settings.book()).map_err(|no| format!("book: {no}"))?;
    let (last_keeper, last) = Keeper::open(settings.last_book()).map_err(|no| match no {
        keep::No::NotThere | keep::No::NotText | keep::No::TooLarge => format!("last_book: {no} {FROM_A_BACKUP}"),
        _ => format!("last_book: {no}"),
    })?;
    let (files, text) = TwoFiles::starts(&book, &last, keeps(book_keeper), keeps(last_keeper)).map_err(|no| {
        let sentence = match no {
            two_files::No::SecondFile => "last_book: it is not right, so nobody knows which book is the last one.",
            two_files::No::OldBook => "book: it is older than the last one of this house.",
            two_files::No::OtherBook => "book: it is not the last one of this house.",
            two_files::No::Disk => return "last_book: The disk refused it.".to_owned(),
        };
        format!("{sentence} {FROM_A_BACKUP}")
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

/// The folder of the book belongs to the user who runs the house.
fn owner(settings: &Settings) -> Result<u32, String> {
    let folder = settings.book().parent().ok_or_else(|| "book: it lies in no folder.".to_owned())?;
    fs::metadata(folder).map(|about| about.uid()).map_err(|error| format!("book: {}.", error.kind()))
}

/// What this program writes has to belong to the same user who will run the house.
fn only_the_user(settings: &Settings) -> Result<(), String> {
    let owner = owner(settings)?;
    let user = kernel::our_user().map_err(|error| format!("user: {}.", error.kind()))?;
    if owner == user { Ok(()) } else { Err(ONLY_THE_USER.to_owned()) }
}

/// Shows the line of the running house. When it is not well, the end is a 1 without another word: the line says why.
pub fn is_well(settings: &Settings) -> Result<(), String> {
    let (is_well, line) = machine::asks_is_well(settings.machine(), owner(settings)?)?;
    says(&format!("{line}\n"))?;
    if is_well { Ok(()) } else { std::process::exit(1) }
}

/// Without a book it makes one, in which nobody is known. With one it gets the link for the very first person.
pub fn first(settings: &Settings, clock: &Clock) -> Result<(), String> {
    only_the_user(settings)?;
    let link = || {
        gets_a_link(
            settings,
            "first",
            "This gets a link for the very first person. Whoever opens it is the owner of this home.\n",
            "The house says no. Somebody is known here already, or its clock does not count.",
        )
    };
    let look = || [settings.book(), settings.last_book()].map(|way| fs::symlink_metadata(way).is_ok());
    // A pair may belong to the running house, which holds both locks.
    if matches!(look(), [true, true]) {
        return link();
    }
    lie_on_two_disks(settings)?;
    let keepers = takes_both(settings)?;
    // The first look was without the locks. Another command may have made a pair in between.
    match look() {
        [false, false] => {
            let latest = clock.look().machine.ok_or(NO_CLOCK)?;
            let book = Written { latest, new_owner_key: None, people: Vec::new(), sessions: Vec::new() };
            writes_both(&book, keepers)?;
            says(
                "A new book was made. Nobody is known here yet.\nStart the house now. Then this command gets the first link.\n",
            )
        }
        [true, true] => {
            // The running house needs both locks before it can hear the request for this link.
            drop(keepers);
            link()
        }
        _ => Err(format!("{ONE_IS_MISSING} {FROM_A_BACKUP}")),
    }
}

pub fn owner_again(settings: &Settings) -> Result<(), String> {
    only_the_user(settings)?;
    gets_a_link(
        settings,
        "owner-again",
        "This gets a link for the owner, who has lost every key. As soon as the new key was used once, every other key of\n\
         the owner is gone, and everybody has to sign in again. For 30 days everybody is told so.\n",
        "The house says no. Nobody is known here yet, or its clock does not count.",
    )
}

/// Only the mark of the link goes to the house. The link itself is on this screen and nowhere else.
fn gets_a_link(settings: &Settings, what: &'static str, explains: &str, no: &str) -> Result<(), String> {
    says_yes(explains)?;
    let word = door_says::word(kernel::chance());
    let (way, link) = (settings.machine().to_owned(), mark(&word));
    if !machine::in_time(move || machine::asks(&way, what, &link))? {
        return Err(no.to_owned());
    }
    let address = settings.address().text();
    says(&format!("\n{address}/new#{word}\n\nOpen it on the phone within ten minutes. It works once.\n"))
}

/// The people of a backup, without a key and without a session, because one of them could have been taken away since then.
pub fn book_from_backup(settings: &Settings, file: &OsStr, clock: &Clock) -> Result<(), String> {
    only_the_user(settings)?;
    lie_on_two_disks(settings)?;
    let keepers = takes_both(settings)?;
    let book = TwoFiles::book_in(&reads("backup", file, keep::LIMIT as usize)?);
    let book = book.ok_or("backup: it is no copy of a book.")?;
    let people = Written::read(&book).map_err(|sentence| format!("backup: {sentence}"))?.only_people();
    let latest = clock.look().machine.ok_or(NO_CLOCK)?.max(people.latest);
    says_yes(&format!(
        "This backup knows {} people. They stay, and all their keys and sessions are gone.\nThe owner is the first who gets \
         in again, with the command owner-again.\n",
        people.people.len()
    ))?;
    writes_both(&Written { latest, ..people }, keepers)?;
    says("A new book was made out of the backup. Start the house now, and then say owner-again.\n")
}

/// Both rights are taken before anything changes, with the book first. For a backup this happens before it is read and
/// before anybody is asked.
fn takes_both(settings: &Settings) -> Result<(Keeper, Keeper), String> {
    let book = Keeper::over(settings.book()).map_err(|no| format!("book: {no}"))?;
    let last = Keeper::over(settings.last_book()).map_err(|no| format!("last_book: {no}"))?;
    Ok((book, last))
}

/// The book is written first, and both keepers stay here until the second file is written.
fn writes_both(written: &Written, keepers: (Keeper, Keeper)) -> Result<(), String> {
    let (mut book_keeper, mut last_keeper) = keepers;
    let (book, last) = TwoFiles::first(&written.write());
    book_keeper.keep(&book).map_err(|no| format!("book: {no}"))?;
    last_keeper.keep(&last).map_err(|no| format!("last_book: {no}"))?;
    Ok(())
}

pub fn the_clock_is_right(settings: &Settings, clock: &Clock) -> Result<(), String> {
    only_the_user(settings)?;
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
