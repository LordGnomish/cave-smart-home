//! Tests for `house::two_files`, written from the card alone.
//!
//! Every case has a word, and a failing message names its case.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use house::two_files::{Keep, No, TwoFiles};
use sha2::{Digest, Sha256};

/// The biggest number a book may have.
const MAX: u64 = 9_007_199_254_740_991;
/// The one form of the second file.
const FORM: &str = "house-last-book-1";
/// The limits the second file is read with.
const LIMITS: decisions::json::Limits =
    decisions::json::Limits { bytes: 1024, deep: 2, values: 16, in_a_list: 4, keys: 4, in_a_text: 64 };

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The checksum of a whole file of a book, as 64 signs.
fn sha(file: &str) -> String {
    Sha256::digest(file.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// The file of a book: the number, one newline, the text.
fn book_file(number: u64, book: &str) -> String {
    format!("{number}\n{book}")
}

/// One `last` or `next` of the second file.
fn entry(number: u64, sum: &str) -> String {
    format!("{{\"number\":{number},\"sha256\":\"{sum}\"}}")
}

/// A whole second file, written the one right way.
fn second_file(last: (u64, &str), next: Option<(u64, &str)>) -> String {
    let last_sum = sha(&book_file(last.0, last.1));
    let next_text = match next {
        None => "null".to_string(),
        Some((n, b)) => entry(n, &sha(&book_file(n, b))),
    };
    let text = format!("{{\"form\":\"{FORM}\",\"last\":{},\"next\":{next_text}}}", entry(last.0, &last_sum));
    assert!(
        decisions::json::read(text.as_bytes(), LIMITS).is_ok(),
        "test built a second file the reader refuses: {text}"
    );
    text
}

/// The number at the front of a file of a book.
fn number_of(file: &str) -> u64 {
    file.split('\n').next().unwrap_or("").parse().unwrap_or(0)
}

/// Which file a call writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum File {
    Book,
    Second,
}

/// What happens at one write: it works, or false with the old text, or false with the new text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Land,
    FailOld,
    FailNew,
}

/// What a kill after a write must still see: the last number with a true.
struct Check {
    last_true: u64,
}

/// A small disk: two files, a list of what happens at each write, and the calls.
struct Disk {
    book: String,
    second: String,
    script: VecDeque<Step>,
    calls: Vec<(File, String)>,
    check: Option<Arc<Mutex<Check>>>,
    case: String,
}

impl Disk {
    fn new(book: String, second: String) -> Self {
        Disk { book, second, script: VecDeque::new(), calls: Vec::new(), check: None, case: String::new() }
    }

    fn write(&mut self, file: File, text: &str) -> bool {
        self.calls.push((file, text.to_string()));
        let step = self.script.pop_front().unwrap_or(Step::Land);
        if step != Step::FailOld {
            if file == File::Book { self.book = text.to_string() } else { self.second = text.to_string() }
        }
        if let Some(check) = &self.check {
            check_starts(&self.book, &self.second, lock(check).last_true, &self.case);
        }
        step == Step::Land
    }
}

/// starts with two given texts.
fn starts_on_texts(book: &str, second: &str) -> Result<(TwoFiles, String), No> {
    starts_on(&Arc::new(Mutex::new(Disk::new(book.to_string(), second.to_string()))))
}

/// starts with what stands in the two files of the disk.
fn starts_on(disk: &Arc<Mutex<Disk>>) -> Result<(TwoFiles, String), No> {
    let (book, second) = {
        let d = lock(disk);
        (d.book.clone(), d.second.clone())
    };
    let (keep_book, keep_second) = keeps_of(disk);
    TwoFiles::starts(&book, &second, keep_book, keep_second)
}

/// starts that must work.
fn start(disk: &Arc<Mutex<Disk>>) -> (TwoFiles, String) {
    starts_on(disk).unwrap_or_else(|no| panic!("starts refuses: {no:?}"))
}

/// The two files with the text of the book, or why it does not start.
type Start = Result<(TwoFiles, String), No>;

/// starts with two given texts; the keeps write to a fresh disk with a script.
fn try_starts(book: &str, second: &str, script: &[Step]) -> (Start, Arc<Mutex<Disk>>) {
    let disk = Arc::new(Mutex::new(Disk::new(book.to_string(), second.to_string())));
    lock(&disk).script = script.iter().copied().collect();
    (starts_on(&disk), disk)
}

