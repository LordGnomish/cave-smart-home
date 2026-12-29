// Made from answer/src/tests.rs by scripts/plain_rust.py. Change that file, not this one.
// SPDX-License-Identifier: Apache-2.0

use super::{Decision::*, OnTheLine::*, Question::*, Right::*, *};

// The numbers are written out here, so that a wrong one in lib.rt is noticed.
const DAYS: u64 = 86_400_000;
const BEGAN: u64 = 1_000 * DAYS;

const SESSION: Session = Session { began: BEGAN, last_used: BEGAN, closed: false };
/// Here everything is right.
const NOW: Moment = Moment {
    time: BEGAN + 10 * DAYS, session: Some(SESSION), key_taken_away: false, from_us: true, is_owner: false,
    last_yes: None,
};
const QUESTIONS: [Option<Question>; 8] = [
    None, Some(Room(NotThere)), Some(Room(MayNotSee)), Some(Room(MaySee)), Some(Room(OnlyForTheOwner)), Some(Home),
    Some(Names), Some(Line),
];

fn at(time: u64) -> Moment { Moment { time, ..NOW } }
fn with(session: Session) -> Moment { Moment { session: Some(session), ..NOW } }
/// At another time, after the house has written down what the question of `now` left behind.
fn later(now: Moment, time: u64) -> Moment { Moment { time, session: what_is_written_down(now), ..NOW } }
/// The owner, whose last yes was so long ago.
fn owner(ago: u64) -> Moment { Moment { is_owner: true, last_yes: Some(NOW.time - ago), ..NOW } }
/// Somebody asks for a room that this person may see.
fn asks(now: Moment) -> Decision { may_answer(Some(Room(MaySee)), now) }
/// What becomes of one room or thing: asked for alone, in the whole home, and on the open line.
fn three_ways(right: Right, now: Moment) -> (Decision, bool, OnTheLine) {
    (may_answer(Some(Room(right)), now), what_is_seen(right, now), may_say(right, now))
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
    what_is_right_is_answered:
        QUESTIONS.map(|it| may_answer(it, NOW)) =>
            [WrongForm, NotAllowed, NotAllowed, Answer, NotAllowed, Answer, Answer, Answer],
        three_ways(MaySee, NOW) => (Answer, true, Say);
    a_question_from_elsewhere_gets_no_answer_and_is_no_use:
        QUESTIONS.map(|it| may_answer(it, Moment { from_us: false, ..NOW })) => [NotAllowed; 8],
        three_ways(MaySee, Moment { from_us: false, ..NOW }) => (NotAllowed, false, LeaveOut),
        what_is_written_down(Moment { from_us: false, ..NOW }) => Some(SESSION);
    a_session_at_its_last_moment_at_that_moment_and_after_it_for_the_30_days:
        [2_591_999_999, 2_592_000_000, 2_592_000_001].map(|gone| asks(at(BEGAN + gone))) =>
            [Answer, SignedOut, SignedOut],
        // A use gives it 30 days more.
        [59 * DAYS - 1, 59 * DAYS].map(|gone| asks(later(at(BEGAN + 29 * DAYS), BEGAN + gone))) => [Answer, SignedOut];
    a_session_at_its_last_moment_at_that_moment_and_after_it_for_the_180_days:
        [15_551_999_999, 15_552_000_000, 15_552_000_001].map(|gone| {
            let used_every_day = Session { last_used: BEGAN + 179 * DAYS, ..SESSION };
            asks(Moment { time: BEGAN + gone, ..with(used_every_day) })
        }) => [Answer, SignedOut, SignedOut];
    a_session_that_was_used_while_it_was_already_over:
        what_is_written_down(at(BEGAN + 30 * DAYS)) => Some(Session { closed: true, ..SESSION }),
        [30, 31, 59].map(|day| asks(later(at(BEGAN + 30 * DAYS), BEGAN + day * DAYS))) => [SignedOut; 3];
    a_clock_that_goes_back:
        // Before the last use it is still open, and the new use counts from the new time.
        asks(with(Session { last_used: NOW.time + 5 * DAYS, ..SESSION })) => Answer,
        what_is_written_down(with(Session { last_used: NOW.time + 5 * DAYS, ..SESSION })) =>
            Some(Session { last_used: NOW.time, ..SESSION }),
        // Before its beginning it is not open, and what was once not open stays so.
        [BEGAN - 1, BEGAN].map(|time| asks(at(time))) => [SignedOut, Answer],
        [BEGAN - 1, BEGAN + 30 * DAYS].map(|time| asks(later(at(time), NOW.time))) => [SignedOut; 2],
        // A yes from a moment that is still to come does not count.
        three_ways(OnlyForTheOwner, Moment { last_yes: Some(NOW.time + 1), ..owner(0) }) =>
            (NotAllowed, false, LeaveOut);
    a_clock_that_is_near_the_largest_number:
        asks(at(u64::MAX)) => SignedOut,
        [0, 1].map(|ago| {
            let new = Session { began: u64::MAX - ago, last_used: u64::MAX - ago, closed: false };
            let now = Moment { time: u64::MAX, last_yes: Some(u64::MAX - ago), is_owner: true, ..with(new) };
            (may_answer(Some(Room(OnlyForTheOwner)), now), what_is_written_down(now).unwrap().last_used)
        }) => [(Answer, u64::MAX); 2];
    a_session_that_the_owner_has_closed:
        asks(with(Session { closed: true, ..SESSION })) => SignedOut,
        what_is_written_down(with(Session { closed: true, ..SESSION })) => Some(Session { closed: true, ..SESSION });
    a_session_whose_person_has_lost_the_key:
        asks(Moment { key_taken_away: true, ..NOW }) => SignedOut,
        // Not even with a new key.
        asks(later(Moment { key_taken_away: true, ..NOW }, NOW.time)) => SignedOut;
    no_session_and_a_room_that_is_not_there:
        may_answer(Some(Room(NotThere)), Moment { session: None, ..NOW }) => SignedOut,
        what_is_written_down(Moment { session: None, ..NOW }) => None;
    a_room_that_is_not_there_and_a_room_that_is_not_allowed:
        [NotThere, MayNotSee].map(|right| three_ways(right, NOW)) => [(NotAllowed, false, LeaveOut); 2];
    the_whole_home_for_one_who_may_see_one_room_of_three_and_for_one_who_may_see_none:
        may_answer(Some(Home), NOW) => Answer,
        [MayNotSee, MaySee, MayNotSee].map(|room| what_is_seen(room, NOW)) => [false, true, false],
        [MayNotSee; 3].map(|room| what_is_seen(room, NOW)) => [false; 3];
    a_right_that_is_taken_away_while_the_open_line_is_there:
        [MaySee, MayNotSee].map(|right| may_say(right, NOW)) => [Say, LeaveOut],
        [MaySee, MayNotSee].map(|right| may_say(right, at(BEGAN + 30 * DAYS))) => [EndTheLine; 2];
    an_owner_whose_last_yes_is_five_minutes_old_and_one_second_older:
        [0, 300_000].map(|ago| three_ways(OnlyForTheOwner, owner(ago))) => [(Answer, true, Say); 2],
        [300_001, 301_000].map(|ago| three_ways(OnlyForTheOwner, owner(ago))) => [(NotAllowed, false, LeaveOut); 2],
        three_ways(OnlyForTheOwner, Moment { last_yes: None, ..owner(0) }) => (NotAllowed, false, LeaveOut);
    somebody_else_with_a_yes_that_is_one_second_old:
        three_ways(OnlyForTheOwner, Moment { is_owner: false, ..owner(1_000) }) => (NotAllowed, false, LeaveOut);
}

