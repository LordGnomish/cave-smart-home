//! The book on the disk, when the program is killed and when it cannot write.

use crate::*;
use std::sync::mpsc;

pub(crate) const NOT_KEPT: &str = "The book could not be written. Nobody gets an answer until it can.";

/// A session that nobody has used for 31 days. The first question with it closes it. Nobody has more than sixteen.
pub(crate) fn unused(number: usize, latest: u64) -> Session {
    let person = format!("person-{}", number / 16);
    session(&format!("unused-{number}"), &person, latest - 90 * DAY, latest - 31 * DAY)
}

/// A session that is over does not stand in the book on the disk any more.
pub(crate) fn is_closed(house: &House, session: &Session) -> bool {
    house.reads_the_book().sessions.iter().all(|stored| stored.mark != session.mark)
}

#[test]
fn a_session_that_got_401_once_stays_closed_at_whatever_moment_the_program_is_killed() {
    let (latest, mut got_401) = (now(), Vec::new());
    let mut house = House::new("killed", latest, &(0..200).map(|number| unused(number, latest)).collect::<Vec<_>>());
    let mut chance = latest;
    for round in 0..20 {
        house.starts(&WITH_A_CLOCK);
        let question = |number: usize| head(APP, NAMES, &format!("unused-{number}"));
        for number in &got_401 {
            assert!(house.asks(&question(*number)).starts_with("HTTP/1.1 401 "), "round {round}, session {number}");
        }
        let (port, (tells, hears)) = (house.port, mpsc::channel());
        let gets_401 = move |number: usize| {
            let mut answer = String::new();
            let asked = TcpStream::connect(("127.0.0.1", port)).and_then(|mut stream| {
                stream.write_all(question(number).as_bytes())?;
                stream.read_to_string(&mut answer)
            });
            asked.is_ok() && answer.starts_with("HTTP/1.1 401 ") && tells.send(number).is_ok()
        };
        thread::spawn(move || (round * 10..round * 10 + 10).all(gets_401));
        // The moment lies in the middle of these ten questions, however quick the disk is.
        chance = chance.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        got_401.extend(hears.iter().take((chance >> 40) as usize % 9));
        thread::sleep(Duration::from_micros((chance >> 50) % 3_000));
        house.is_killed_after(&[]);
        got_401.extend(hears);
        for number in &got_401 {
            assert!(is_closed(&house, &unused(*number, latest)), "round {round}: the book has forgotten {number}");
        }
    }
    assert!((20..200).contains(&got_401.len()), "{} of 200 got a 401", got_401.len());
}

#[test]
fn a_book_of_an_hour_ago_has_the_time_of_now_before_the_first_answer() {
    let mut house = House::new("hour", now() - 3_600_000, &[]);
    house.starts(&WITH_A_CLOCK);
    assert!(house.asks(&head(BROWSER, NAMES, "owner")).starts_with("HTTP/1.1 200 "));
    let answered = now();
    house.is_killed_after(&[]);
    let latest = house.reads_the_book().latest;
    assert!((answered - 120_000..=answered).contains(&latest), "{latest} is in the book, and it was {answered}");
}

#[test]
fn while_the_folder_of_the_book_is_away_nobody_hears_that_his_session_is_over() {
    let latest = now();
    let mut house = House::new("moved", latest, &[unused(0, latest)]);
    house.starts(&WITH_A_CLOCK);
    let (home, away) = (house.folder.join("home"), house.folder.join("away"));
    let (good, over) = (head(BROWSER, NAMES, "owner"), head(BROWSER, NAMES, "unused-0"));
    let gets = |question: &str| house.asks(question)[9..12].to_owned();

    fs::rename(&home, &away).unwrap();
    assert_eq!([&good, &over, &over, &good].map(|question| gets(question)), ["200", "503", "503", "503"]);
    fs::rename(&away, &home).unwrap();
    assert_eq!([&good, &over].map(|question| gets(question)), ["200", "401"]);
    assert!(is_closed(&house, &unused(0, latest)));
    house.is_killed_after(&[NOT_KEPT]);
}

#[test]
fn a_book_that_is_not_the_last_one_does_not_start() {
    let from_a_backup = " The command book-from-backup makes a new pair out of a backup. Then the people stay, and \
        everybody has to sign in again.";
    let latest = now();
    let mut house = House::new("last-book", latest, &[unused(0, latest)]);
    let both = |house: &House| [house.book(), house.last_book()].map(|way| fs::read_to_string(way).unwrap());
    let [first, first_last] = both(&house);
    house.starts(&WITH_A_CLOCK);
    assert!(house.asks(&head(BROWSER, NAMES, "unused-0")).starts_with("HTTP/1.1 401 "));
    house.dies();
    let [second, second_last] = both(&house);
    let puts = |book: &str, last: &str| {
        fs::write(house.book(), book).unwrap();
        fs::write(house.last_book(), last).unwrap();
        let said = sentence(&house, &WITH_A_CLOCK);
        said.strip_suffix(from_a_backup).unwrap_or(&said).to_owned()
    };
    assert_eq!(puts(&first, &second_last), "book: it is older than the last one of this house.");
    assert_eq!(puts(&second, &first_last), "book: it is not the last one of this house.");
    assert_eq!(puts(&second.replace("ben", "bob"), &second_last), "book: it is not the last one of this house.");
    let not_right = "last_book: it is not right, so nobody knows which book is the last one.";
    assert_eq!(puts(&second, "{}"), not_right);
    fs::remove_file(house.last_book()).unwrap();
    let is_missing = format!("last_book: The folder or the file is not there.{from_a_backup}");
    assert_eq!(sentence(&house, &WITH_A_CLOCK), is_missing);
    let one_is_missing = format!("book: one of its two files is there, and the other one is not.{from_a_backup}");
    assert_eq!(sentence(&house, &["first", "settings", "clock-is-set"]), one_is_missing);
}

#[test]
fn a_real_home_has_its_two_files_on_two_disks() {
    let mut house = House::new("two-disks", now(), &[]);
    house.has_a_port();
    let file = house.folder.join("home.json");
    fs::write(&file, house::invented::HOME).unwrap();
    house.home = format!(
        r#""home":{file:?},"socket":{:?},"readers":[{{"user":1001,"things":["lamp-1"]}}]"#,
        house.folder.join("socket")
    );
    let (right, settings) = (house.settings(), house.folder.join("settings"));
    let same = house.folder.join("home/last");
    fs::copy(house.last_book(), &same).unwrap();
    fs::write(&settings, right.replace(&format!("{:?}", house.last_book()), &format!("{same:?}"))).unwrap();
    let said = "last_book: it lies on the same disk as the book, so one backup brings both back.";
    for words in
        [&WITH_A_CLOCK[..], &["the-clock-is-right", "settings"], &["book-from-backup", "settings", "home/book"]]
    {
        assert_eq!(sentence(&house, words), said, "{words:?}");
    }
}