/// The two functions that keep a text, bound to one disk.
fn keeps_of(disk: &Arc<Mutex<Disk>>) -> (Keep, Keep) {
    let for_book = disk.clone();
    let keep_book: Keep = Box::new(move |text: &str| lock(&for_book).write(File::Book, text));
    let for_second = disk.clone();
    let keep_second: Keep = Box::new(move |text: &str| lock(&for_second).write(File::Second, text));
    (keep_book, keep_second)
}

/// What starts gives for the two files that stand in the disk now, without touching it.
fn observe(disk: &Arc<Mutex<Disk>>) -> String {
    let (book, second) = {
        let d = lock(disk);
        (d.book.clone(), d.second.clone())
    };
    starts_on_texts(&book, &second).unwrap_or_else(|no| panic!("the two files do not belong together: {no:?}")).1
}

/// A kill after a write: starts on what stands there must still give a book that is not older.
fn check_starts(book: &str, second: &str, last_true: u64, case: &str) {
    if let Err(no) = starts_on_texts(book, second) {
        panic!("{case}: starts refuses what stands there: {no:?}")
    }
    let number = number_of(book);
    assert!(number >= last_true, "{case}: starts gives number {number}, last true is {last_true}");
}

/// That the recorded calls are exactly these texts in this order.
fn calls_are(calls: &[(File, String)], want: &[(File, String)], case: &str) {
    let n = calls.len();
    assert!(n == want.len(), "{case}: {n} calls, want {}: {calls:?}", want.len());
    for (i, (file, text)) in want.iter().enumerate() {
        assert!(
            calls[i].0 == *file && calls[i].1 == *text,
            "{case}: call {i} is {:?}, want {file:?} {text:?}",
            calls[i]
        );
    }
}

/// A small fixed rule for chance.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.0
    }
}

/// One write that says false, now and then.
fn maybe_fail(disk: &Arc<Mutex<Disk>>, rng: &mut Rng) {
    if rng.next() % 3 == 0 {
        let step = if rng.next() % 2 == 0 { Step::FailOld } else { Step::FailNew };
        lock(disk).script.push_back(step);
    }
}

/// After a true keeps, the last true number is the one in the file of the book.
fn bump(disk: &Arc<Mutex<Disk>>, check: &Arc<Mutex<Check>>, last_true: &mut u64) {
    *last_true = number_of(&lock(disk).book);
    lock(check).last_true = *last_true;
}

#[test]
fn first_then_starts_is_the_same_book_and_no_call() {
    let (book, second) = TwoFiles::first("alpha");
    assert!(book == book_file(1, "alpha"), "first book file is {book:?}");
    assert!(second == second_file((1, "alpha"), None), "first second file is {second:?}");
    let disk = Arc::new(Mutex::new(Disk::new(book, second)));
    let (_tf, text) = start(&disk);
    assert!(text == "alpha", "starts gives {text:?}");
    assert!(lock(&disk).calls.is_empty(), "no function is called");
}

#[test]
fn debug_names_only_the_number_of_the_last_book() {
    let (book, second) = TwoFiles::first("alpha");
    let disk = Arc::new(Mutex::new(Disk::new(book, second)));
    let (mut tf, _) = start(&disk);
    assert!(tf.keeps("beta"), "keeps works");
    let debug = format!("{tf:?}");
    assert!(debug == "TwoFiles { number: 2 }", "Debug is {debug:?}");
}

#[test]
fn one_keeps_writes_the_three_texts_in_order() {
    let (book, second) = TwoFiles::first("one");
    let disk = Arc::new(Mutex::new(Disk::new(book, second)));
    let (mut tf, text) = start(&disk);
    assert!(text == "one", "starts gives {text:?}");
    assert!(tf.keeps("two"), "keeps works");
    let want = [
        (File::Second, second_file((1, "one"), Some((2, "two")))),
        (File::Book, book_file(2, "two")),
        (File::Second, second_file((2, "two"), None)),
    ];
    let d = lock(&disk);
    calls_are(&d.calls, &want, "one keeps");
    assert!(d.book == book_file(2, "two") && d.second == second_file((2, "two"), None), "the disk holds the new book");
}

