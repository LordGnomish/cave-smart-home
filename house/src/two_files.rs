//! The book of the house, and a second file on another disk that says which book is the last one. A backup that is put
//! back brings an old book, and with it people and sessions that were taken away. The second file is in no backup, so the
//! house notices that and does not start. Each new book is announced in the second file first, then written, then
//! confirmed. So the two fit together whenever the power goes.

use crate::forms::mark;
use decisions::json::{self, Kind, Limits, Value};
use std::fmt;

const MAX: u64 = 9_007_199_254_740_991;
const FORM: &str = "house-last-book-1";
const JSON_LIMITS: Limits = Limits { bytes: 1024, deep: 2, values: 16, in_a_list: 4, keys: 4, in_a_text: 64 };

/// Puts this text into its file, and says whether it is surely there.
pub type Keep = Box<dyn FnMut(&str) -> bool + Send>;

/// Why the house does not start. The first one that is true is said.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum No {
    /// The second file is not right.
    SecondFile,
    /// The book is older than the last one.
    OldBook,
    /// It is not the book that the second file speaks of.
    OtherBook,
    /// The second file could not be written.
    Disk,
}

struct Stamp {
    number: u64,
    sha256: String,
}

struct Book {
    number: u64,
    text: String,
    sha256: String,
}

impl Book {
    fn new(number: u64, text: &str) -> Self {
        let file = book_text(number, text);
        Self { number, text: text.to_owned(), sha256: mark(&file) }
    }

    fn file(&self) -> String {
        book_text(self.number, &self.text)
    }

    fn has_stamp(&self, stamp: &Stamp) -> bool {
        self.number == stamp.number && self.sha256 == stamp.sha256
    }
}

enum Open {
    Book(Book),
    Second(Book),
}

pub struct TwoFiles {
    last: Book,
    open: Option<Open>,
    /// This start has put a book onto both disks.
    has_written: bool,
    keep_book: Keep,
    keep_second: Keep,
}

impl fmt::Debug for TwoFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TwoFiles").field("number", &self.last.number).finish()
    }
}

impl TwoFiles {
    /// The texts of both files for the very first book.
    pub fn first(book: &str) -> (String, String) {
        let book = Book::new(1, book);
        (book.file(), second_text(&book, None))
    }

    /// The book in a copy of its file, as a backup has it. Whether it is the last one nobody can say.
    pub fn book_in(book_file: &str) -> Option<String> {
        read_book(book_file).map(|book| book.text)
    }

    /// The two files as they stand on their disks, and the text of the book that counts.
    pub fn starts(
        book_file: &str,
        second_file: &str,
        keep_book: Keep,
        mut keep_second: Keep,
    ) -> Result<(TwoFiles, String), No> {
        let (last, next) = read_second(second_file).ok_or(No::SecondFile)?;
        let book = read_book(book_file).ok_or(No::OtherBook)?;
        if book.number < last.number {
            return Err(No::OldBook);
        }
        let counts = book.has_stamp(&last) || next.as_ref().is_some_and(|next| book.has_stamp(next));
        if !counts {
            return Err(No::OtherBook);
        }
        if next.is_some() && !keep_second(&second_text(&book, None)) {
            return Err(No::Disk);
        }
        let text = book.text.clone();
        let two_files = Self { last: book, open: None, has_written: false, keep_book, keep_second };
        Ok((two_files, text))
    }

    /// Whether this book is surely on both disks. After a no the steps that are missing come first, with the next call. The
    /// first book of a start is written also when it is the same one, so each yes means that this start could write.
    pub fn keeps(&mut self, book: &str) -> bool {
        if !self.finish_open() {
            return false;
        }
        self.begin(book)
    }

    fn finish_open(&mut self) -> bool {
        let book = match self.open.take() {
            Some(Open::Book(book)) => {
                if !(self.keep_book)(&book.file()) {
                    self.open = Some(Open::Book(book));
                    return false;
                }
                book
            }
            Some(Open::Second(book)) => book,
            None => return true,
        };
        if !(self.keep_second)(&second_text(&book, None)) {
            self.open = Some(Open::Second(book));
            return false;
        }
        (self.last, self.has_written) = (book, true);
        true
    }

    fn begin(&mut self, book: &str) -> bool {
        if self.has_written && book == self.last.text {
            return true;
        }
        if self.last.number == MAX {
            return false;
        }
        let next = Book::new(self.last.number + 1, book);
        let second = second_text(&self.last, Some(&next));
        if !(self.keep_second)(&second) {
            return false;
        }
        if !(self.keep_book)(&next.file()) {
            self.open = Some(Open::Book(next));
            return false;
        }
        if !(self.keep_second)(&second_text(&next, None)) {
            self.open = Some(Open::Second(next));
            return false;
        }
        (self.last, self.has_written) = (next, true);
        true
    }
}

