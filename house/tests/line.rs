use decisions::answer::OnTheLine;
use house::line::{Line, Next, Places};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

const HERE: &str = "event: here\ndata: {}\n\n";
const ONE_ROOM: &str = "event: changed\ndata: {\"rooms\":[\"room-1\"]}\n\n";
const TWO_ROOMS: &str = "event: changed\ndata: {\"rooms\":[\"room-1\",\"room-2\"]}\n\n";
const ROOMS: [&str; 4] = ["room-2", "room.a", "room-1", "room_3"];

fn say(_: Option<&str>) -> OnTheLine {
    OnTheLine::Say
}

fn next(line: &mut Line, now: u64) -> Next {
    line.next(now, &say)
}

fn expect(case: &str, actual: Next, expected: Next) {
    assert_eq!(actual, expected, "case: {case}");
}

fn changed_word(rooms: &[&str]) -> String {
    let rooms = rooms.iter().map(|room| format!("\"{room}\"")).collect::<Vec<_>>().join(",");
    format!("event: changed\ndata: {{\"rooms\":[{rooms}]}}\n\n")
}

struct Model {
    now: u64,
    next_here: u64,
    last_changed: Option<u64>,
    pending: BTreeSet<&'static str>,
}

impl Model {
    fn opens(now: u64) -> Self {
        Self { now, next_here: now, last_changed: None, pending: BTreeSet::new() }
    }

    fn changes(&mut self, room: &'static str) {
        self.pending.insert(room);
    }

    fn next(&mut self, supplied_now: u64, visible: [bool; 4]) -> (Next, Vec<String>) {
        self.now = self.now.max(supplied_now);
        let now = self.now;
        let mut asked_rooms = Vec::new();

        if now >= self.next_here {
            self.next_here = now + 15_000;
            return (Next::Say(HERE.to_owned()), asked_rooms);
        }

        let changed_is_ready = match self.last_changed {
            None => true,
            Some(last) => now >= last + 500,
        };

        if !self.pending.is_empty() && changed_is_ready {
            let pending = std::mem::take(&mut self.pending);
            let mut included = Vec::new();
            for room in pending {
                asked_rooms.push(room.to_owned());
                let index = ROOMS.iter().position(|known| *known == room).unwrap();
                if visible[index] {
                    included.push(room);
                }
            }
            if !included.is_empty() {
                self.last_changed = Some(now);
                return (Next::Say(changed_word(&included)), asked_rooms);
            }
        }

        let mut wake = self.next_here;
        if !self.pending.is_empty() {
            let last = self.last_changed.expect("throttled changes have a predecessor");
            wake = wake.min(last + 500);
        }
        (Next::WaitUntil(wake), asked_rooms)
    }
}

fn chance(state: &mut u64) -> u64 {
    *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    *state
}

#[test]
fn the_words_have_exact_bytes_and_rooms_are_sorted_and_unique() {
    fn require_next_traits<T: Clone + Eq + std::fmt::Debug>() {}
    require_next_traits::<Next>();

    let cases: [(&str, &[&str]); 2] = [
        ("contract order", &["room-1", "room-2"]),
        ("reverse order and a repeated room", &["room-2", "room-1", "room-2"]),
    ];

    for (case, changes) in cases {
        let mut line = Line::opens(20);
        expect(case, next(&mut line, 20), Next::Say(HERE.to_owned()));
        for room in changes {
            line.changes(room);
        }
        expect(case, next(&mut line, 20), Next::Say(TWO_ROOMS.to_owned()));
        let _ = format!("{line:?}");
    }
}