#[test]
fn each_write_behaviour_at_each_step_then_starts() {
    let steps = [(0, "first"), (1, "second"), (2, "third")];
    let behaviours = [
        (Step::Land, "works"),
        (Step::FailOld, "false and the old text stays"),
        (Step::FailNew, "false and the new text stands"),
    ];
    for (step, step_name) in steps {
        for (behaviour, behaviour_name) in behaviours {
            let case = format!("{behaviour_name} at the {step_name} step");
            let (book, second) = TwoFiles::first("old");
            let disk = Arc::new(Mutex::new(Disk::new(book, second)));
            let (mut tf, _) = start(&disk);
            lock(&disk).script = (0..3).map(|i| if i == step { behaviour } else { Step::Land }).collect();
            let ok = tf.keeps("new");
            assert_eq!(ok, behaviour == Step::Land, "{case}: keeps is {ok}");
            let seen = observe(&disk);
            assert!(seen == "old" || seen == "new", "{case}: starts gives {seen:?}");
        }
    }
}

#[test]
fn five_false_at_one_step_then_true() {
    for (step, step_name) in [(0, "first"), (1, "second"), (2, "third")] {
        let case = format!("five false at the {step_name} step");
        let (book, second) = TwoFiles::first("start");
        let disk = Arc::new(Mutex::new(Disk::new(book, second)));
        let (mut tf, _) = start(&disk);
        for round in 1..=5 {
            let script: VecDeque<Step> = if step == 0 || round > 1 {
                [Step::FailOld].into_iter().collect()
            } else {
                (0..=step).map(|i| if i == step { Step::FailOld } else { Step::Land }).collect()
            };
            lock(&disk).script = script;
            let refused = format!("refused {round}");
            assert!(!tf.keeps(&refused), "{case}, round {round}");
            let seen = observe(&disk);
            assert!(seen == "start" || seen == "refused 1", "{case}, round {round}: starts gives {seen:?}");
        }
        lock(&disk).script.clear();
        assert!(tf.keeps("final"), "{case}: the last keeps works");
        let seen = observe(&disk);
        assert!(seen == "final", "{case}: at the end starts gives {seen:?}");
    }
}

#[test]
fn fifty_books_killed_after_every_write() {
    let books: Vec<String> = (1..=50).map(|i| format!("story {i}")).collect();
    let (book, second) = TwoFiles::first(&books[0]);
    let disk = Arc::new(Mutex::new(Disk::new(book, second)));
    let check = Arc::new(Mutex::new(Check { last_true: 1 }));
    {
        let mut d = lock(&disk);
        d.check = Some(check.clone());
        d.case = "fifty books".to_string();
    }
    let (mut tf, text) = start(&disk);
    assert!(text == books[0], "starts gives {text:?}");
    for (book, number) in books.iter().zip(1..).skip(1) {
        assert!(tf.keeps(book), "keeps {book}");
        lock(&check).last_true = number;
    }
    let seen = observe(&disk);
    assert!(seen == books[49], "at the end starts gives {seen:?}");
}

#[test]
fn old_book_files_and_older_second_files_do_not_count() {
    let books: Vec<String> = (1..=51).map(|i| format!("tale {i}")).collect();
    let (first_book, first_second) = TwoFiles::first(&books[0]);
    let disk = Arc::new(Mutex::new(Disk::new(first_book.clone(), first_second.clone())));
    let (mut tf, _) = start(&disk);
    for book in &books[1..] {
        assert!(tf.keeps(book), "keeps {book}");
    }
    let (end_book, end_second, book_files, second_files) = {
        let d = lock(&disk);
        let mut book_files = vec![first_book.clone()];
        let mut second_files = vec![first_second.clone()];
        for (file, text) in &d.calls {
            if *file == File::Book { book_files.push(text.clone()) } else { second_files.push(text.clone()) }
        }
        (d.book.clone(), d.second.clone(), book_files, second_files)
    };
    for (i, file) in book_files[..50].iter().enumerate() {
        let case = format!("book file {} of the fifty from before with the end second file", i + 1);
        let (result, _) = try_starts(file, &end_second, &[]);
        assert_eq!(result.err(), Some(No::OldBook), "{case}");
    }
    let names_end = second_file((50, &books[49]), Some((51, &books[50])));
    for (i, second) in second_files[..second_files.len() - 1].iter().enumerate() {
        let case = format!("end book file with second file {} from before", i + 1);
        let (result, _) = try_starts(&end_book, second, &[]);
        if second == &names_end {
            let Ok((_tf, text)) = result else { panic!("{case}: starts refuses a pair that names the end book") };
            assert!(text == books[50], "{case}: starts gives {text:?}");
        } else {
            assert_eq!(result.err(), Some(No::OtherBook), "{case}");
        }
    }
}

