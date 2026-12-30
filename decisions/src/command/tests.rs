// Made from command/src/tests.rs by scripts/plain_rust.py. Change that file, not this one.
// SPDX-License-Identifier: Apache-2.0

use super::{Answer::*, Light::*, Reason::*, State::*, *};

const LOGIN: Login = Login { number: 3, person: 1, open_until: u64::MAX, closed_by_the_owner: false };
const LAMP: Device = Device {
    number: 7, kind: Kind::Lamp, lowest: Some(200), seen_since_the_start: true, protects_itself: false,
    last_hand: Some(999), newest: 42,
};
/// Here everything is right.
const NOW: Moment = Moment {
    time: 1_000, login: Some(LOGIN), allowed: true, from_us: true, device: Some(LAMP), maintenance: false,
    writer: 5, writes_until: u64::MAX, highest_writer: 5,
};
const WISH: Command = Command { number: 9, device: 7, wish: At(5_000), asks_for: 20_000 };
const NEW: Record = Record {
    number: 9, login: 3, person: 1, device: 7, wish: At(5_000), writer: 5, place: 42, holds_until: 11_000,
    state: Waiting(1_000), asks_for: 20_000,
};
const SENT: Record = Record { state: OnItsWay(1_000), ..NEW };
const REPORT: Report = Report { device: 7, time: 1_500, is_only_a_copy: false, shows: At(5_000) };

fn by(login: Login) -> Moment { Moment { login: Some(login), ..NOW } }
fn with(device: Device) -> Moment { Moment { device: Some(device), ..NOW } }
fn came(now: u64, report: Report) -> State { what_came(SENT, now, 40, Some(report)).state }

/// Until when a new command holds, or why it is not taken in.
fn new(command: Command, now: Moment) -> Result<u64, Reason> {
    let Taken(new) = take_in(command, now, None, 41)? else { panic!() };
    Ok(new.holds_until)
}

/// Each example is what is asked, and what the answer has to be.
macro_rules! examples {
    ($($name:ident: $($asked:expr => $answer:expr),+;)+) => {
        $(#[test]
        fn $name() {
            $(assert!($asked == $answer);)+
        })+
    };
}