#[test]
fn a_hundred_changes_keep_their_spacing_and_the_last_one() {
    let mut line = Line::opens(0);
    expect("initial here", next(&mut line, 0), Next::Say(HERE.to_owned()));
    let mut sent = Vec::new();

    for n in 0..100 {
        let now = n * 10;
        line.changes("room-1");
        match next(&mut line, now) {
            Next::Say(word) => {
                assert_eq!(word, ONE_ROOM, "hundred changes at {now}");
                sent.push(now);
            }
            Next::WaitUntil(wake) => {
                let wanted = if now < 500 { 500 } else { 1_000 };
                assert_eq!(wake, wanted, "hundred changes at {now}");
            }
            Next::End => panic!("hundred changes ended at {now}"),
        }
    }

    expect("the change after the last emitted word", next(&mut line, 1_000), Next::Say(ONE_ROOM.to_owned()));
    sent.push(1_000);
    assert_eq!(sent, [0, 500, 1_000], "hundred change times");
    for pair in sent.windows(2) {
        assert!(pair[1] - pair[0] >= 500, "hundred change spacing");
    }
    expect("nothing remains after the last change was sent", next(&mut line, 1_000), Next::WaitUntil(15_000));
}

#[test]
fn a_change_right_after_a_changed_waits_for_the_named_moment() {
    let mut line = Line::opens(0);
    expect("here", next(&mut line, 0), Next::Say(HERE.to_owned()));
    line.changes("room-1");
    expect("first changed", next(&mut line, 0), Next::Say(ONE_ROOM.to_owned()));
    line.changes("room-1");
    expect("one ms later", next(&mut line, 1), Next::WaitUntil(500));
    expect("still waiting", next(&mut line, 499), Next::WaitUntil(500));
    expect("at 500", next(&mut line, 500), Next::Say(ONE_ROOM.to_owned()));
}

#[test]
fn here_comes_before_a_changed_that_is_due_at_the_same_moment() {
    let mut line = Line::opens(0);
    expect("first here", next(&mut line, 0), Next::Say(HERE.to_owned()));
    line.changes("room-2");
    line.changes("room-1");

    expect("here first", next(&mut line, 15_000), Next::Say(HERE.to_owned()));
    expect("changed immediately afterwards", next(&mut line, 15_000), Next::Say(TWO_ROOMS.to_owned()));
    expect("next here", next(&mut line, 15_000), Next::WaitUntil(30_000));

    line.changes("room-2");
    expect("the new changed is throttled", next(&mut line, 15_000), Next::WaitUntil(15_500));
    expect("the throttled changed arrives", next(&mut line, 15_500), Next::Say(changed_word(&["room-2"])));
    expect("here remains next", next(&mut line, 15_500), Next::WaitUntil(30_000));
    expect("later here", next(&mut line, 30_000), Next::Say(HERE.to_owned()));
}

#[test]
fn leaving_out_the_only_room_does_not_delay_another_room() {
    let mut line = Line::opens(0);
    expect("here", next(&mut line, 0), Next::Say(HERE.to_owned()));
    line.changes("room-1");
    let leave_one_out = |room: Option<&str>| {
        if room == Some("room-1") { OnTheLine::LeaveOut } else { OnTheLine::Say }
    };
    expect("nothing visible", line.next(100, &leave_one_out), Next::WaitUntil(15_000));

    line.changes("room-2");
    expect("another room one moment later", next(&mut line, 101), Next::Say(changed_word(&["room-2"])));
}

#[test]
fn a_left_out_room_is_forgotten_until_it_changes_again() {
    let mut line = Line::opens(0);
    expect("here", next(&mut line, 0), Next::Say(HERE.to_owned()));
    line.changes("room-1");
    let leave_one_out = |room: Option<&str>| {
        if room == Some("room-1") { OnTheLine::LeaveOut } else { OnTheLine::Say }
    };
    expect("left out", line.next(100, &leave_one_out), Next::WaitUntil(15_000));
    expect("visibility alone does not revive it", next(&mut line, 101), Next::WaitUntil(15_000));
    line.changes("room-1");
    expect("a new change does", next(&mut line, 102), Next::Say(ONE_ROOM.to_owned()));
}