fn book_text(number: u64, book: &str) -> String {
    let mut file = number.to_string();
    file.push('\n');
    file.push_str(book);
    file
}

fn second_text(last: &Book, next: Option<&Book>) -> String {
    let next = next.map_or_else(|| String::from("null"), slot);
    format!("{{\"form\":\"{FORM}\",\"last\":{},\"next\":{}}}", slot(last), next)
}

fn slot(book: &Book) -> String {
    format!("{{\"number\":{},\"sha256\":\"{}\"}}", book.number, book.sha256)
}

fn number(text: &str) -> Option<u64> {
    if text.is_empty() || text.starts_with('0') || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number: u64 = text.parse().ok()?;
    (number <= MAX).then_some(number)
}

fn read_book(file: &str) -> Option<Book> {
    let (digits, text) = file.split_once('\n')?;
    Some(Book { number: number(digits)?, text: text.to_owned(), sha256: mark(file) })
}

fn read_second(text: &str) -> Option<(Stamp, Option<Stamp>)> {
    let document = json::read(text.as_bytes(), JSON_LIMITS).ok()?;
    let (root, rest) = json::first(&document)?;
    if !rest.is_empty() || !keys(root, &["form", "last", "next"]) {
        return None;
    }
    if root.key("form")?.text()? != FORM {
        return None;
    }
    let last = read_stamp(root.key("last")?)?;
    let next_value = root.key("next")?;
    let next = if matches!(&next_value.entry.kind, Kind::Null) { None } else { Some(read_stamp(next_value)?) };
    let expected = last.number.checked_add(1).filter(|number| *number <= MAX);
    if next.as_ref().is_some_and(|next| Some(next.number) != expected) {
        return None;
    }
    Some((last, next))
}

fn read_stamp(value: Value<'_>) -> Option<Stamp> {
    if !keys(value, &["number", "sha256"]) {
        return None;
    }
    let number = number(value.key("number")?.number()?)?;
    let sha256 = value.key("sha256")?.text()?;
    let signs = sha256.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if sha256.len() != 64 || !signs {
        return None;
    }
    Some(Stamp { number, sha256: sha256.to_owned() })
}

fn keys(value: Value<'_>, wanted: &[&str]) -> bool {
    if !matches!(&value.entry.kind, Kind::Object) {
        return false;
    }
    let mut rest = value.inside;
    let mut count = 0;
    while let Some((entry, after)) = json::first(rest) {
        if !wanted.contains(&entry.entry.key.as_str()) {
            return false;
        }
        count += 1;
        rest = after;
    }
    count == wanted.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn open(book_file: &str, second_file: &str) -> (TwoFiles, String) {
        TwoFiles::starts(book_file, second_file, Box::new(|_| true), Box::new(|_| true)).unwrap()
    }

    fn contents(disk: &Arc<Mutex<String>>) -> String {
        disk.lock().unwrap().clone()
    }

    fn keeper(disk: &Arc<Mutex<String>>) -> Keep {
        let disk = Arc::clone(disk);
        Box::new(move |text| {
            *disk.lock().unwrap() = text.to_owned();
            true
        })
    }

    fn kept(book: &str) -> String {
        let files = TwoFiles::first("old");
        let book_disk = Arc::new(Mutex::new(files.0));
        let second_disk = Arc::new(Mutex::new(files.1));
        let (mut two, _) =
            TwoFiles::starts(&contents(&book_disk), &contents(&second_disk), keeper(&book_disk), keeper(&second_disk))
                .unwrap();
        assert!(two.keeps(book));
        open(&contents(&book_disk), &contents(&second_disk)).1
    }

    #[test]
    fn debug_shows_only_the_last_number() {
        let book = Book::new(41, "this book must not appear in Debug");
        let (two, _) = open(&book.file(), &second_text(&book, None));
        let debug = format!("{two:?}");
        assert_eq!(debug, "TwoFiles { number: 41 }");
        assert!(!debug.contains(book.text.as_str()));
        assert!(!debug.contains(book.sha256.as_str()));
    }

    #[test]
    fn empty_digits_and_newline_books_come_back_whole() {
        for book in ["", "123 digits\nand a newline", "\nbegins with a newline"] {
            let files = TwoFiles::first(book);
            assert_eq!(open(&files.0, &files.1).1, book);
            assert_eq!(kept(book), book);
        }
    }

    #[test]
    fn maximum_last_number_keeps_nothing() {
        let last = Book::new(MAX, "old");
        let (mut two, _) = TwoFiles::starts(
            &last.file(),
            &second_text(&last, None),
            Box::new(|_| panic!("the book file was kept")),
            Box::new(|_| panic!("the second file was kept")),
        )
        .unwrap();
        assert!(!two.keeps("new"));
    }
}
