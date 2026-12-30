// Made from command/src/lib.rt by scripts/plain_rust.py. Change that file, not this one.
// SPDX-License-Identifier: Apache-2.0
//! May this command go? The decision about a lamp.
//!
//! This only decides. It has no clock, no network, no file and no memory. Whoever asks looks
//! everything up anew for each question and hands it in. A record that comes out is written down
//! first, and only then something is sent.
//!
//! All moments are in milliseconds, on the clock of the house.

#[cfg(test)]
mod tests;


/// What is wanted of a lamp, and what a lamp shows. A brightness is in hundredths of a percent.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Light { Off, On, At(u16) }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind { Lamp, Lock, GarageDoor, Alarm, Other }

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Device {
    pub number: u64,
    pub kind: Kind,
    /// The lowest brightness that it can do. `None` if it cannot be dimmed.
    pub lowest: Option<u16>,
    pub seen_since_the_start: bool,
    pub protects_itself: bool,
    pub last_hand: Option<u64>,
    /// The place of the newest command for it.
    pub newest: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Login { pub number: u64, pub person: u64, pub open_until: u64, pub closed_by_the_owner: bool }

/// Everything that is true at the moment of a question.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub time: u64,
    pub login: Option<Login>,
    /// Whether this person may do this with this device.
    pub allowed: bool,
    /// Whether the wish came from our own page or app.
    pub from_us: bool,
    /// `None` if nobody knows the device.
    pub device: Option<Device>,
    pub maintenance: bool,
    /// The writer that asks, until when its time runs, and the highest number of all writers.
    pub writer: u64,
    pub writes_until: u64,
    pub highest_writer: u64,
}

/// What has reached the house.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub number: u64,
    pub device: u64,
    pub wish: Light,
    /// For how long it wants to hold. It gets ten seconds at the most.
    pub asks_for: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// It came in at this moment, and nothing has gone out.
    Waiting(u64),
    /// It went out at this moment, and nothing more is known.
    OnItsWay(u64),
    /// The device itself has reported what was wanted, or something else.
    Done, Different,
    /// Nobody knows what became of it.
    Unknown,
}

/// A command that was taken in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Record {
    pub number: u64,
    pub login: u64,
    pub person: u64,
    pub device: u64,
    pub wish: Light,
    pub asks_for: u64,
    /// The writer that took it in.
    pub writer: u64,
    /// Its place in the order of all commands.
    pub place: u64,
    pub holds_until: u64,
    pub state: State,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Report { pub device: u64, pub time: u64, pub is_only_a_copy: bool, pub shows: Light }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Answer { Taken(Record), SameAgain(State) }

/// Why the answer is no.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The login has ended, the owner has closed it, or it is not the one of this command.
    NotLoggedIn,
    NotAllowed, NotFromUs, NotALamp,
    /// Something else came in under this number.
    NumberIsUsed,
    /// Another writer has a higher number or took this in, or the time of this one is over.
    NotTheWriter,
    Maintenance, UnknownDevice, NotSeen, ProtectsItself, WrongBrightness, NoPlaceLeft,
    /// It went out before, or it is over.
    NotWaiting,
    TooLate, NotTheNewest,
    /// A hand was at the device after the command came in.
    AHandWasThere,
}

/// A command has reached the house. `written` is what was written down under its number, and
/// `last_place` is the last place that was given.
pub fn take_in(command: Command, now: Moment, written: Option<Record>, last_place: u64) -> Result<Answer, Reason>
{
    let login = who_asks(now)?;
    if let Some(old) = written {
        let same = old.number == command.number
            && old.login == login.number
            && old.person == login.person
            && old.device == command.device
            && old.wish == command.wish
            && old.asks_for == command.asks_for;
        only_if(same, Reason::NumberIsUsed)?;
        return Ok(Answer::SameAgain(old.state));
    }
    which_device(now, command.device, command.wish)?;
    let place = last_place.checked_add(1).ok_or(Reason::NoPlaceLeft)?;
    Ok(Answer::Taken(Record {
        number: command.number,
        login: login.number,
        person: login.person,
        device: command.device,
        wish: command.wish,
        asks_for: command.asks_for,
        writer: now.writer,
        place,
        holds_until: now.time.saturating_add(command.asks_for.min(10_000)),
        state: State::Waiting(now.time),
    }))
}

