//! What only the kernel knows: the two clocks of the machine, and who is at the other end of a socket. No other file has
//! unsafe code.

use super::note::Note;
use super::{log, unbroken};
use house::heard::Moment;
use house::inside::Clocks;
use std::os::{fd::AsRawFd, unix::ffi::OsStrExt, unix::fs::MetadataExt, unix::net::UnixStream};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, io};

/// The clock of the machine. It counts when it was set once since the machine has started. The kernel takes its word back
/// after some hours without a time service, and a clock that was right does not become wrong by that.
pub struct Clock {
    was_set: AtomicBool,
    /// The place of a note for the next start of this program, until the note is left there.
    note: Mutex<Option<Note>>,
}

impl Clock {
    pub fn new(a_test_says_it_was_set: bool) -> Clock {
        // systemd names the folder of the unit here. What a test says is not true, so it gets into no note.
        let folder = env::var_os("RUNTIME_DIRECTORY").filter(|_| !a_test_says_it_was_set);
        let note = folder.and_then(|folder| Note::place(folder.as_ref()));
        let counts = note.as_ref().is_some_and(Note::counts);
        Clock { was_set: (a_test_says_it_was_set || counts).into(), note: Mutex::new(note.filter(|_| !counts)) }
    }

    /// Both clocks now. The machine shows a time only when its clock counts.
    pub fn look(&self) -> Clocks {
        let was_set = self.was_set.load(Relaxed) || kernel_says_it_is_set();
        self.was_set.fetch_or(was_set, Relaxed);
        Clocks { stopwatch: stopwatch(), machine: time().filter(|_| was_set) }
    }

    /// One thread does this once, and not under the lock, so a slow disk holds up nobody else.
    pub fn leaves_a_note(&self) {
        if self.was_set.load(Relaxed) {
            let note = unbroken(self.note.lock()).take();
            note.iter().for_each(Note::leaves);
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
    let state = unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut time) };
    let moment = in_milliseconds(time).filter(|_| state == 0);
    moment.unwrap_or_else(|| log::ends("clock: the kernel gives no stopwatch."))
}

/// The seconds have room for 136 years. No machine has run for longer than that, and none for less than nothing.
fn in_milliseconds(time: libc::timespec) -> Option<Moment> {
    let seconds = u32::try_from(time.tv_sec).ok()?;
    let part = u32::try_from(time.tv_nsec).ok().filter(|part| *part < 1_000_000_000)?;
    Some(u64::from(seconds) * 1_000 + u64::from(part / 1_000_000))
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

/// 32 bytes that nobody can guess. A kernel that gives none is broken, so then the program ends.
pub fn chance() -> [u8; 32] {
    let mut bytes = [0; 32];
    // SAFETY: the kernel writes at most 32 bytes into `bytes`. For so few it gives all of them or none.
    let count = unsafe { libc::getrandom(bytes.as_mut_ptr().cast(), bytes.len(), 0) };
    if count == 32 { bytes } else { log::ends("chance: the kernel gives none.") }
}

/// The user of this program.
pub fn our_user() -> io::Result<u32> {
    fs::metadata("/proc/self").map(|about| about.uid())
}

/// Whether our own user is at the other end.
pub fn is_ours(stream: &UnixStream) -> bool {
    user_behind(stream).is_some_and(|user| our_user().is_ok_and(|ours| ours == user))
}

/// The numbers with which the kernel says that it does not know a user.
const UNKNOWN: [u32; 2] = [65534, u32::MAX];

/// The number of the user who has opened the other end. Nobody but root can take the number of somebody else.
pub fn user_behind(stream: &UnixStream) -> Option<u32> {
    let mut who = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut size = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the kernel writes no more than `size` bytes into `who`, and into `size` how many they were.
    let state = unsafe {
        libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut who).cast(), &mut size)
    };
    counted(state, size, who.uid)
}

/// An answer of the kernel counts only when it has the size of a whole `ucred`, and a user that it does not know gets in never.
fn counted(state: i32, size: libc::socklen_t, user: u32) -> Option<u32> {
    (state == 0 && size == size_of::<libc::ucred>() as libc::socklen_t && !UNKNOWN.contains(&user)).then_some(user)
}

/// What a connect without waiting found at a socket.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Found {
    /// The connection was taken at once.
    Answered,
    /// The queue of the socket is full, so somebody is there.
    Full,
    /// Nobody answers there.
    Refused,
}

/// Connects to the socket at `way` without waiting, and says what it found. A queue that is full means that somebody is
/// there, so the connect says so at once instead of waiting for ever.
pub fn looks_at(way: &Path) -> io::Result<Found> {
    let bytes = way.as_os_str().as_bytes();
    // The kernel takes no longer way to a socket.
    if bytes.len() > 107 {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    // SAFETY: the kernel gives a new file number, or -1, and writes nothing.
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: every bit of a `sockaddr_un` may be zero.
    let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    address.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (to, from) in address.sun_path.iter_mut().zip(bytes) {
        *to = *from as libc::c_char;
    }
    let length = (std::mem::offset_of!(libc::sockaddr_un, sun_path) + bytes.len() + 1) as libc::socklen_t;
    // SAFETY: `address` is a whole `sockaddr_un` with the way in its `sun_path`, and the kernel reads `length` bytes of it.
    let state = unsafe { libc::connect(fd, (&raw const address).cast(), length) };
    let error = io::Error::last_os_error();
    // SAFETY: the file number is ours and open, and it is closed exactly once here.
    unsafe { libc::close(fd) };
    if state == 0 {
        return Ok(Found::Answered);
    }
    match error.raw_os_error() {
        // The queue of the socket is full, and that means that somebody is there.
        Some(libc::EAGAIN) | Some(libc::EINPROGRESS) => Ok(Found::Full),
        Some(libc::ECONNREFUSED) => Ok(Found::Refused),
        _ => Err(error),
    }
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
    fn a_stopwatch_says_only_what_can_be_true() {
        let says = |tv_sec, tv_nsec| in_milliseconds(libc::timespec { tv_sec, tv_nsec });
        assert_eq!([says(0, 0), says(7, 999_999_999)], [Some(0), Some(7_999)]);
        assert_eq!(says(u32::MAX.into(), 0), Some(4_294_967_295_000));
        let wrong = [(-1, 0), (0, -1), (0, 1_000_000_000), (1 << 32, 0), (i64::MAX, 0), (i64::MIN, 0), (0, i64::MAX)];
        assert_eq!(wrong.map(|(seconds, part)| says(seconds, part)), [None; 7]);
    }

    #[test]
    fn chance_is_another_one_each_time() {
        let all: std::collections::HashSet<[u8; 32]> = (0..100).map(|_| chance()).collect();
        assert_eq!(all.len(), 100);
    }

    #[test]
    fn the_stopwatch_counts_milliseconds() {
        let start = stopwatch();
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!((50..5_000).contains(&(stopwatch() - start)));
    }

    #[test]
    fn a_user_is_known_or_he_is_nobody_and_the_answer_must_be_a_whole_ucred() {
        let whole = size_of::<libc::ucred>() as libc::socklen_t;
        let cases = [
            (0, whole, 1, Some(1)),
            (0, whole, 0, Some(0)),
            (0, whole, 65533, Some(65533)),
            (0, whole, 4_294_967_294, Some(4_294_967_294)),
            (0, whole, 65534, None),
            (0, whole, u32::MAX, None),
            (0, whole - 1, 1, None),
            (-1, whole, 1, None),
        ];
        for (state, size, user, wanted) in cases {
            assert_eq!(counted(state, size, user), wanted, "{state} {size} {user}");
        }
    }
}
