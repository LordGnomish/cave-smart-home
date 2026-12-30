//! The log, for the journal of the machine. No address, no number of a bridge, no key, no name and
//! no id gets into it.

use super::kernel;
use std::io::{self, Write};
use std::sync::mpsc::{self, SyncSender};
use std::{collections::HashMap, panic, process, thread, time::Duration};

pub struct Log {
    queue: SyncSender<String>,
    /// When each kind of trouble has last got a line.
    told: HashMap<String, u64>,
    /// Between two lines about the same kind of trouble.
    pause: u64,
}

impl Log {
    /// The lines are written by a thread of their own, so nobody waits for whoever takes them.
    pub fn open(pause: u64) -> io::Result<Log> {
        let (queue, lines) = mpsc::sync_channel(4);
        thread::Builder::new().spawn(move || lines.iter().for_each(|line: String| write(&line)))?;
        end_with_a_panic(queue.clone());
        Ok(Log { queue, told: HashMap::new(), pause })
    }

    /// A line that finds no room is lost.
    pub fn say(&self, line: String) {
        let _ = self.queue.try_send(line);
    }

    /// Says it only if this kind of trouble has had no line for ten minutes. With another number
    /// at its end, a line is still of the same kind.
    pub fn trouble(&mut self, line: &str) {
        let kind = line.trim_end_matches(|sign: char| !sign.is_alphabetic());
        let now = kernel::stopwatch();
        if self.told.get(kind).is_none_or(|last| now - last >= self.pause) {
            self.told.insert(kind.to_owned(), now);
            self.say(line.to_owned());
        }
    }
}

/// It waits until somebody takes the line.
fn write(line: &str) {
    let _ = io::stderr().write_all(format!("{line}\n").as_bytes());
}

/// The one sentence of a program that ends with a 1. Somebody can hold up the write for ever, so a
/// thread of its own does it, and nobody waits longer than a second for it. When the machine gives
/// no thread, the sentence is lost.
pub fn end(sentence: &str) -> ! {
    let (tell, is_done) = mpsc::channel();
    let line = sentence.to_owned();
    if thread::Builder::new().spawn(move || (write(&line), tell.send(()))).is_ok() {
        let _ = is_done.recv_timeout(Duration::from_millis(900));
    }
    process::exit(1)
}

/// The words of a panic can have a name in them, so the log gets only its place. Without this, a
/// panic would also wait until somebody takes the log, and the program would not end.
fn end_with_a_panic(log: SyncSender<String>) {
    panic::set_hook(Box::new(move |about| {
        let place = about.location().map(|it| format!("{}, line {}", it.file(), it.line()));
        let _ = log.try_send(format!("A mistake in {}.", place.unwrap_or_default()));
        thread::sleep(Duration::from_millis(100)); // The thread of the log needs a moment.
        process::abort();
    }));
}

#[cfg(test)]
mod tests {
    use super::Log;
    use std::{env, os::unix::process::ExitStatusExt, process::Command};

    /// This runs itself once more, and there it panics.
    #[test]
    fn a_panic_ends_everything_and_says_only_its_place() {
        if env::args().any(|word| word == "now-it-panics") {
            let _log = Log::open(0).unwrap();
            panic!("a name");
        }
        let own = "program::log::tests::a_panic_ends_everything_and_says_only_its_place";
        let mut program = Command::new(env::current_exe().unwrap());
        let ended =
            program.args(["--exact", own, "now-it-panics", "--nocapture"]).output().unwrap();
        let said = String::from_utf8(ended.stderr).unwrap();
        assert_eq!((ended.status.signal(), said.lines().count()), (Some(6), 1), "{said}");
        assert!(said.starts_with("A mistake in src/program/log.rs, line "), "{said}");
    }
}