#[test]
fn closing_while_waiting_ends_the_line_for_good() {
    let calls = Cell::new(0);
    let closed = Cell::new(false);
    let may = |room: Option<&str>| {
        assert!(room.is_none(), "only the line itself is asked");
        calls.set(calls.get() + 1);
        if closed.get() { OnTheLine::EndTheLine } else { OnTheLine::Say }
    };

    let mut line = Line::opens(0);
    expect("here", line.next(0, &may), Next::Say(HERE.to_owned()));
    expect("idle", line.next(100, &may), Next::WaitUntil(15_000));
    assert_eq!(calls.get(), 2, "the line is asked again while idle");

    closed.set(true);
    expect("session closes", line.next(200, &may), Next::End);
    let calls_at_end = calls.get();
    closed.set(false);
    line.changes("room-1");
    for now in [0, 201, 50_000] {
        expect("after the end", line.next(now, &may), Next::End);
    }
    assert_eq!(calls.get(), calls_at_end, "no questions after the end");
}

#[test]
fn ending_on_the_second_of_three_rooms_sends_no_word() {
    let mut line = Line::opens(0);
    expect("here", next(&mut line, 0), Next::Say(HERE.to_owned()));
    for room in ["room-3", "room-1", "room-2"] {
        line.changes(room);
    }

    let room_questions = Cell::new(0);
    let may = |room: Option<&str>| match room {
        None => OnTheLine::Say,
        Some(_) => {
            room_questions.set(room_questions.get() + 1);
            if room_questions.get() == 2 { OnTheLine::EndTheLine } else { OnTheLine::Say }
        }
    };
    expect("second room ends it", line.next(0, &may), Next::End);
    assert_eq!(room_questions.get(), 2, "stop at the ending room");
    line.changes("room-4");
    expect("the end is sticky", next(&mut line, 500), Next::End);
}

#[test]
fn leave_out_for_the_line_itself_is_an_end() {
    let mut line = Line::opens(7);
    let leave_out = |room: Option<&str>| {
        assert!(room.is_none(), "line decision");
        OnTheLine::LeaveOut
    };
    expect("leave out the line", line.next(7, &leave_out), Next::End);
    expect("and keep it ended", next(&mut line, 8), Next::End);
}

#[test]
fn a_late_call_sends_only_one_here() {
    let mut line = Line::opens(0);
    expect("one late here", next(&mut line, 60_000), Next::Say(HERE.to_owned()));
    expect("not a second one", next(&mut line, 60_000), Next::WaitUntil(75_000));
    expect("still waiting", next(&mut line, 74_999), Next::WaitUntil(75_000));
    expect("next here", next(&mut line, 75_000), Next::Say(HERE.to_owned()));
    expect("fifteen seconds later", next(&mut line, 75_000), Next::WaitUntil(90_000));
}

#[test]
fn a_now_before_an_earlier_one_counts_as_the_earlier_one() {
    let mut line = Line::opens(1_000);
    expect("here", next(&mut line, 1_000), Next::Say(HERE.to_owned()));
    line.changes("room-1");
    expect("changed uses the opening moment", next(&mut line, 500), Next::Say(ONE_ROOM.to_owned()));
    line.changes("room-1");
    expect("spacing also uses that moment", next(&mut line, 600), Next::WaitUntil(1_500));
    expect("wait is in the future", next(&mut line, 1_499), Next::WaitUntil(1_500));
    expect("then it is due", next(&mut line, 1_500), Next::Say(ONE_ROOM.to_owned()));
}

#[test]
fn places_enforce_limits_and_balance_give_backs() {
    let mut house = Places::new();
    let mut taken: Vec<_> =
        (0..16).map(|n| house.take(&format!("checksum-{n}")).expect("a place in the house")).collect();
    assert!(house.take("checksum-16").is_none(), "the 17th house line");
    house.give_back(taken.remove(0));
    assert!(house.take("checksum-16").is_some(), "a returned house place");
    assert!(house.take("checksum-0").is_none(), "the house is full again");

    let mut one_session = Places::new();
    let mut mine: Vec<_> =
        (0..4).map(|_| one_session.take("same-checksum").expect("a place for the session")).collect();
    assert!(one_session.take("same-checksum").is_none(), "the 5th session line");
    assert!(one_session.take("other-checksum").is_some(), "another session fits");
    one_session.give_back(mine.remove(0));
    assert!(one_session.take("same-checksum").is_some(), "returned session place");
    assert!(one_session.take("same-checksum").is_none(), "the other three still count");

    let mut balanced = Places::new();
    for round in 0..40 {
        let only = balanced.take("short-checksum");
        balanced.give_back(only.unwrap_or_else(|| panic!("round {round} finds no place")));
    }
    assert!(format!("{balanced:?}").contains('0'), "nothing is left behind");
}

