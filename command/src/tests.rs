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
const WISH: Command = Command { number: 9, device: 7, wish: At(5_000), asks_for: 10_000 };
const NEW: Record = Record {
    number: 9, login: 3, person: 1, device: 7, wish: At(5_000), writer: 5, place: 42, holds_until: 11_000,
    state: Waiting(1_000),
};
const SENT: Record = Record { state: OnItsWay(1_000), ..NEW };
const REPORT: Report = Report { device: 7, time: 1_500, is_only_a_copy: false, shows: At(5_000) };

fn by(login: Login) -> Moment {
    Moment { login: Some(login), ..NOW }
}

fn with(device: Device) -> Moment {
    Moment { device: Some(device), ..NOW }
}

/// Until when a new command holds, or why there is none.
fn new(command: Command, now: Moment) -> Result<u64, Reason> {
    match take_in(command, now, None, 41)? {
        Taken(new) => Ok(new.holds_until),
        SameAgain(_) => panic!(),
    }
}

/// What became of the sent command, by the time and a report.
fn came(now: u64, report: Report) -> State {
    what_came(SENT, now, 40, Some(report)).state
}

/// Each example is what is asked, and what the answer has to be.
macro_rules! examples {
    ($($name:ident { $($asked:expr => $answer:expr,)+ })+) => {
        $(#[test]
        fn $name() {
            $(assert_eq!($asked, $answer);)+
        })+
    };
}

