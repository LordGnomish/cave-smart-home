// Made from answer/src/lib.rt by scripts/plain_rust.py. Change that file, not this one.
// SPDX-License-Identifier: Apache-2.0
//! May this question be answered? The decision about session, person and room.
//!
//! This only decides. It has no clock, no network, no file and no memory. The house looks
//! everything up anew for each question and for each word on the open line, and hands it in.
//! After each question it writes down what `what_is_written_down` says, whatever the decision
//! was. Otherwise a clock that goes back could open a session again. All of this is one step.
//! Otherwise the house could undo that the owner has closed the session in between.
//!
//! All moments are in milliseconds, on the clock of the house.

#[cfg(test)]
mod tests;


const MINUTE: u64 = 60 * 1_000;
const DAY: u64 = 24 * 60 * MINUTE;

/// What is written down about a session.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Session {
    pub began: u64,
    /// At first this is when it began.
    pub last_used: u64,
    /// The owner has closed it, or it was over when somebody asked.
    pub closed: bool,
}

/// Everything that is true at the moment of a question, or of a word on the open line.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub time: u64,
    pub session: Option<Session>,
    /// Whether the key of its person was taken away since it began. A new key does not undo that.
    pub key_taken_away: bool,
    /// Whether the question came from our own page or app. For a word on the open line this is
    /// the question that opened it.
    pub from_us: bool,
    pub is_owner: bool,
    /// When this person last said yes with his passkey.
    pub last_yes: Option<u64>,
}

/// Whether this person may see one room or one thing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Right {
    /// Nobody knows such a room or thing.
    NotThere,
    MayNotSee,
    MaySee,
    /// It is only for the owner. The house says so whoever asks.
    OnlyForTheOwner,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Question {
    /// The values of one room.
    Room(Right),
    /// The values of the whole home.
    Home,
    Names,
    /// The open line, on which the house says what is new.
    Line,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Answer,
    /// 401
    SignedOut,
    /// 403
    NotAllowed,
    /// 400
    WrongForm,
}

/// What becomes of a word on the open line.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OnTheLine {
    Say,
    /// This person may not see it. The line stays.
    LeaveOut,
    /// The session is not open any more.
    EndTheLine,
}

/// A question has reached the house. It is `None` if it has a wrong form.
#[must_use]
pub fn may_answer(question: Option<Question>, now: Moment) -> Decision
{
    if !is_open(now) {
        return Decision::SignedOut;
    }
    if !now.from_us {
        return Decision::NotAllowed;
    }
    match question {
        None => Decision::WrongForm,
        Some(Question::Room(right)) if !may_see(right, now) => Decision::NotAllowed,
        Some(Question::Room(_) | Question::Home | Question::Names | Question::Line) => Decision::Answer,
    }
}

/// Whether one room or one thing is in the answer about the whole home. The house asks the same
/// for each name. If all names were in the answer, it would tell which rooms are there.
#[must_use]
pub fn what_is_seen(right: Right, now: Moment) -> bool
{
    matches!(may_answer(Some(Question::Room(right)), now), Decision::Answer)
}

/// A word about one room or one thing is about to go out on the open line. The house asks this
/// for each single word. Such a word is no use of the session, so nothing is written down after
/// it. Only when the line ends, the house writes down what `what_is_written_down` says.
#[must_use]
pub fn may_say(right: Right, now: Moment) -> OnTheLine
{
    match may_answer(Some(Question::Room(right)), now) {
        Decision::Answer => OnTheLine::Say,
        Decision::SignedOut => OnTheLine::EndTheLine,
        Decision::NotAllowed | Decision::WrongForm => OnTheLine::LeaveOut,
    }
}

/// What the house writes down about the session after a question. While the session is open, each
/// question from our own page or app is a use, whatever the decision was. Once it is not open, it
/// is closed for good.
#[must_use]
pub fn what_is_written_down(now: Moment) -> Option<Session>
{
    let session = now.session?;
    Some(if !is_open(now) {
        Session { closed: true, ..session }
    } else if now.from_us {
        Session { last_used: now.time, ..session }
    } else {
        session
    })
}

fn is_open(now: Moment) -> bool
{
    let Some(it) = now.session else {
        return false;
    };
    !it.closed
        && !now.key_taken_away
        && it.began <= now.time
        && now.time - it.began < 180 * DAY
        // After the clock went back, the last use can lie in the future.
        && now.time.saturating_sub(it.last_used) < 30 * DAY
}

fn may_see(right: Right, now: Moment) -> bool
{
    match right {
        Right::NotThere | Right::MayNotSee => false,
        Right::MaySee => true,
        Right::OnlyForTheOwner => is_surely_the_owner(now),
    }
}

fn is_surely_the_owner(now: Moment) -> bool
{
    let Some(yes) = now.last_yes else {
        return false;
    };
    // After the clock went back, the yes can lie in the future. Then nobody knows how old it is.
    now.is_owner && yes <= now.time && now.time - yes <= 5 * MINUTE
}