#[test]
fn places_debug_shows_the_open_count_and_no_session() {
    let mut places = Places::new();
    let first = places.take("checksum-first").expect("a place");
    let second = places.take("checksum-second").expect("a place");
    assert_eq!(format!("{first:?}"), "Place", "a place says nothing of its session");
    let two = format!("{places:?}");
    assert!(two.contains('2'), "debug names two open lines: {two}");
    assert!(!two.contains("checksum-first"), "debug hides a session");
    assert!(!two.contains("checksum-second"), "debug hides a session");

    places.give_back(first);
    places.give_back(second);
    let zero = format!("{places:?}");
    assert!(zero.contains('0'), "debug names zero open lines: {zero}");
    assert!(!zero.contains("checksum-first"), "empty session is not kept");
    assert!(!zero.contains("checksum-second"), "empty session is not kept");
}

#[test]
fn ten_thousand_fixed_chance_steps_match_a_small_model() {
    let mut seed = 0x4d59_5df4_d0f3_3173;
    let mut clock = 1_000;
    let mut line = Line::opens(clock);
    let mut model = Model::opens(clock);
    let mut visible = [true; 4];
    let mut wake = None;

    for step in 0..10_000 {
        let roll = chance(&mut seed);
        match roll % 6 {
            0 => {}
            1 => clock += 1,
            2 => clock += 499,
            3 => clock += 500,
            4 => clock += 15_000,
            _ => clock = wake.unwrap_or(clock + roll % 31),
        }
        if step % 131 == 130 {
            clock = clock.saturating_sub(700);
        }

        let room_index = (roll / 256 % ROOMS.len() as u64) as usize;
        if roll % 4 != 0 {
            line.changes(ROOMS[room_index]);
            model.changes(ROOMS[room_index]);
        }
        if roll % 13 == 0 {
            let other = (room_index + 1) % ROOMS.len();
            line.changes(ROOMS[other]);
            model.changes(ROOMS[other]);
        }
        if roll % 9 == 0 {
            visible[room_index] = !visible[room_index];
        }

        let mut previous_says = 0;
        loop {
            let (expected, expected_rooms) = model.next(clock, visible);
            let questions = RefCell::new(Vec::new());
            let may = |room: Option<&str>| {
                questions.borrow_mut().push(room.map(str::to_owned));
                match room {
                    None => OnTheLine::Say,
                    Some(name) => {
                        let index = ROOMS
                            .iter()
                            .position(|known| *known == name)
                            .unwrap_or_else(|| panic!("step {step}: unknown room {name}"));
                        if visible[index] { OnTheLine::Say } else { OnTheLine::LeaveOut }
                    }
                }
            };

            let actual = line.next(clock, &may);
            assert_eq!(actual, expected, "chance step {step}, call {previous_says}");

            let questions = questions.borrow();
            assert_eq!(
                questions.first().map(|question| question.is_none()),
                Some(true),
                "chance step {step}: the line is asked first"
            );
            let mut actual_rooms = Vec::new();
            for question in questions.iter().skip(1) {
                actual_rooms.push(question.clone().unwrap_or_else(|| panic!("step {step}: line asked twice")));
            }
            actual_rooms.sort();
            assert_eq!(actual_rooms, expected_rooms, "chance step {step}: room questions");

            if let Next::Say(word) = &actual {
                for (index, room) in ROOMS.iter().enumerate() {
                    if !visible[index] {
                        assert!(!word.contains(&format!("\"{room}\"")), "chance step {step}: invisible room {room}");
                    }
                }
            }

            let said = matches!(actual, Next::Say(_));
            wake = match actual {
                Next::WaitUntil(moment) => Some(moment),
                _ => None,
            };
            if !said {
                break;
            }
            previous_says += 1;
            assert!(previous_says <= 2, "chance step {step}: too many words at once");
        }
    }
}
