//! The house that answers. `house run SETTINGS` is the program, and `house is-well SETTINGS` says whether it is well. The other
//! commands are for the owner at the machine itself.

#![deny(unsafe_code)]
// Nothing outside of the tests may stop the program, and `eprintln!` would do so when nobody takes its words.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::print_stderr))]

mod program;

use house::book_2::Book;
use house::door::Door;
use house::forms::mark;
use house::home::Home;
use house::inside::Inside;
use house::invented;
use house::settings::{self, Real, Settings, Which};
use program::kernel::{self, Clock};
use program::machine::{self, Machine};
use program::readers::Readers;
use program::{House, commands, log, reads};
use std::ffi::{OsStr, OsString};
use std::net::{Ipv4Addr, TcpListener};
use std::{env, panic};

#[cfg(not(any(test, panic = "abort")))]
compile_error!("a thread that stops in the middle has to end the whole program, see Cargo.toml");

const USAGE: &str = "Say: house run SETTINGS. At the machine itself also: house is-well SETTINGS, house first SETTINGS, \
    house owner-again SETTINGS, house the-clock-is-right SETTINGS, or house book-from-backup SETTINGS FILE.";

fn main() {
    // A thread that stops in the middle ends the program in the same way. It says where that was, and never a value.
    panic::set_hook(Box::new(|about| {
        log::ends(&format!("stopped: {}.", about.location().unwrap_or(panic::Location::caller())))
    }));
    if let Err(sentence) = does(env::args_os().skip(1).collect()) {
        log::ends(&sentence);
    }
}

fn does(mut arguments: Vec<OsString>) -> Result<(), String> {
    // Only a program that was built for its tests knows this word.
    let clock = Clock::new(cfg!(debug_assertions) && arguments.pop_if(|word| word == "clock-is-set").is_some());
    let words: Vec<_> = arguments.iter().map(|word| word.to_string_lossy()).collect();
    match (words.first().map(AsRef::as_ref), &arguments[..]) {
        (Some("run"), [_, settings]) => runs(settings, clock),
        (Some("is-well"), [_, settings]) => {
            let settings = settings.clone();
            machine::in_time(move || commands::is_well(&reads_the_settings(&settings)?))
        }
        (Some("first"), [_, settings]) => commands::first(&reads_the_settings(settings)?, &clock),
        (Some("owner-again"), [_, settings]) => commands::owner_again(&reads_the_settings(settings)?),
        (Some("the-clock-is-right"), [_, settings]) => {
            commands::the_clock_is_right(&reads_the_settings(settings)?, &clock)
        }
        (Some("book-from-backup"), [_, settings, file]) => {
            commands::book_from_backup(&reads_the_settings(settings)?, file, &clock)
        }
        _ => Err(USAGE.to_owned()),
    }
}

/// There is no orderly end. Whoever wants this program to end kills it, and may do so at every moment.
fn runs(settings: &OsStr, clock: Clock) -> Result<(), String> {
    // Without a stopwatch the program ends here, before it has opened anything.
    kernel::stopwatch();
    let text = reads("settings", settings, settings::MOST_BYTES)?;
    let settings = Settings::read(&text)?;
    let (mut files, written) = commands::opens_the_book(&settings)?;
    let home = match settings.home() {
        Which::Invented => Home::read(invented::HOME)?,
        Which::Real(real) => reads_the_home(real)?,
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, settings.port()))
        .map_err(|error| format!("port: {}.", error.kind()))?;
    let readers = match settings.home() {
        Which::Invented => None,
        Which::Real(real) => Some(Readers::open(real, &home).map_err(|error| format!("socket: {}.", error.kind()))?),
    };
    let machine = Machine::open(settings.machine()).map_err(|error| format!("machine: {}.", error.kind()))?;
    let address = settings.address();
    let door = Door::new(address, Box::new(kernel::chance)).map_err(|why| format!("address: {why:?}."))?;
    let keep = Box::new(move |text: &str| files.keeps(text));
    let mut inside = Inside::new(address.clone(), home, Book::new(written), door, keep);
    inside.watches(&readers.as_ref().map(Readers::users).unwrap_or_default());
    // After a no the house stays, as after every later one, and tries again.
    inside.keep_book();
    let house = House::new(inside, address.clone(), clock).map_err(|error| format!("start: {}.", error.kind()))?;
    // Of the very text that was read. By the time somebody asks, another one can lie on the disk.
    let their_mark = Some(mark(&text));
    let Err(error) = house.listens_at_the_machine(machine, their_mark).and_then(|()| house.opens(&listener, readers));
    Err(format!("start: {}.", error.kind()))
}

fn reads_the_settings(file: &OsStr) -> Result<Settings, String> {
    Settings::read(&reads("settings", file, settings::MOST_BYTES)?)
}

/// Each thing that a reader speaks about has to be in the home.
fn reads_the_home(real: &Real) -> Result<Home, String> {
    // The most that `Home` reads.
    let text = reads("home", real.file.as_os_str(), 262_144)?;
    let home = Home::read(&text).map_err(|sentence| format!("home: {sentence}"))?;
    match real.readers.iter().position(|reader| reader.things.iter().any(|thing| home.thing(thing).is_none())) {
        Some(place) => Err(format!("readers[{place}]: one of its things is not in the home.")),
        None => Ok(home),
    }
}