examples! {
    what_is_right_goes_once_and_never_again {
        take_in(WISH, NOW, None, 41) => Ok(Taken(NEW)),
        may_go(NEW, NOW) => Ok(SENT),
        may_go(SENT, NOW) => Err(NotWaiting),
    }
    of_two_writers_the_one_with_the_lower_number_writes_nothing {
        new(WISH, Moment { writer: 4, ..NOW }) => Err(NotTheWriter),
        may_go(Record { writer: 4, ..NEW }, Moment { writer: 4, ..NOW }) => Err(NotTheWriter),
        may_go(Record { writer: 4, ..NEW }, NOW) => Err(NotTheWriter),
    }
    a_writer_whose_time_runs_out {
        may_go(NEW, Moment { writes_until: 1_001, ..NOW }) => Ok(SENT),
        may_go(NEW, Moment { writes_until: 1_000, ..NOW }) => Err(NotTheWriter),
        may_go(NEW, Moment { writes_until: 999, ..NOW }) => Err(NotTheWriter),
        new(WISH, Moment { writes_until: 1_000, ..NOW }) => Err(NotTheWriter),
    }
    the_same_number_twice_at_the_same_moment {
        take_in(WISH, NOW, Some(NEW), 42) => Ok(SameAgain(Waiting(1_000))),
    }
    the_same_number_with_something_else_in_it {
        take_in(Command { wish: At(5_001), ..WISH }, NOW, Some(NEW), 42) => Err(NumberIsUsed),
        take_in(Command { device: 8, ..WISH }, with(Device { number: 8, ..LAMP }), Some(NEW), 42) => Err(NumberIsUsed),
        take_in(WISH, by(Login { person: 2, ..LOGIN }), Some(NEW), 42) => Err(NumberIsUsed),
        take_in(WISH, by(Login { number: 4, ..LOGIN }), Some(NEW), 42) => Err(NumberIsUsed),
    }
    a_login_that_ends_or_is_closed_by_the_owner_in_between {
        may_go(NEW, by(Login { open_until: 1_000, ..LOGIN })) => Err(NotLoggedIn),
        may_go(NEW, by(Login { closed_by_the_owner: true, ..LOGIN })) => Err(NotLoggedIn),
        may_go(NEW, Moment { login: None, ..NOW }) => Err(NotLoggedIn),
        may_go(NEW, by(Login { number: 4, ..LOGIN })) => Err(NotLoggedIn),
    }
    a_right_that_is_taken_away_in_between {
        may_go(NEW, Moment { allowed: false, ..NOW }) => Err(NotAllowed),
        may_go(NEW, Moment { from_us: false, ..NOW }) => Err(NotFromUs),
    }
    the_last_possible_moment_of_a_login {
        new(WISH, by(Login { open_until: 1_001, ..LOGIN })) => Ok(11_000),
        new(WISH, by(Login { open_until: 1_000, ..LOGIN })) => Err(NotLoggedIn),
    }
    more_than_ten_seconds_none_and_the_largest_number {
        new(Command { asks_for: 10_001, ..WISH }, NOW) => Ok(11_000),
        new(Command { asks_for: 0, ..WISH }, NOW) => Ok(1_000),
        new(Command { asks_for: u64::MAX, ..WISH }, NOW) => Ok(11_000),
        may_go(Record { holds_until: 1_000, ..NEW }, NOW) => Err(TooLate),
        may_go(NEW, Moment { time: 10_999, ..NOW }).is_ok() => true,
        may_go(NEW, Moment { time: 11_000, ..NOW }) => Err(TooLate),
    }
    a_clock_near_the_largest_number {
        new(WISH, Moment { time: u64::MAX - 1, ..NOW }) => Ok(u64::MAX),
        take_in(WISH, NOW, None, u64::MAX) => Err(NoPlaceLeft),
        what_came(Record { state: OnItsWay(u64::MAX - 1), ..NEW }, u64::MAX, 40, None).state => OnItsWay(u64::MAX - 1),
    }
    a_restart_while_it_waits_while_it_is_on_its_way_and_after_it_was_done {
        after_a_restart(NEW) => Record { state: Unknown, ..NEW },
        after_a_restart(SENT) => Record { state: Unknown, ..NEW },
        after_a_restart(Record { state: Done, ..NEW }) => Record { state: Done, ..NEW },
    }
    a_report_from_before_about_another_device_only_a_copy_and_none {
        came(2_000, REPORT) => Done,
        came(2_000, Report { time: 1_000, ..REPORT }) => OnItsWay(1_000),
        came(2_000, Report { device: 8, ..REPORT }) => OnItsWay(1_000),
        came(2_000, Report { is_only_a_copy: true, ..REPORT }) => OnItsWay(1_000),
        what_came(SENT, 5_999, 40, None).state => OnItsWay(1_000),
        what_came(SENT, 6_000, 40, None).state => Unknown,
    }
    a_report_one_step_away_and_one_more_than_a_step {
        came(2_000, Report { shows: At(5_040), ..REPORT }) => Done,
        came(2_000, Report { shows: At(4_960), ..REPORT }) => Done,
        came(2_000, Report { shows: At(5_041), ..REPORT }) => Different,
        came(2_000, Report { shows: At(4_959), ..REPORT }) => Different,
        came(2_000, Report { shows: On, ..REPORT }) => OnItsWay(1_000),
    }
    an_older_command_when_a_newer_one_came_in {
        may_go(NEW, with(Device { newest: 43, ..LAMP })) => Err(NotTheNewest),
    }
    a_lamp_that_nobody_knows_that_was_not_seen_or_cannot_be_dimmed {
        new(WISH, Moment { device: None, ..NOW }) => Err(UnknownDevice),
        new(WISH, with(Device { seen_since_the_start: false, ..LAMP })) => Err(NotSeen),
        new(WISH, with(Device { lowest: None, ..LAMP })) => Err(WrongBrightness),
        new(Command { wish: On, ..WISH }, with(Device { lowest: None, ..LAMP })) => Ok(11_000),
    }
    a_brightness_of_0_below_the_lowest_10000_and_10001 {
        [0, 199, 10_001].map(|it| new(Command { wish: At(it), ..WISH }, NOW)) => [Err(WrongBrightness); 3],
        [200, 10_000].map(|it| new(Command { wish: At(it), ..WISH }, NOW)) => [Ok(11_000); 2],
    }
    a_lock_a_garage_door_and_the_alarm {
        [Kind::Lock, Kind::GarageDoor, Kind::Alarm, Kind::Other].map(|kind| {
            let now = with(Device { kind, ..LAMP });
            (new(WISH, now), take_in(WISH, now, Some(NEW), 42), may_go(NEW, now))
        }) => [(Err(NotALamp), Err(NotALamp), Err(NotALamp)); 4],
    }
    maintenance_protection_and_a_hand_in_between {
        may_go(NEW, Moment { maintenance: true, ..NOW }) => Err(Maintenance),
        may_go(NEW, with(Device { protects_itself: true, ..LAMP })) => Err(ProtectsItself),
        may_go(NEW, with(Device { last_hand: Some(1_000), ..LAMP })) => Err(AHandWasThere),
    }
}