/// Whatever is asked, and whatever else is right or wrong.
#[test]
fn without_an_open_session_there_is_only_one_answer() {
    let closed = Moment { key_taken_away: true, ..with(Session { closed: true, ..SESSION }) };
    for over in [Moment { session: None, ..NOW }, at(0), at(BEGAN + 30 * DAYS), at(BEGAN + 180 * DAYS), closed] {
        for (from_us, is_owner) in [(true, true), (true, false), (false, true), (false, false)] {
            for last_yes in [None, Some(over.time)] {
                let now = Moment { from_us, is_owner, last_yes, ..over };
                assert!(QUESTIONS.map(|it| may_answer(it, now)) == [SignedOut; 8]);
                for right in [NotThere, MayNotSee, MaySee, OnlyForTheOwner] {
                    assert!(three_ways(right, now) == (SignedOut, false, EndTheLine));
                }
            }
        }
    }
}

/// Four questions, one after the other, each from our own page or from elsewhere, and each at any of these days.
/// So the clock jumps ahead and goes back in every way.
#[test]
fn what_was_once_over_stays_over_whatever_the_clock_does() {
    const ON: [i64; 9] = [-1, 0, 1, 29, 30, 59, 60, 179, 180];
    let mut still_open = 0;
    for n in 0..18_usize.pow(4) {
        let (mut session, mut last_use, mut is_over) = (Some(SESSION), 0, false);
        for step in 0..4 {
            let choice = n / 18_usize.pow(step) % 18;
            let (day, from_us) = (ON[choice / 2], choice % 2 == 0);
            let now = Moment { time: ((1_000 + day) as u64) * DAYS, session, from_us, ..NOW };
            is_over = is_over || day < 0 || day >= 180 || day >= last_use + 30;
            assert!(asks(now) == if is_over { SignedOut } else if from_us { Answer } else { NotAllowed });
            assert!((may_say(MaySee, now) == EndTheLine) == is_over);
            if from_us && !is_over {
                last_use = day;
            }
            session = what_is_written_down(now);
        }
        still_open += usize::from(!is_over);
    }
    assert_eq!(still_open, 2_188);
}
