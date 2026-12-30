//! Two questions to the kernel: what its stopwatch shows, and who listens at the other end of a
//! socket. No other file has unsafe code.

use super::log;
use std::os::{fd::AsRawFd, unix::net::UnixStream};

/// Milliseconds since the machine has started. The house uses the same clock. Nobody can set it,
/// and it also counts while the machine sleeps. Without it nothing would ever be old, so then the
/// program ends. A filter for system calls can take it away.
pub fn stopwatch() -> u64 {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: the kernel writes into `time` and nowhere else.
    let state = unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut time) };
    let now = (state == 0).then(|| milliseconds(&time)).flatten();
    now.unwrap_or_else(|| log::end("clock: the kernel gives no stopwatch."))
}

/// Nothing if this cannot be a time, or if it is more than the house takes: 2 to the power of 53.
fn milliseconds(time: &libc::timespec) -> Option<u64> {
    let seconds = u64::try_from(time.tv_sec).ok().filter(|it| *it < 9_007_199_254_740)?;
    let nanoseconds = u64::try_from(time.tv_nsec).ok().filter(|it| *it < 1_000_000_000)?;
    Some(seconds * 1_000 + nanoseconds / 1_000_000)
}

/// The number of the user who listens at the other end.
pub fn user_behind(stream: &UnixStream) -> Option<u32> {
    let mut about = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut size = size_of::<libc::ucred>() as libc::socklen_t;
    let (socket, option) = (stream.as_raw_fd(), libc::SO_PEERCRED);
    // SAFETY: the kernel writes at most `size` bytes into `about`, which has that size, and then
    // the real size into `size`. It keeps neither of them.
    let answer = unsafe {
        libc::getsockopt(socket, libc::SOL_SOCKET, option, (&raw mut about).cast(), &mut size)
    };
    (answer == 0).then_some(about.uid)
}

#[cfg(test)]
mod tests {
    use super::milliseconds;

    #[test]
    fn a_time_below_zero_or_too_large_is_no_time() {
        let of = |(tv_sec, tv_nsec)| milliseconds(&libc::timespec { tv_sec, tv_nsec });
        let good = [(0, 0), (5, 999_999_999), (9_007_199_254_739, 0)];
        assert_eq!(good.map(of), [Some(0), Some(5_999), Some(9_007_199_254_739_000)]);
        let seconds = [(-1, 0), (9_007_199_254_740, 0), (i64::MAX, 0)];
        let nanoseconds = [(0, -1), (0, 1_000_000_000), (0, i64::MAX)];
        assert_eq!([seconds, nanoseconds].map(|bad| bad.map(of)), [[None; 3]; 2]);
    }
}
