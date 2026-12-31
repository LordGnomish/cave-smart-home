//! Many connections at the same time: open lines, two people, and clients that say nothing or never come to an end.

use crate::*;
use house::invented::HOME;
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, ErrorKind};

const LINE: &str = "/api/home/v2/changes";
const HERE: &str = "event: here\ndata: {}\n\n";
const NO_PLACE: &str = "There was no place for one more open line.";

/// What comes on a line up to the end of the next word. It is empty when the line has ended.
fn next_word(line: &mut BufReader<TcpStream>, milliseconds: u64) -> String {
    line.get_ref().set_read_timeout(Some(Duration::from_millis(milliseconds))).unwrap();
    let mut word = String::new();
    while !word.ends_with("\n\n") && line.read_line(&mut word).expect("a word or an end in time") > 0 {}
    word
}

/// Lines that say `here` at once, before the home speaks for the first time 200 milliseconds after the start. It speaks
/// again after 45 seconds, so in between only a 401 wakes them up.
fn lines_before_the_first_word<const N: usize>(house: &mut House, sessions: [&str; N]) -> [BufReader<TcpStream>; N] {
    loop {
        house.starts(&WITH_A_CLOCK);
        let lines = sessions.map(|session| {
            let mut line = BufReader::new(house.sends(&head(BROWSER, LINE, session)));
            assert_eq!(next_word(&mut line, 1_000).as_bytes(), answer(200, Kind::Line, HERE.as_bytes()));
            line
        });
        if !house.asks(&head(APP, VALUES, "owner")).contains(r#""on":"#) {
            return lines;
        }
    }
}

#[test]
fn a_line_says_here_and_changed_and_ends_when_a_question_finds_the_session_over() {
    // The 180 days of this session are over in three seconds.
    let latest = now();
    let mut house = House::new("line", latest, &[session("short", "ada", latest + 3_000 - 180 * DAY, latest)]);
    let mut lines = lines_before_the_first_word(&mut house, ["short", "short"]);
    let changed = "event: changed\ndata: {\"rooms\":[\"room-1\",\"room-2\",\"room-3\",\"room-4\"]}\n\n";
    for line in &mut lines {
        assert_eq!(next_word(line, 1_000), changed);
    }
    waits_until("a 401", || house.asks(&head(APP, VALUES, "short")).starts_with("HTTP/1.1 401 "));
    for line in &mut lines {
        assert_eq!(next_word(line, 1_000), "", "the connection is closed, and nothing was said before");
    }
    house.is_killed_after(&[]);
}

