//! Asks one Hue bridge again and again what its lamps say, and tells it to the house.
//! The manual is `docs/hue-reader.md`.

#![deny(unsafe_code)]
// Nothing outside of the tests may stop the program, and `eprintln!` would do so when nobody takes
// its words.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
#![cfg_attr(not(test), deny(clippy::indexing_slicing, clippy::print_stderr))]

mod program;

use hue_reader::{Bridge, things::Things};
use program::{Reader, kernel, log, log::Log};
use std::io::{self, Read};
use std::{convert::Infallible, env, ffi::OsString, fs::File};
use std::{os::unix::fs::OpenOptionsExt, path::Path};

#[cfg(not(any(test, panic = "abort")))]
compile_error!("a thread that panics has to end the whole program, see Cargo.toml");

const USAGE: &str = "Say: hue-reader run BRIDGE THINGS SOCKET --house-user NUMBER.";

fn main() {
    let Err(sentence) = run(env::args_os().skip(1).collect());
    log::end(&sentence)
}

fn run(mut words: Vec<OsString>) -> Result<Infallible, String> {
    // Only a program that was built for its tests knows this word.
    let is_short =
        cfg!(debug_assertions) && words.pop_if(|it| it == "ten-minutes-are-four-seconds").is_some();
    let ten_minutes = if is_short { 4_000 } else { 600_000 };
    let (bridge, things, socket, house_user) = read_words(&words).ok_or(USAGE)?;
    kernel::stopwatch(); // Without one the program ends here, before it has opened anything.
    let bridge = Bridge::from_folder(bridge).map_err(|refusal| format!("bridge: {refusal:?}."))?;
    let things = read_things(things).map_err(|sentence| format!("{sentence}."))?;
    let log = Log::open(ten_minutes).map_err(|error| format!("log: {}.", error.kind()))?;
    log.say(format!("The reader has started. Its list has {things:?} things."));
    let socket = socket.to_owned();
    Reader { bridge, things, socket, house_user, log, ten_minutes, not_before: 0 }.run()
}

/// The folder of the bridge, the list, the socket and the user of the house.
fn read_words(words: &[OsString]) -> Option<(&Path, &Path, &Path, u32)> {
    let [command, bridge, things, socket, name, number] = words else { return None };
    let house_user = number.to_str()?.parse().ok()?;
    let is_right = command == "run" && name == "--house-user";
    is_right.then_some((bridge.as_ref(), things.as_ref(), socket.as_ref(), house_user))
}

fn read_things(file: &Path) -> Result<Things, String> {
    let refused = |error: io::Error| format!("things: {}", error.kind());
    // Without O_NONBLOCK, a pipe would hold the start until somebody writes into it.
    let file = File::options().read(true).custom_flags(libc::O_NONBLOCK).open(file);
    let file = file.map_err(refused)?;
    if !file.metadata().map_err(refused)?.is_file() {
        return Err("things: it is no ordinary file".to_owned());
    }
    // The list may have 65536 bytes. One more is enough to see that it is too long.
    Things::read(&io::read_to_string(file.take(65_537)).map_err(refused)?)
}
