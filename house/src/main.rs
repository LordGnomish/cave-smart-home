//! The house that answers. `house run SETTINGS` is the program, and `house the-clock-is-right SETTINGS` is for the owner
//! at the machine itself, while the program does not run.

#![deny(unsafe_code)]
// Nothing outside of the tests may stop the program, and `eprintln!` would do so when nobody takes its words.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::print_stderr))]

mod program;

use house::book::Book;
use house::home::Home;
use house::inside::Inside;
use house::invented;
use house::keep::Keeper;
use house::settings::{Settings, Which};
use program::clocks::{self, Clock};
use program::{House, log, owner};
use std::ffi::{OsStr, OsString};
use std::io::{self, Read};
use std::net::{Ipv4Addr, TcpListener};
use std::os::unix::fs::OpenOptionsExt;
use std::{env, fs::File, panic};

#[cfg(not(any(test, panic = "abort")))]
compile_error!("a thread that stops in the middle has to end the whole program, see Cargo.toml");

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
    match &arguments[..] {
        [command, settings] if command == "run" => runs(settings, clock),
        [command, settings] if command == "the-clock-is-right" => {
            let (keeper, book) = opens_the_book(&reads_the_settings(settings)?)?;
            owner::says_that_the_clock_is_right(keeper, book, &clock)
        }
        _ => Err("Say: house run SETTINGS, or house the-clock-is-right SETTINGS.".to_owned()),
    }
}

/// There is no orderly end. Whoever wants this program to end kills it, and may do so at every moment.
fn runs(settings: &OsStr, clock: Clock) -> Result<(), String> {
    // Without a stopwatch the program ends here, before it has opened anything.
    clocks::stopwatch();
    let settings = reads_the_settings(settings)?;
    let (mut keeper, book) = opens_the_book(&settings)?;
    let home = match settings.home() {
        Which::Invented => Home::read(invented::HOME)?,
    };
    let keep = Box::new(move |text: &str| keeper.keep(text).is_ok());
    let inside = Inside::new(settings.address().clone(), home, book, keep);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, settings.port()))
        .map_err(|error| format!("port: {}.", error.kind()))?;
    let Err(error) = House::new(inside, clock).and_then(|house| house.opens(&listener));
    Err(format!("start: {}.", error.kind()))
}

fn reads_the_settings(file: &OsStr) -> Result<Settings, String> {
    let refused = |error: io::Error| format!("settings: {}.", error.kind());
    // Without O_NONBLOCK, a pipe would hold the start until somebody writes into it.
    let file = File::options().read(true).custom_flags(libc::O_NONBLOCK).open(file).map_err(refused)?;
    if !file.metadata().map_err(refused)?.is_file() {
        return Err("settings: it is no ordinary file.".to_owned());
    }
    // The settings may have 8192 bytes. One more is enough to see that they are too long.
    Settings::read(&io::read_to_string(file.take(8_193)).map_err(refused)?)
}

fn opens_the_book(settings: &Settings) -> Result<(Keeper, Book), String> {
    let (keeper, text) = Keeper::open(settings.book()).map_err(|no| format!("book: {no}"))?;
    let book = Book::read(&text).map_err(|sentence| format!("book: {sentence}."))?;
    Ok((keeper, book))
}