#[test]
fn the_fifth_line_of_a_session_gets_503_until_a_client_is_gone() {
    let mut house = House::new("fifth-line", now(), &[]);
    house.starts(&WITH_A_CLOCK);
    waits_until("a first word", || house.asks(&head(APP, VALUES, "owner")).contains(r#""on":"#));
    // For 45 seconds the home says nothing new now, so nobody but the line itself can find out that its client is gone.
    let opens = || {
        let mut line = BufReader::new(house.sends(&head(APP, LINE, "guest")));
        next_word(&mut line, 10_000).ends_with(HERE).then_some(line)
    };
    let mut lines: Vec<_> = (0..4).map(|_| opens().expect("a place")).collect();
    assert_eq!(house.asks(&head(APP, LINE, "guest")).as_bytes(), answer(503, Kind::Nothing, b""));

    // The time on the processor until now, in hundredths of a second: the 14th and the 15th of 52 numbers.
    thread::sleep(Duration::from_secs(2));
    let about = fs::read_to_string(format!("/proc/{}/stat", house.child.as_ref().unwrap().id())).unwrap();
    let used: u32 = about.rsplit(' ').skip(37).take(2).map(|number| number.parse::<u32>().unwrap()).sum();
    assert!(used < 25, "quiet lines need no processor, and this was {used}");

    lines.pop();
    waits_until("a place of a client that is gone", || opens().is_some());
    house.is_killed_after(&[NO_PLACE]);
}

#[test]
fn a_byte_on_an_open_line_ends_it_whether_its_client_stays_or_goes() {
    let mut house = House::new("a-byte", now(), &[]);
    house.starts(&WITH_A_CLOCK);
    let opens = || {
        let mut line = BufReader::new(house.sends(&head(APP, LINE, "guest")));
        next_word(&mut line, 10_000).ends_with(HERE).then_some(line)
    };
    let [quiet, mut stays, mut goes, also_quiet] = [(); 4].map(|()| opens().expect("a place"));
    stays.get_mut().write_all(b"x").unwrap();
    let start = Instant::now();
    goes.get_mut().write_all(b"x").unwrap();
    drop(goes);
    while !next_word(&mut stays, 10_000).is_empty() {}
    assert!(start.elapsed() < Duration::from_secs(6), "a quiet line looks every five seconds: {:?}", start.elapsed());
    thread::sleep(Duration::from_secs(1));
    let [one, other] = [(); 2].map(|()| opens().expect("the places of both are free"));
    assert!([&quiet, &also_quiet, &one, &other].iter().all(|line| is_open(line.get_ref())));
    assert!(opens().is_none(), "nobody else has left");
    house.is_killed_after(&[NO_PLACE]);
}

#[test]
fn sixteen_open_lines_leave_room_for_sixty_questions_at_once() {
    let latest = now();
    let more = ["third", "fourth", "fifth"].map(|name| session(name, "ben", latest - DAY, latest));
    let mut house = House::new("sixteen", latest, &more);
    house.starts(&WITH_A_CLOCK);
    let all = ["owner", "guest", "third", "fourth"].repeat(4);
    let mut lines: Vec<_> = all.iter().map(|one| BufReader::new(house.sends(&head(BROWSER, LINE, one)))).collect();
    assert!(lines.iter_mut().all(|line| next_word(line, 1_000).ends_with(HERE)));
    assert_eq!(house.asks(&head(BROWSER, LINE, "fifth")).as_bytes(), answer(503, Kind::Nothing, b""));
    let questions: Vec<TcpStream> = (0..60).map(|_| house.sends(&head(APP, NAMES, "fifth"))).collect();
    for (number, question) in questions.into_iter().enumerate() {
        let answer = std::io::read_to_string(question).unwrap();
        assert!(answer.starts_with("HTTP/1.1 200 ") && answer.ends_with("]}"), "question {number}: {answer}");
    }
    assert!(lines.iter().all(|line| is_open(line.get_ref())));
    house.is_killed_after(&[NO_PLACE]);
}

#[test]
fn when_the_disk_says_no_all_lines_end_at_once_and_say_nothing_more() {
    let latest = now();
    let over = session("unused", "ada", latest - 90 * DAY, latest - 31 * DAY);
    let mut house = House::new("no-disk", latest, &[over]);
    let (home, away) = (house.folder.join("home"), house.folder.join("away"));
    // First with the words of the home that come at any moment, and then on quiet lines, which nothing else wakes up.
    for is_quiet in [false, true] {
        let mut lines = lines_before_the_first_word(&mut house, ["owner", "guest"]);
        if is_quiet {
            assert!(lines.each_mut().map(|line| next_word(line, 1_000)).iter().all(|word| word.contains("changed")));
        }
        fs::rename(&home, &away).unwrap();
        assert_eq!(house.asks(&head(APP, NAMES, "unused")).as_bytes(), answer(503, Kind::Nothing, b""));
        for line in &mut lines {
            // Whatever was said before the 503 is here already.
            line.get_ref().set_nonblocking(true).unwrap();
            let _ = line.read_to_string(&mut String::new());
            line.get_ref().set_nonblocking(false).unwrap();
            assert_eq!(next_word(line, 1_000), "", "quiet: {is_quiet}");
        }
        fs::rename(&away, &home).unwrap();
        house.is_killed_after(&["The book could not be written. Nobody gets an answer until it can."]);
    }
}

#[test]
fn a_book_may_be_five_minutes_ahead_of_the_clock_and_not_more() {
    for (minutes, wanted, troubles) in [(4, ["200", "200", "200", "401"], &[][..]), (6, ["503"; 4], &[NO_CLOCK])] {
        let mut house = House::new(&format!("ahead-{minutes}"), now() + minutes * 60_000, &[]);
        house.starts(&WITH_A_CLOCK);
        let questions = [(NAMES, "owner"), (VALUES, "guest"), (LINE, "guest"), (VALUES, "nobody")];
        let got = questions.map(|(way, session)| {
            let mut stream = BufReader::new(house.sends(&head(BROWSER, way, session)));
            next_word(&mut stream, 1_000)[9..12].to_owned()
        });
        assert_eq!(got, wanted, "{minutes} minutes");
        house.is_killed_after(troubles);
    }
}

#[test]
fn a_connection_has_one_question_and_one_answer() {
    let mut house = House::new("one-question", now(), &[]);
    house.starts(&WITH_A_CLOCK);
    let question = head(APP, NAMES, "guest");
    let (mut stream, mut first, mut second) = (house.sends(&question), String::new(), Vec::new());
    stream.read_to_string(&mut first).expect("the end of the connection behind the first answer");
    assert!(first.starts_with("HTTP/1.1 200 ") && first.matches("HTTP/1.1 ").count() == 1);
    let _ = stream.write_all(question.as_bytes());
    let _ = stream.read_to_end(&mut second);
    assert_eq!(second, b"", "a second question");
    assert_eq!(house.asks(&question.repeat(2)).as_bytes(), answer(400, Kind::Nothing, b""), "two at once");
    house.is_killed_after(&[]);
}

#[test]
fn a_400_arrives_whole_although_bytes_of_the_question_are_still_unread() {
    let mut house = House::new("unread", now(), &[]);
    house.starts(&WITH_A_CLOCK);
    let too_long = (format!("GET / HTTP/1.1\r\nA: {}\r\n\r\n", "a".repeat(16_977)), "");
    let with_body = (head(&APP.replace("\r\n\r\n", "\r\nContent-Length: 5\r\n\r\n"), VALUES, "owner"), "hello");
    for round in 0..200 {
        for (head, rest) in [&too_long, &with_body] {
            let (mut stream, mut text) = (house.sends(head), String::new());
            let _ = stream.write_all(rest.as_bytes());
            stream.read_to_string(&mut text).unwrap_or_else(|error| panic!("round {round}: {error} after {text:?}"));
            assert_eq!(text.as_bytes(), answer(400, Kind::Nothing, b""), "round {round}");
        }
    }
    house.is_killed_after(&[]);
}

#[test]
fn a_client_that_never_closes_or_never_stops_is_gone_after_a_second() {
    let mut house = House::new("slow-to-close", now(), &[]);
    house.starts(&WITH_A_CLOCK);
    let question = head(APP, NAMES, "guest");
    let answered = |_| {
        let mut stream = house.sends(&question);
        stream.read_to_string(&mut String::new()).unwrap();
        stream
    };
    let never_close: Vec<TcpStream> = (0..64).map(answered).collect();
    asks_a_good_question(&house);
    let (mut never_stops, start) = (house.sends(&question), Instant::now());
    while never_stops.write_all(b"more").is_ok() {
        assert!(start.elapsed() < Duration::from_secs(5), "it goes on and on");
    }
    waits_until("only the four threads of the start", || house.threads() == 4);
    let seconds = start.elapsed().as_secs_f32();
    assert!((0.9..2.0).contains(&seconds), "{} clients never closed, after {seconds} s", never_close.len());
    house.is_killed_after(&[]);
}

#[test]
fn every_start_tells_another_story() {
    let mut house = House::new("stories", now(), &[]);
    let [one, other] = [(), ()].map(|()| {
        house.starts(&WITH_A_CLOCK);
        let asks = || house.asks(&head(APP, VALUES, "owner"));
        waits_until("a first word", || asks().contains(r#""on":"#));
        asks().split(r#""values":"#).skip(1).map(|part| part.split('}').next().unwrap().to_owned()).collect::<Vec<_>>()
    });
    assert_ne!(one, other);
}

#[test]
fn of_two_people_one_never_hears_of_the_rooms_that_he_may_not_see() {
    // Ids and names as they stand in an answer. Some names are in his room and in others too.
    let home: Value = serde_json::from_str(HOME).unwrap();
    let all = ["rooms", "things"].map(|list| home[list].as_array().unwrap().clone()).concat();
    let words = |is_his: bool| -> BTreeSet<String> {
        let some = all.iter().filter(|one| (one["id"] == "room-1" || one["room"] == "room-1") == is_his);
        some.flat_map(|one| [one["id"].to_string(), one["name"].to_string()]).collect()
    };
    let hidden = &words(false) - &words(true);

    let mut house = House::new("two-people", now(), &[]);
    let lines = lines_before_the_first_word(&mut house, ["owner", "guest"]);
    let hears = |session: &str, mut line: BufReader<TcpStream>| {
        let (start, mut all) = (Instant::now(), String::new());
        while start.elapsed() < Duration::from_secs(3) {
            for way in [VALUES, NAMES, &format!("{VALUES}&room=room-1"), &format!("{VALUES}&room=room-2")] {
                all += &house.asks(&head(BROWSER, way, session));
            }
        }
        all + &next_word(&mut line, 1_000)
    };
    let [owner, guest] = thread::scope(|scope| {
        let [one, other] = lines;
        [scope.spawn(|| hears("owner", one)), scope.spawn(|| hears("guest", other))].map(|all| all.join().unwrap())
    });
    assert!(owner.contains(r#"{"rooms":["room-1","room-2","#) && guest.contains(r#"{"rooms":["room-1"]}"#));
    for word in &hidden {
        assert!(owner.contains(word), "nobody ever said {word}, so this shows nothing");
        assert!(!guest.contains(word), "the guest has heard of {word}");
    }
    house.is_killed_after(&[]);
}

/// Asks what is right, and has to be answered within a second.
fn asks_a_good_question(house: &House) {
    let start = Instant::now();
    assert!(house.asks(&head(APP, NAMES, "guest")).starts_with("HTTP/1.1 200 "));
    assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
}

fn is_open(mut stream: &TcpStream) -> bool {
    stream.set_nonblocking(true).unwrap();
    stream.read_to_end(&mut Vec::new()).is_err_and(|error| error.kind() == ErrorKind::WouldBlock)
}

#[test]
fn a_hundred_connections_that_say_nothing_and_a_head_without_an_end_keep_no_good_question_away() {
    let mut house = House::new("crowd", now(), &[]);
    house.starts(&WITH_A_CLOCK);
    let mut line = BufReader::new(house.sends(&head(BROWSER, LINE, "owner")));
    assert!(next_word(&mut line, 1_000).ends_with(HERE));

    let mut without_an_end = house.sends("GET / HTTP/1.1\r\n");
    asks_a_good_question(&house);
    let start = Instant::now();
    while without_an_end.write_all(b"A: a\r\n").is_ok() {
        assert!(start.elapsed() < Duration::from_secs(3), "nobody stops a head without an end");
    }

    let silent: Vec<TcpStream> = (0..100).map(|_| house.sends("")).collect();
    asks_a_good_question(&house);
    // Of 64 places the line has one, and the question needed another one. The others belong to those who came last.
    let are_open: Vec<bool> = silent.iter().map(is_open).collect();
    assert_eq!(are_open, [vec![false; 38], vec![true; 62]].concat(), "whoever has waited longest is closed");
    assert!(is_open(line.get_ref()), "the line was closed for somebody who says nothing");
    house.is_killed_after(&[]);
}

#[test]
fn a_whole_head_has_ten_seconds_also_when_a_byte_comes_in_every_second() {
    let mut house = House::new("ten-seconds", now(), &[]);
    house.starts(&WITH_A_CLOCK);
    let mut slow = ["", "GET /api/home/v2/na", "G"].map(|start| house.sends(start));
    for _ in 0..9 {
        thread::sleep(Duration::from_secs(1));
        slow[2].write_all(b"E").unwrap();
        asks_a_good_question(&house);
    }
    assert_eq!(slow.each_ref().map(is_open), [true; 3], "after nine seconds");
    thread::sleep(Duration::from_secs(2));
    assert_eq!(slow.each_ref().map(is_open), [false; 3], "after eleven seconds");
    house.is_killed_after(&[]);
}
