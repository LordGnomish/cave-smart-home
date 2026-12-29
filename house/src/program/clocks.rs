//! The two clocks of the machine. No other file looks at a clock of the kernel, and no other file has unsafe code.

use super::log;
use house::heard::Moment;
use house::inside::Clocks;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs::File, path::PathBuf};

/// The clock of the machine. It counts when it was set once since the machine has started. The kernel takes its word back
/// after some hours without a time service, and a clock that was right does not become wrong by that.
pub struct Clock {
    was_set: AtomicBool,
    /// An empty file that says the same to the next start of this program.
    note: Option<PathBuf>,
    has_note: AtomicBool,
}

impl Clock {
    pub fn new(a_test_says_it_was_set: bool) -> Clock {
        // systemd names the folder of the unit here. It is empty after each start of the machine.
        let folder = env::var_os("RUNTIME_DIRECTORY").map(PathBuf::from).filter(|folder| folder.is_absolute());
        let note = folder.map(|folder| folder.join("clock-was-set"));
        let was_set = a_test_says_it_was_set || note.as_ref().is_some_and(|note| note.exists());
        Clock { was_set: was_set.into(), note, has_note: false.into() }
    }

    /// Both clocks now. The machine shows a time only when its clock counts.
    pub fn look(&self) -> Clocks {
        let was_set = self.was_set.load(Relaxed) || kernel_says_it_is_set();
        self.was_set.fetch_or(was_set, Relaxed);
        Clocks { stopwatch: stopwatch(), machine: time().filter(|_| was_set) }
    }

    /// One thread does this once, and not under the lock, so a slow disk holds up nobody else.
    pub fn leaves_a_note(&self) {
        if self.was_set.load(Relaxed) && !self.has_note.swap(true, Relaxed) {
            self.note.iter().for_each(|note| drop(File::options().write(true).create_new(true).mode(0o600).open(note)));
        }
    }
}

/// Milliseconds since 1970, whoever has set the clock.
pub fn time() -> Option<u64> {
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since_1970.as_millis()).ok()
}

/// Milliseconds since the machine has started. Nobody can set this clock, and it also counts while the machine sleeps.
/// Without it nothing would ever be old, so then the program ends. A filter for system calls can take it away.
pub fn stopwatch() -> Moment {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: the kernel writes into `time` and nowhere else.
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut time) } != 0 {
        log::ends("clock: the kernel gives no stopwatch.");
    }
    time.tv_sec as u64 * 1_000 + time.tv_nsec as u64 / 1_000_000
}

fn kernel_says_it_is_set() -> bool {
    // SAFETY: it holds nothing but numbers, and each of them may be zero.
    let mut about: libc::timex = unsafe { std::mem::zeroed() };
    // SAFETY: the kernel writes into `about` and nowhere else. No bit of `modes` is set, so it changes no clock.
    let state = unsafe { libc::adjtimex(&mut about) };
    is_set(state, about.status)
}

/// A state below zero is a kernel that has not answered.
fn is_set(state: i32, status: i32) -> bool {
    state >= 0 && state != libc::TIME_ERROR && status & libc::STA_UNSYNC == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use libc::{STA_PLL, STA_UNSYNC, TIME_ERROR, TIME_INS, TIME_OK};

    #[test]
    fn only_a_kernel_that_is_sure_says_that_the_clock_is_set() {
        let sure = [(TIME_OK, 0), (TIME_OK, STA_PLL), (TIME_INS, STA_PLL)];
        let unsure = [(-1, 0), (TIME_ERROR, 0), (TIME_OK, STA_UNSYNC), (TIME_OK, STA_PLL | STA_UNSYNC)];
        assert_eq!(sure.map(|(state, status)| is_set(state, status)), [true; 3]);
        assert_eq!(unsure.map(|(state, status)| is_set(state, status)), [false; 4]);
    }

    #[test]
    fn the_stopwatch_counts_milliseconds() {
        let start = stopwatch();
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!((50..5_000).contains(&(stopwatch() - start)));
    }
}