#[test]
fn right_number_with_a_changed_text_is_other_book() {
    let (_, second) = TwoFiles::first("base");
    let cases: Vec<(&str, String)> = vec![
        ("one byte more", book_file(1, "baseX")),
        ("one byte less", book_file(1, "bas")),
        ("one byte other", book_file(1, "Xase")),
        ("no text at all", book_file(1, "")),
        ("tomorrow with the old text", book_file(2, "base")),
        ("tomorrow with another text", book_file(2, "tomorrow")),
    ];
    for (name, file) in cases {
        let (result, _) = try_starts(&file, &second, &[]);
        assert_eq!(result.err(), Some(No::OtherBook), "case {name}");
    }
    let with_next = second_file((1, "base"), Some((2, "next")));
    for (name, file) in
        [("next number, one byte more", book_file(2, "nextX")), ("next number, no text", book_file(2, ""))]
    {
        let (result, _) = try_starts(&file, &with_next, &[]);
        assert_eq!(result.err(), Some(No::OtherBook), "case {name}");
    }
}

#[test]
fn a_next_that_is_there_is_kept_away_before_ok() {
    let with_next = second_file((1, "base"), Some((2, "next")));
    let (result, disk) = try_starts(&book_file(1, "base"), &with_next, &[]);
    let Ok((_tf, text)) = result else { panic!("starts refuses a pair that belongs together") };
    assert!(text == "base", "starts gives {text:?}");
    calls_are(&lock(&disk).calls, &[(File::Second, second_file((1, "base"), None))], "book is last, next is there");
    let (result, disk) = try_starts(&book_file(2, "next"), &with_next, &[]);
    let Ok((_tf, text)) = result else { panic!("starts refuses a pair that belongs together") };
    assert!(text == "next", "starts gives {text:?}");
    calls_are(&lock(&disk).calls, &[(File::Second, second_file((2, "next"), None))], "book is next");
    let (result, disk) = try_starts(&book_file(1, "base"), &with_next, &[Step::FailOld]);
    assert_eq!(result.err(), Some(No::Disk), "keep_second false gives Disk");
    assert!(lock(&disk).calls.len() == 1, "only the one call is made");
}