/// Something is about to go out to the device. `Ok` is go, with the record as it has to be
/// written down before. `Err` is never, and why. An old writer then writes nothing. Everybody
/// else writes down what `what_came` says, so that it stays never.
pub fn may_go(written: Record, now: Moment) -> Result<Record, Reason>
{
    let who = who_asks(now)?;
    only_if(who.number == written.login && who.person == written.person, Reason::NotLoggedIn)?;
    let lamp = which_device(now, written.device, written.wish)?;
    only_if(written.writer == now.writer, Reason::NotTheWriter)?;
    let State::Waiting(since) = written.state else {
        return Err(Reason::NotWaiting);
    };
    only_if(since <= now.time && now.time - since < 10_000 && now.time < written.holds_until, Reason::TooLate)?;
    only_if(written.place == lamp.newest, Reason::NotTheNewest)?;
    only_if(lamp.last_hand.is_none_or(|hand| hand < since), Reason::AHandWasThere)?;
    Ok(Record { state: State::OnItsWay(now.time), ..written })
}

/// What became of a command after `may_go` was asked. `step` is how far what this lamp reports may
/// be away from what was wanted.
/// `Unknown` is the last word about this command, also when the lamp reports later. What the lamp
/// does now is what its next report says, and that is what people see.
#[must_use]
pub fn what_came(written: Record, now: u64, step: u16, report: Option<Report>) -> Record
{
    let State::OnItsWay(since) = written.state else {
        return after_a_restart(written); // It has not gone out, or it is over.
    };
    let shown = match report {
        // No lamp has such a step or shows so much.
        Some(it) if 10_000 < step || matches!(it.shows, Light::At(shown) if 10_000 < shown) => None,
        Some(it) if it.device == written.device && !it.is_only_a_copy && since < it.time && it.time <= now => Some(it.shows),
        _ => None,
    };
    let came = match (written.wish, shown) {
        (Light::Off, Some(Light::Off)) | (Light::On, Some(Light::On | Light::At(_))) => State::Done,
        (Light::At(wanted), Some(Light::At(shown))) if wanted.abs_diff(shown) <= step => State::Done,
        // One that is on and does not say how bright it is does not say enough.
        (_, None) | (Light::At(_), Some(Light::On)) if since <= now && now - since < 5_000 => State::OnItsWay(since),
        (_, None) | (Light::At(_), Some(Light::On)) => State::Unknown,
        _ => State::Different,
    };
    Record { state: came, ..written }
}

/// What a command becomes when the house starts again.
#[must_use]
pub fn after_a_restart(written: Record) -> Record
{
    let state = match written.state {
        State::Waiting(_) | State::OnItsWay(_) => State::Unknown,
        over => over,
    };
    Record { state, ..written }
}

fn only_if(this_is_so: bool, reason: Reason) -> Result<(), Reason>
{
    if this_is_so { Ok(()) } else { Err(reason) }
}

/// The login that asks, if it may ask this.
fn who_asks(now: Moment) -> Result<Login, Reason>
{
    let login = now.login.ok_or(Reason::NotLoggedIn)?;
    only_if(!login.closed_by_the_owner && now.time < login.open_until, Reason::NotLoggedIn)?;
    only_if(now.from_us, Reason::NotFromUs)?;
    only_if(now.allowed, Reason::NotAllowed)?;
    only_if(now.device.is_none_or(|it| it.kind == Kind::Lamp), Reason::NotALamp)?;
    Ok(login)
}

/// The device that is meant, if this writer may move it now.
fn which_device(now: Moment, number: u64, wish: Light) -> Result<Device, Reason>
{
    only_if(now.writer == now.highest_writer && now.time < now.writes_until, Reason::NotTheWriter)?;
    only_if(!now.maintenance, Reason::Maintenance)?;
    let device = now.device.ok_or(Reason::UnknownDevice)?;
    only_if(device.number == number, Reason::UnknownDevice)?;
    only_if(device.seen_since_the_start, Reason::NotSeen)?;
    only_if(!device.protects_itself, Reason::ProtectsItself)?;
    let can_do_it = match (wish, device.lowest) {
        (Light::At(wanted), Some(lowest)) => 0 < wanted && lowest <= wanted && wanted <= 10_000,
        (Light::At(_), None) => false,
        _ => true,
    };
    only_if(can_do_it, Reason::WrongBrightness)?;
    Ok(device)
}
