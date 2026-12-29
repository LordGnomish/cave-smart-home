//! The book on the disk, when the program is killed and when it cannot write.

use crate::*;
use std::sync::mpsc;

const NOT_KEPT: &str = "The book could not be written. Nobody gets an answer until it can.";

/// A session that nobody has used for 31 days. The first question with it closes it.
fn unused(number: usize, latest: u64) -> String {
    session(&format!("unused-{number}"), "ada", latest - 90 * DAY, latest - 31 * DAY)
}

/// Whether the session is closed in the book as it lies on the disk. Each session has a line of its own there.
fn is_closed(house: &House, session: &str) -> bool {
    let (mark, _) = session.split_once(',').unwrap();
    let book = fs::read_to_string(house.book()).unwrap();
    book.lines().any(|line| line.starts_with(mark) && line.contains(r#""closed":true"#))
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
    let book = fs::read_to_string(house.book()).unwrap();
    let latest: u64 = book.split([':', ',']).nth(3).unwrap().parse().unwrap();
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