#[test]
fn a_second_file_of_another_form_is_refused() {
    let sum = sha(&book_file(1, "base"));
    let sum2 = sha(&book_file(2, "next"));
    let last = entry(1, &sum);
    let next = entry(2, &sum2);
    let form = format!("\"{FORM}\"");
    let obj = |f: &str, l: &str, n: &str| format!("{{\"form\":{f},\"last\":{l},\"next\":{n}}}");
    let num = |number: &str, s: &str| format!("{{\"number\":{number},\"sha256\":\"{s}\"}}");
    let mut cases: Vec<(String, String)> = vec![
        ("empty file".into(), String::new()),
        ("2000 bytes".into(), "x".repeat(2000)),
        ("another form".into(), obj("\"house-last-book-2\"", &last, &next)),
        ("no form".into(), format!("{{\"last\":{last},\"next\":{next}}}")),
        ("no last".into(), format!("{{\"form\":{form},\"next\":{next}}}")),
        ("no next".into(), format!("{{\"form\":{form},\"last\":{last}}}")),
        ("one field more".into(), format!("{{\"form\":{form},\"last\":{last},\"next\":{next},\"more\":1}}")),
        ("form twice".into(), format!("{{\"form\":{form},\"form\":{form},\"last\":{last},\"next\":{next}}}")),
        (
            "number twice in last".into(),
            obj(&form, &format!("{{\"number\":1,\"number\":1,\"sha256\":\"{sum}\"}}"), "null"),
        ),
        ("form is a number".into(), obj("1", &last, &next)),
        ("last is a text".into(), obj(&form, "\"x\"", &next)),
        ("last is null".into(), obj(&form, "null", &next)),
        ("next is a number".into(), obj(&form, &last, "5")),
        ("number is a text".into(), obj(&form, &num("\"1\"", &sum), "null")),
        ("last without checksum".into(), obj(&form, "{\"number\":1}", "null")),
        ("next without checksum".into(), obj(&form, &last, "{\"number\":2}")),
        ("checksum is a number".into(), obj(&form, "{\"number\":1,\"sha256\":1}", "null")),
        ("next is last plus two".into(), obj(&form, &last, &entry(3, &sum2))),
        ("next is last itself".into(), obj(&form, &last, &entry(1, &sum))),
        ("something behind it".into(), format!("{}x", obj(&form, &last, "null"))),
    ];
    for number in ["0", "1.5", "1e3", "-1", "01", "9007199254740992"] {
        cases.push((format!("last number {number}"), obj(&form, &num(number, &sum), "null")));
        cases.push((format!("next number {number}"), obj(&form, &last, &num(number, &sum2))));
    }
    let sums = [
        ("63 signs", sum[..63].to_string()),
        ("65 signs", format!("{sum}0")),
        ("large letters", sum.to_uppercase()),
        ("empty", String::new()),
    ];
    for (name, s) in sums {
        cases.push((format!("checksum of {name}"), obj(&form, &num("1", &s), "null")));
    }
    for (name, text) in &cases {
        let (result, _) = try_starts(&book_file(1, "base"), text, &[]);
        assert_eq!(result.err(), Some(No::SecondFile), "case {name}: {text}");
    }
    let (result, _) = try_starts("0\nbase", &"x".repeat(2000), &[]);
    assert_eq!(result.err(), Some(No::SecondFile), "a broken second file wins over a broken book file");
}

#[test]
fn a_book_file_without_a_right_number_is_other_book() {
    let (_, second) = TwoFiles::first("base");
    let cases: Vec<(&str, String)> = vec![
        ("no number, a letter first", "x\nbase".into()),
        ("no number, a newline first", "\nbase".into()),
        ("empty file", String::new()),
        ("the number 0", "0\nbase".into()),
        ("0 alone", "0".into()),
        ("01", "01\nbase".into()),
        ("+1", "+1\nbase".into()),
        ("a space in front", " 1\nbase".into()),
        ("carriage return behind the number", "1\r\nbase".into()),
        ("no newline at all", "1base".into()),
        ("the number alone", "1".into()),
        ("twenty digits", "12345678901234567890\nbase".into()),
        ("one above the biggest", format!("{}\nbase", MAX + 1)),
    ];
    for (name, file) in cases {
        let (result, _) = try_starts(&file, &second, &[]);
        assert_eq!(result.err(), Some(No::OtherBook), "case {name}");
        // Also when the second file speaks of exactly this file.
        let seal = format!("{{\"form\":\"{FORM}\",\"last\":{},\"next\":null}}", entry(1, &sha(&file)));
        let (result, _) = try_starts(&file, &seal, &[]);
        assert_eq!(result.err(), Some(No::OtherBook), "case {name}, with its own checksum");
    }
    let of_two = format!("{{\"form\":\"{FORM}\",\"last\":{},\"next\":null}}", entry(1, &sha("2\nbase")));
    let (result, _) = try_starts("2\nbase", &of_two, &[]);
    assert_eq!(result.err(), Some(No::OtherBook), "the right checksum with another number");
    let (result, _) = try_starts(&book_file(1, "base"), &second, &[]);
    assert!(result.is_ok(), "the good pair counts");
}

