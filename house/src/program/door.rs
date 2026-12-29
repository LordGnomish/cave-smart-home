//! The door of the house: how many connections are open at the same time, and who has to leave for a new one.

use super::unbroken;
use std::collections::BTreeMap;
use std::net::{Shutdown, TcpStream};
use std::sync::{Condvar, Mutex};

/// Connections that are open at the same time, the open lines with them.
const PLACES: usize = 64;

#[derive(Default)]
pub struct Door {
    /// All open connections by their number, so the first one has waited longest. Before a connection has its whole head,
    /// and after it has its answer, there is a second handle here, to close it with.
    open: Mutex<BTreeMap<u64, Option<TcpStream>>>,
    something_moves: Condvar,
}

/// The place of one connection. It is free again when this is dropped.
pub struct Visit<'a> {
    door: &'a Door,
    number: u64,
}

impl Door {
    /// A place for one more connection. When all are taken, the one that has waited longest has to leave for it: without a
    /// whole head, or with its answer and only slow to close. When all of them are being answered, there is none.
    pub fn enter(&self, stream: &TcpStream) -> Option<Visit<'_>> {
        let handle = stream.try_clone().ok()?;
        let mut open = unbroken(self.open.lock());
        while open.len() >= PLACES {
            // It reads nothing more. If its head has come whole just now, it still gets its answer.
            let _ = open.values().flatten().next()?.shutdown(Shutdown::Read);
            open = unbroken(self.something_moves.wait(open));
        }
        let number = open.last_key_value().map_or(0, |(last, _)| last + 1);
        open.insert(number, Some(handle));
        Some(Visit { door: self, number })
    }
}

impl Visit<'_> {
    /// From now on nobody closes this connection for another one.
    pub fn has_its_head(&self) {
        unbroken(self.door.open.lock()).insert(self.number, None);
        self.door.something_moves.notify_one();
    }

    /// It only waits for its client to close, so it may be closed for another one again.
    pub fn has_its_answer(&self, stream: &TcpStream) {
        unbroken(self.door.open.lock()).insert(self.number, stream.try_clone().ok());
        self.door.something_moves.notify_one();
    }
}

impl Drop for Visit<'_> {
    fn drop(&mut self) {
        unbroken(self.door.open.lock()).remove(&self.number);
        self.door.something_moves.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn when_all_64_have_their_head_nobody_else_comes_in() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let connects = || TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let door = Door::default();
        let enters = || door.enter(&connects()).inspect(Visit::has_its_head);
        let mut visits: Vec<Visit> = (0..64).map(|_| enters().expect("a place")).collect();
        assert_eq!(door.open.lock().unwrap().values().flatten().count(), 0, "somebody could still be closed");
        assert!(enters().is_none(), "the 65th");
        visits.remove(9);
        assert!(enters().is_some(), "one has left");
    }
}