examples! {
    what_is_right_goes_once_and_never_again:
        take_in(WISH, NOW, None, 41) => Ok(Taken(NEW)),
        may_go(NEW, NOW) => Ok(SENT),
        may_go(SENT, NOW) => Err(NotWaiting);
    of_two_writers_the_one_with_the_lower_number_writes_nothing:
        new(WISH, Moment { writer: 4, ..NOW }) => Err(NotTheWriter),
        may_go(Record { writer: 4, ..NEW }, Moment { writer: 4, ..NOW }) => Err(NotTheWriter),
        may_go(Record { writer: 4, ..NEW }, NOW) => Err(NotTheWriter);
    a_writer_whose_time_runs_out:
        may_go(NEW, Moment { writes_until: 1_001, ..NOW }) => Ok(SENT),
        may_go(NEW, Moment { writes_until: 1_000, ..NOW }) => Err(NotTheWriter),
        may_go(NEW, Moment { writes_until: 999, ..NOW }) => Err(NotTheWriter),
        new(WISH, Moment { writes_until: 1_000, ..NOW }) => Err(NotTheWriter);
    the_same_number_twice_at_the_same_moment:
        take_in(WISH, NOW, Some(NEW), 42) => Ok(SameAgain(Waiting(1_000)));
    the_same_number_with_another_wish_device_person_or_login:
        take_in(Command { wish: At(5_001), ..WISH }, NOW, Some(NEW), 42) => Err(NumberIsUsed),
        take_in(Command { device: 8, ..WISH }, with(Device { number: 8, ..LAMP }), Some(NEW), 42) => Err(NumberIsUsed),
        take_in(WISH, by(Login { person: 2, ..LOGIN }), Some(NEW), 42) => Err(NumberIsUsed),
        take_in(WISH, by(Login { number: 4, ..LOGIN }), Some(NEW), 42) => Err(NumberIsUsed);
    the_same_number_with_another_time_to_hold:
        take_in(Command { asks_for: 9_999, ..WISH }, NOW, Some(NEW), 42) => Err(NumberIsUsed);
    a_login_that_ends_or_is_closed_by_the_owner_in_between:
        may_go(NEW, by(Login { open_until: 1_000, ..LOGIN })) => Err(NotLoggedIn),
        may_go(NEW, by(Login { closed_by_the_owner: true, ..LOGIN })) => Err(NotLoggedIn),
        may_go(NEW, by(Login { number: 4, ..LOGIN })) => Err(NotLoggedIn),
        may_go(NEW, Moment { login: None, ..NOW }) => Err(NotLoggedIn);
    a_right_that_is_taken_away_in_between:
        may_go(NEW, Moment { allowed: false, ..NOW }) => Err(NotAllowed),
        may_go(NEW, Moment { from_us: false, ..NOW }) => Err(NotFromUs);
    the_last_possible_moment_of_a_login:
        new(WISH, by(Login { open_until: 1_001, ..LOGIN })) => Ok(11_000),
        new(WISH, by(Login { open_until: 1_000, ..LOGIN })) => Err(NotLoggedIn);
    more_than_ten_seconds_none_and_the_largest_number:
        [10_001, 0, u64::MAX].map(|asks_for| new(Command { asks_for, ..WISH }, NOW)) => [Ok(11_000), Ok(1_000), Ok(11_000)],
        may_go(Record { holds_until: 1_000, ..NEW }, NOW) => Err(TooLate),
        [10_999, 11_000].map(|time| may_go(NEW, Moment { time, ..NOW }).err()) => [None, Some(TooLate)];
    a_clock_near_the_largest_number:
        new(WISH, Moment { time: u64::MAX - 1, ..NOW }) => Ok(u64::MAX),
        take_in(WISH, NOW, None, u64::MAX) => Err(NoPlaceLeft),
        what_came(Record { state: OnItsWay(u64::MAX - 1), ..NEW }, u64::MAX, 40, None).state => OnItsWay(u64::MAX - 1);
    a_restart_while_it_waits_while_it_is_on_its_way_and_after_it_was_done:
        after_a_restart(NEW) => Record { state: Unknown, ..NEW },
        after_a_restart(SENT) => Record { state: Unknown, ..NEW },
        after_a_restart(Record { state: Done, ..NEW }) => Record { state: Done, ..NEW };
    a_report_from_before_about_another_device_only_a_copy_and_none:
        came(2_000, REPORT) => Done,
        came(2_000, Report { time: 1_000, ..REPORT }) => OnItsWay(1_000),
        came(2_000, Report { device: 8, ..REPORT }) => OnItsWay(1_000),
        came(2_000, Report { is_only_a_copy: true, ..REPORT }) => OnItsWay(1_000),
        [5_999, 6_000].map(|now| what_came(SENT, now, 40, None).state) => [OnItsWay(1_000), Unknown];
    a_report_one_step_away_and_one_more_than_a_step:
        [4_960, 5_040].map(|it| came(2_000, Report { shows: At(it), ..REPORT })) => [Done; 2],
        [4_959, 5_041].map(|it| came(2_000, Report { shows: At(it), ..REPORT })) => [Different; 2],
        [On, Off].map(|shows| came(2_000, Report { shows, ..REPORT })) => [OnItsWay(1_000), Different];
    a_report_of_10001_with_every_step_and_a_step_of_10000_and_10001:
        (0..=u16::MAX).all(|it| what_came(SENT, 2_000, it, Some(Report { shows: At(10_001), ..REPORT })) == SENT) => true,
        [10_000, 10_001].map(|step| what_came(SENT, 2_000, step, Some(REPORT)).state) => [Done, OnItsWay(1_000)];
    an_older_command_when_a_newer_one_came_in:
        may_go(NEW, with(Device { newest: 43, ..LAMP })) => Err(NotTheNewest);
    a_lamp_that_nobody_knows_that_was_not_seen_or_cannot_be_dimmed:
        new(WISH, Moment { device: None, ..NOW }) => Err(UnknownDevice),
        new(WISH, with(Device { seen_since_the_start: false, ..LAMP })) => Err(NotSeen),
        new(WISH, with(Device { lowest: None, ..LAMP })) => Err(WrongBrightness),
        new(Command { wish: On, ..WISH }, with(Device { lowest: None, ..LAMP })) => Ok(11_000);
    a_brightness_of_0_below_the_lowest_10000_and_10001:
        [0, 199, 10_001].map(|it| new(Command { wish: At(it), ..WISH }, NOW)) => [Err(WrongBrightness); 3],
        [200, 10_000].map(|it| new(Command { wish: At(it), ..WISH }, NOW)) => [Ok(11_000); 2];
    a_lock_a_garage_door_and_the_alarm:
        [Kind::Lock, Kind::GarageDoor, Kind::Alarm, Kind::Other].map(|kind| {
            let now = with(Device { kind, ..LAMP });
            (new(WISH, now), take_in(WISH, now, Some(NEW), 42), may_go(NEW, now))
        }) => [(Err(NotALamp), Err(NotALamp), Err(NotALamp)); 4];
    maintenance_the_lamp_itself_and_a_hand_in_between:
        may_go(NEW, Moment { maintenance: true, ..NOW }) => Err(Maintenance),
        may_go(NEW, with(Device { protects_itself: true, ..LAMP })) => Err(ProtectsItself),
        may_go(NEW, with(Device { last_hand: Some(1_000), ..LAMP })) => Err(AHandWasThere);
}