#[test]
fn the_same_book_twice_and_only_the_missing_steps_after_a_false() {
    let (book, second) = TwoFiles::first("a");
    let disk = Arc::new(Mutex::new(Disk::new(book, second)));
    let (mut tf, _) = start(&disk);
    assert!(tf.keeps("b"), "the first keeps works");
    lock(&disk).calls.clear();
    assert!(tf.keeps("b"), "the same book again is true");
    assert!(lock(&disk).calls.is_empty(), "no function is called");
    let cases = vec![
        (
            "false at the second step",
            vec![Step::Land, Step::FailOld],
            vec![(File::Book, book_file(2, "b")), (File::Second, second_file((2, "b"), None))],
        ),
        (
            "false at the third step",
            vec![Step::Land, Step::Land, Step::FailOld],
            vec![(File::Second, second_file((2, "b"), None))],
        ),
        (
            "false at the first step",
            vec![Step::FailOld],
            vec![
                (File::Second, second_file((1, "a"), Some((2, "b")))),
                (File::Book, book_file(2, "b")),
                (File::Second, second_file((2, "b"), None)),
            ],
        ),
    ];
    for (name, script, want) in cases {
        let (book, second) = TwoFiles::first("a");
        let disk = Arc::new(Mutex::new(Disk::new(book, second)));
        let (mut tf, _) = start(&disk);
        lock(&disk).script = script.into_iter().collect();
        assert!(!tf.keeps("b"), "case {name}: the first call says false");
        // The disk says no once more. Nothing is forgotten by that.
        lock(&disk).script = [Step::FailOld].into();
        assert!(!tf.keeps("b"), "case {name}: the second call says false too");
        lock(&disk).calls.clear();
        assert!(tf.keeps("b"), "case {name}: the retry works");
        calls_are(&lock(&disk).calls, &want, name);
    }
}

#[test]
fn the_first_book_of_a_start_is_written_also_when_it_is_the_same_one() {
    let (book, second) = TwoFiles::first("a");
    let disk = Arc::new(Mutex::new(Disk::new(book, second)));
    let (mut tf, _) = start(&disk);
    lock(&disk).script = [Step::FailOld].into();
    assert!(!tf.keeps("a"), "nobody says yes for a disk that takes nothing");
    lock(&disk).calls.clear();
    assert!(tf.keeps("a") && tf.keeps("a"));
    let want = [
        (File::Second, second_file((1, "a"), Some((2, "a")))),
        (File::Book, book_file(2, "a")),
        (File::Second, second_file((2, "a"), None)),
    ];
    calls_are(&lock(&disk).calls, &want, "once, and not a second time");
}

#[test]
fn no_number_after_the_biggest() {
    let file = book_file(MAX, "last");
    let second = second_file((MAX, "last"), None);
    let (result, disk) = try_starts(&file, &second, &[]);
    let Ok((mut tf, text)) = result else { panic!("the biggest book counts") };
    assert!(text == "last", "starts gives {text:?}");
    assert!(!tf.keeps("more"), "no number after the biggest");
    assert!(lock(&disk).calls.is_empty(), "no function is called");
}

#[test]
fn ten_thousand_steps_by_a_fixed_rule() {
    let (book, second) = TwoFiles::first("seed");
    let disk = Arc::new(Mutex::new(Disk::new(book, second)));
    let check = Arc::new(Mutex::new(Check { last_true: 1 }));
    {
        let mut d = lock(&disk);
        d.check = Some(check.clone());
        d.case = "ten thousand steps".to_string();
    }
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut tf = start(&disk).0;
    let mut made = 0usize;
    let mut given = "seed".to_string();
    let mut last_true = 1u64;
    for step in 0..10_000usize {
        let r = rng.next();
        match r % 8 {
            0..=3 => {
                let book = format!("book {made}");
                made += 1;
                maybe_fail(&disk, &mut rng);
                if tf.keeps(&book) {
                    bump(&disk, &check, &mut last_true);
                }
                given = book;
            }
            4..=5 => {
                maybe_fail(&disk, &mut rng);
                if tf.keeps(&given) {
                    bump(&disk, &check, &mut last_true);
                }
            }
            6 => {
                lock(&disk).script.clear();
                let (fresh, text) = start(&disk);
                tf = fresh;
                let number = number_of(&lock(&disk).book);
                assert!(
                    number >= last_true,
                    "step {step}: after a restart the files give {number}, last true is {last_true}"
                );
                given = text;
            }
            _ => {
                let book = format!("book {made}");
                made += 1;
                let count = 1 + (r % 3) as usize;
                lock(&disk).script =
                    (0..count).map(|i| if ((r >> (i + 5)) & 1) == 0 { Step::FailOld } else { Step::FailNew }).collect();
                if tf.keeps(&book) {
                    bump(&disk, &check, &mut last_true);
                }
                given = book;
            }
        }
    }
    let number = number_of(&lock(&disk).book);
    assert!(number >= last_true, "at the end the files give {number}, last true is {last_true}");
}
