//! The two clocks of the machine. No other file looks at a clock of the kernel, and no other file has unsafe code.

use house::heard::Moment;
use house::inside::Clocks;
use std::time::{SystemTime, UNIX_EPOCH};

/// Both clocks now. The machine shows a time only when its clock was set. The kernel knows that, or a test says it.
pub fn look(a_test_says_it_is_set: bool) -> Clocks {
    let is_set = a_test_says_it_is_set || kernel_says_it_is_set();
    Clocks { stopwatch: stopwatch(), machine: time().filter(|_| is_set) }
}

/// Milliseconds since 1970, whoever has set the clock.
pub fn time() -> Option<u64> {
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since_1970.as_millis()).ok()
}

/// Milliseconds since the machine has started. Nobody can set this clock, and it also counts while the machine sleeps.
pub fn stopwatch() -> Moment {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: the kernel writes into `time` and nowhere else. Every Linux since 2011 has this clock, so it never fails.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut time) };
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