/// Two people send a command each, the second one some steps later. A command comes in (step 0), comes in again
/// because the answer got lost (1), goes out if it may (2, 3), is reported (4), and five seconds pass (5). The line
/// breaks before the lamp (1), after the lamp has done it (2) or not at all (0).
#[test]
fn two_people_two_writers_and_a_restart_at_every_moment() {
    let (mut now, mut lamp, mut shows, mut last_place, mut ends) = (NOW, LAMP, Off, 0, [0; 3]);
    for n in 0..7 * 3 * 13 * 13 * 3 {
        let (lag, line, restart, hand) = (n % 7, n / 7 % 3, n / 21 % 13, n / 273 % 13);
        let login = |who: usize| Some(Login { number: who as u64, person: who as u64, ..LOGIN });
        let command = |who| Command { number: (n * 2 + who) as u64, wish: [Off, On, At(200), At(10_000)][(n + who) % 4], ..WISH };
        let (mut written, mut remembered, mut goes_out) = ([None; 2], [None; 2], [false; 2]);
        let (mut came_in, mut reached, mut was_seen) = ([0; 2], [0; 2], [false; 2]);
        for moment in 0..12_usize {
            // What was written down goes out at once.
            if moment != 3 && moment != lag + 3 {
                now.time += 10 + n as u64 / 3_549 * 3_000;
            }
            if moment == hand {
                lamp.last_hand = Some(now.time);
                shows = if shows == Off { On } else { Off };
            }
            if moment == restart {
                (now.writer, now.highest_writer) = (now.writer + 1, now.writer + 1);
                // The old writer is still there and does not know that it is old.
                (remembered, goes_out) = (written, [false; 2]);
                written = written.map(|it| it.map(after_a_restart));
            }
            for (who, step) in [(0, Some(moment)), (1, moment.checked_sub(lag))] {
                let Some(step) = step else { continue };
                let now = Moment { login: login(who), device: Some(lamp), ..now };
                let old = remembered[who].and_then(|it| may_go(it, Moment { writer: now.writer - 1, ..now }).ok());
                let new = if goes_out[who] && line != 1 { written[who] } else { None };
                for sent in [old, new].into_iter().flatten() {
                    assert!(now.time < came_in[who] + 10_000 && sent.writer == now.highest_writer);
                    reached[who] += 1;
                    shows = sent.wish;
                }
                match (step, written[who]) {
                    (0 | 1, _) => match take_in(command(who), now, written[who], last_place) {
                        Ok(Taken(it)) => {
                            (written[who], came_in[who]) = (Some(it), now.time);
                            (last_place, lamp.newest) = (it.place, it.place);
                        }
                        again => assert!(again.ok() == written[who].map(|it| SameAgain(it.state))),
                    },
                    (4, Some(it)) if line != 2 => {
                        was_seen[who] = if it.wish == On { shows != Off } else { shows == it.wish };
                        written[who] = Some(what_came(it, now.time, 40, Some(Report { time: now.time, shows, ..REPORT })));
                    }
                    (5, Some(it)) => written[who] = Some(what_came(it, now.time + 5_000, 40, None)),
                    // The house asks for everything that is written down, again and again.
                    (_, Some(it)) => {
                        let answer = may_go(it, now);
                        goes_out[who] = answer.is_ok();
                        written[who] = Some(answer.unwrap_or(what_came(it, now.time, 40, None)));
                    }
                    _ => {}
                }
            }
        }
        for who in 0..2 {
            let it = written[who].unwrap();
            assert!(reached[who] <= 1 && (was_seen[who] || it.state != Done));
            // One of them asks again, and the other one reads what is written down.
            let again = take_in(command(who), Moment { login: login(who), ..now }, Some(it), last_place);
            assert!(again == Ok(SameAgain(it.state)));
            ends[[Done, Different, Unknown].iter().position(|end| *end == it.state).unwrap()] += 1;
        }
    }
    assert_eq!(ends, [2_744, 1_380, 17_170]);
}
