//! The stopwatch, the user behind a socket, and the connection to the house. No other file has
//! unsafe code.

use super::log;
use std::io::{Error, ErrorKind};
use std::os::{
    fd::{AsRawFd, FromRawFd},
    unix::{ffi::OsStrExt, net::UnixStream},
};
use std::path::Path;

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

/// Connects without waiting, even when the queue of the socket is full. The result waits again.
pub fn connect(path: &Path) -> Result<UnixStream, Error> {
    let (address, length) = socket_address(path)?;
    let flags = libc::SOCK_STREAM | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC;
    // SAFETY: there are no pointers; this returns a new descriptor or -1.
    let socket = unsafe { libc::socket(libc::AF_UNIX, flags, 0) };
    if socket < 0 {
        return Err(Error::last_os_error());
    }
    // SAFETY: `socket` is a valid new descriptor, and only this stream closes it.
    let stream = unsafe { UnixStream::from_raw_fd(socket) };
    // SAFETY: the descriptor is valid, and `address` has `length` initialized bytes. Both borrow
    // only last for this call.
    let state = unsafe { libc::connect(socket, (&raw const address).cast(), length) };
    if state != 0 {
        return Err(Error::last_os_error());
    }
    stream.set_nonblocking(false)?;
    Ok(stream)
}

fn socket_address(path: &Path) -> Result<(libc::sockaddr_un, libc::socklen_t), Error> {
    let bytes = path.as_os_str().as_bytes();
    let mut address =
        libc::sockaddr_un { sun_family: libc::AF_UNIX as libc::sa_family_t, sun_path: [0; 108] };
    let invalid = || Error::new(ErrorKind::InvalidInput, "the socket path is invalid");
    if bytes.is_empty() || bytes.contains(&0) || bytes.len() >= address.sun_path.len() {
        return Err(invalid());
    }
    for (to, from) in address.sun_path.iter_mut().zip(bytes) {
        *to = *from as libc::c_char;
    }
    let length = size_of::<libc::sa_family_t>() + bytes.len() + 1;
    let length = libc::socklen_t::try_from(length).map_err(|_| invalid())?;
    Ok((address, length))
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
    let whole = size == size_of::<libc::ucred>() as libc::socklen_t;
    (answer == 0 && whole).then_some(about.uid)
}

#[cfg(test)]
mod tests {
    use super::{connect, milliseconds, socket_address};
    use std::io::{Error, ErrorKind};
    use std::os::{fd::FromRawFd, unix::net::UnixListener};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};
    use std::{env, fs, process};

    fn socket_path() -> PathBuf {
        env::temp_dir().join(format!("hue-reader-kernel-{}", process::id()))
    }

    fn listen(path: &Path) -> UnixListener {
        let (address, length) = socket_address(path).unwrap();
        let flags = libc::SOCK_STREAM | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC;
        // SAFETY: there are no pointers; this returns a new descriptor or -1.
        let socket = unsafe { libc::socket(libc::AF_UNIX, flags, 0) };
        assert!(socket >= 0, "{}", Error::last_os_error());
        // SAFETY: `socket` is a valid new descriptor, and only this listener closes it.
        let listener = unsafe { UnixListener::from_raw_fd(socket) };
        // SAFETY: the descriptor is valid, and `address` has `length` initialized bytes.
        let state = unsafe { libc::bind(socket, (&raw const address).cast(), length) };
        assert_eq!(state, 0, "{}", Error::last_os_error());
        // SAFETY: the listener owns a valid socket descriptor.
        let state = unsafe { libc::listen(socket, 0) };
        assert_eq!(state, 0, "{}", Error::last_os_error());
        listener
    }

    #[test]
    fn a_full_queue_refuses_a_connection_at_once() {
        let path = socket_path();
        let _ = fs::remove_file(&path);
        let listener = listen(&path);
        let mut connections = Vec::new();
        let start = Instant::now();
        let error = loop {
            match connect(&path) {
                Ok(stream) => {
                    connections.push(stream);
                    assert!(connections.len() < 16, "the queue did not fill");
                }
                Err(error) => break error,
            }
        };
        drop(connections);
        drop(listener);
        fs::remove_file(path).unwrap();
        assert_eq!(error.kind(), ErrorKind::WouldBlock);
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_path_that_does_not_fit_is_invalid_input() {
        let path = PathBuf::from("x".repeat(108));
        assert_eq!(connect(&path).unwrap_err().kind(), ErrorKind::InvalidInput);
    }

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
