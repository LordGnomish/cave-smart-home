//! The program around the parts. It carries bytes and decides nothing: each question is one step of [`Inside`].

pub mod commands;
mod door;
#[allow(unsafe_code)] // Four questions to the kernel. Everywhere else it is refused.
pub mod kernel;
pub mod log;
pub mod machine;
mod note;
pub mod readers;

use door::{Door, Visit};
use house::door::{Cookie, Knock};
use house::heard::Moment;
use house::inside::{Clocks, Inside, Said};
use house::invented::{self, Invented};
use house::line::Next;
use house::question::{self, Address, Head, Knocking};
use house::told::Word;
use house::well::Watched;
use house::wire::{self, Kind, Pieces, Trouble};
use kernel::Clock;
use log::Log;
use readers::Readers;
use std::convert::Infallible;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::fs::OpenOptionsExt;
use std::sync::{Condvar, LockResult, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// For a whole question to come in, and for an answer or a word to get through.
const PATIENCE: Duration = Duration::from_secs(10);
/// A quiet line looks at least this often whether its client is still there.
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// What the threads of the program share. It lives as long as the program.
pub struct House {
    inside: Mutex<Inside>,
    address: Address,
    /// All open lines wait here. They wake up when there may be a word for one of them, or an end.
    news: Condvar,
    clock: Clock,
    log: Log,
    door: Door,
}

impl House {
    pub fn new(inside: Inside, address: Address, clock: Clock) -> io::Result<&'static House> {
        let (log, door) = (Log::opens(io::stderr())?, Door::default());
        Ok(Box::leak(Box::new(House { inside: Mutex::new(inside), address, news: Condvar::new(), clock, log, door })))
    }

    /// From here on the house answers. It comes back only when the machine gives no thread for the start. Without readers
    /// its home is the invented one.
    pub fn opens(&'static self, listener: &TcpListener, readers: Option<Readers>) -> io::Result<Infallible> {
        thread::Builder::new().spawn(|| self.keeps_the_book(Duration::from_secs(60)))?;
        let (home, without) = readers.as_ref().map_or(("invented", 0), |readers| ("in a file", readers.things_without));
        match readers {
            None => drop(thread::Builder::new().spawn(|| self.hears_the_invented_home())?),
            Some(readers) => self.hears(readers)?,
        }
        self.log.say(&format!("The house answers on port {}. Its home is {home}.", listener.local_addr()?.port()));
        if without > 0 {
            self.log.say(&format!("Things of the home without a reader: {without}."));
        }
        loop {
            let Ok((stream, _)) = listener.accept() else {
                // The machine has no file left, for example. Then it has none in the next moment either.
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            // A connection that finds no place, or no thread, is closed at once.
            if let Some(visit) = self.door.enter(&stream) {
                let _ = thread::Builder::new().spawn(move || self.answers(&visit, stream));
            }
        }
    }

    /// One connection from its first byte to its end.
    fn answers(&self, visit: &Visit<'_>, mut stream: TcpStream) {
        let until = Instant::now() + PATIENCE;
        let bytes = match wire::read_head(&mut stream, until) {
            Ok(bytes) => bytes,
            Err(Trouble::TooLong) => Vec::new(), // It is as wrong as an empty one.
            Err(Trouble::TooLate | Trouble::Gone) => return,
        };
        let (head, begun) = wire::cut(&bytes);
        let pieces = Pieces::of(head);
        let head = pieces.as_ref().map(Pieces::head);
        let knocking = head.as_ref().and_then(|head| Some((head, question::knocking(head, &self.address)?)));
        if let Some((head, knocking)) = knocking {
            // While the body is on its way, the connection can be closed for a new one, as with a head that comes slowly.
            let Some(body) = body_of(head, begun, &mut stream, until) else { return };
            visit.has_its_head();
            sends(&mut stream, &self.knocks(&knocking, &body));
        } else {
            visit.has_its_head();
            // A question about the home brings nothing behind its head.
            self.says(head.filter(|_| begun.is_empty()).as_ref(), &mut stream);
        }
        visit.has_its_answer(&stream);
        closes(stream);
    }

    /// One question at the door, and all bytes of its answer.
    fn knocks(&self, knocking: &Knocking, body: &[u8]) -> Vec<u8> {
        let Knocking { name, address, session, from_us } = knocking;
        let knock = Knock { name, body, address, session: session.as_deref(), from_us: *from_us };
        let reply = self.step(|inside, clocks| inside.knocks(knock, clocks));
        // A session may have ended here, and its lines have to end with it.
        self.news.notify_all();
        if let Some(sentence) = reply.why.and_then(log::about_a_no) {
            self.log.tell(sentence, kernel::stopwatch());
        }
        let kind = if reply.status == 200 { Kind::Json } else { Kind::Nothing };
        let cookie = match &reply.cookie {
            Cookie::Stays => wire::Cookie::Stays,
            Cookie::Is(word) => wire::Cookie::Is(word),
            Cookie::Goes => wire::Cookie::Goes,
        };
        wire::answer_with(reply.status, kind, reply.body.as_bytes(), cookie)
    }

    /// One question about the home, and its answer or its line. Without a right head it is a wrong question.
    fn says(&self, head: Option<&Head<'_>>, stream: &mut TcpStream) {
        let said = match head {
            Some(head) => self.step(|inside, clocks| inside.asked(head, clocks)),
            None => Said::Whole { status: 400, kind: Kind::Nothing, body: Vec::new() },
        };
        match said {
            Said::Line(number) => self.stays_on_the_line(number, stream),
            Said::Whole { status, kind, body } => {
                if status == 401 {
                    // A session may have ended here, and its lines have to end with it.
                    self.news.notify_all();
                }
                sends(stream, &wire::answer(status, kind, &body));
            }
        }
    }

    fn stays_on_the_line(&self, number: u64, stream: &mut TcpStream) {
        let _open = OpenLine { house: self, number };
        let mut goes_on = self.ties(number, stream).is_ok() && sends(stream, &wire::answer(200, Kind::Line, b""));
        while goes_on {
            goes_on = match self.next_word(number) {
                // A client that has said something hears no word after it, also when one is due already.
                Next::Say(word) => wire::is_quiet(stream) && sends(stream, word.as_bytes()),
                Next::WaitUntil(_) => wire::is_quiet(stream),
                Next::End => false,
            };
        }
    }

    /// From here on the line may speak. Its connection ends in the same step in which the house ends the line.
    fn ties(&self, number: u64, stream: &TcpStream) -> io::Result<()> {
        let connection = Ends(stream.try_clone()?);
        unbroken(self.inside.lock()).ties(number, Box::new(connection));
        Ok(())
    }

    /// What comes on a line. When no word is due it waits here for a while, and then the line has to ask again.
    fn next_word(&self, number: u64) -> Next {
        let mut inside = unbroken(self.inside.lock());
        let clocks = self.clock.look();
        let next = inside.word(number, clocks);
        if let Next::WaitUntil(moment) = next {
            let pause = Duration::from_millis(moment.saturating_sub(clocks.stopwatch)).min(LOOK_EVERY);
            // This lets go of the lock and waits in one, so no news can slip through in between.
            drop(self.news.wait_timeout(inside, pause));
        }
        next
    }

    fn hears_the_invented_home(&self) {
        let mut home = Invented::new(kernel::time().unwrap_or_default(), kernel::stopwatch());
        loop {
            thread::sleep(Duration::from_millis(200));
            self.takes(|_, now| home.until(now).into_iter().map(as_told).collect());
        }
    }

    /// Words about the home, all of them in one step. When one of them is new, all lines wake up.
    fn takes(&self, words: impl FnOnce(&mut Watched, Moment) -> Vec<Word>) {
        let is_new = self.step(|inside, clocks| {
            let words = words(inside.watched(), clocks.stopwatch);
            hands_on(inside, words, clocks.stopwatch)
        });
        if is_new {
            self.news.notify_all();
        }
    }

    fn keeps_the_book(&self, every: Duration) {
        loop {
            thread::sleep(every);
            self.step(|inside, clocks| inside.keeps(clocks));
        }
    }

    /// Everything that happens to the house is such a step. It reads the clocks under the lock, so no step comes from a
    /// moment before the last one. The log can wait, so it is written after the lock.
    fn step<T>(&self, work: impl FnOnce(&mut Inside, Clocks) -> T) -> T {
        let mut inside = unbroken(self.inside.lock());
        let clocks = self.clock.look();
        let result = work(&mut inside, clocks);
        let troubles = inside.troubles();
        drop(inside);
        self.clock.leaves_a_note();
        if !troubles.is_empty() {
            // When no clock counts or the disk says no, all lines have ended.
            self.news.notify_all();
        }
        troubles.into_iter().for_each(|trouble| self.log.tell(log::about(trouble), clocks.stopwatch));
        result
    }
}

/// However a line ends, its place is free again when this is dropped.
struct OpenLine<'a> {
    house: &'a House,
    number: u64,
}

impl Drop for OpenLine<'_> {
    fn drop(&mut self) {
        self.house.step(|inside, clocks| inside.ends(self.number, clocks));
    }
}

/// The connection of an open line, as the house holds it. When the house lets go of the line, the connection ends in the
/// same step. A word that was taken before and has not left yet stays here then, and no slow client holds anything up.
struct Ends(TcpStream);

impl Drop for Ends {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

/// Hands on every word, and says whether one of them was new.
fn hands_on(inside: &mut Inside, words: Vec<Word>, now: Moment) -> bool {
    let mut is_new = false;
    for word in words {
        is_new |= match word {
            Word::Report(report) => inside.hears(report, now),
            Word::Doubt { thing, at, why } => inside.doubts(&thing, why, at, now),
        };
    }
    is_new
}

/// The invented home speaks like a reader.
fn as_told(said: invented::Said) -> Word {
    match said {
        invented::Said::Report(report) => Word::Report(report),
        invented::Said::Doubt { thing, at, why } => Word::Doubt { thing, at, why },
    }
}

/// The body of a question at the door. When its head announces none that is right, it is empty, and then the question has
/// another form. Nothing when it does not come in time.
fn body_of(head: &Head<'_>, begun: &[u8], stream: &mut TcpStream, until: Instant) -> Option<Vec<u8>> {
    let Some(length) = wire::length(head) else { return Some(Vec::new()) };
    match wire::read_body(stream, begun, length, until) {
        Ok(body) => Some(body),
        Err(Trouble::TooLong) => Some(Vec::new()),
        Err(Trouble::TooLate | Trouble::Gone) => None,
    }
}

/// An ordinary file. One byte over the limit is enough to see that it is too long.
pub fn reads(place: &str, file: &OsStr, most: usize) -> Result<String, String> {
    let refused = |error: io::Error| format!("{place}: {}.", error.kind());
    // Without O_NONBLOCK, a pipe would hold the start until somebody writes into it.
    let file = File::options().read(true).custom_flags(libc::O_NONBLOCK).open(file).map_err(refused)?;
    if !file.metadata().map_err(refused)?.is_file() {
        return Err(format!("{place}: it is no ordinary file."));
    }
    io::read_to_string(file.take(most as u64 + 1)).map_err(refused)
}

/// Whether all of it got through in time.
fn sends(stream: &mut TcpStream, bytes: &[u8]) -> bool {
    wire::send(stream, bytes, Instant::now() + PATIENCE).is_ok()
}

/// In two steps, as RFC 9112 wants it in 9.6. When a socket closes with unread bytes in it, the kernel sends a reset, and
/// the client can lose its answer. So the rest is thrown away until the client closes too, for one second at most.
fn closes(mut stream: TcpStream) {
    let (until, mut waste) = (Instant::now() + Duration::from_secs(1), [0; 1024]);
    let _ = stream.shutdown(Shutdown::Write);
    // A time limit of zero is refused, and that is the end of the second.
    while stream.set_read_timeout(Some(until.saturating_duration_since(Instant::now()))).is_ok()
        && matches!(stream.read(&mut waste), Ok(1..))
    {}
}

/// A thread that stops in the middle ends the whole program, so nobody ever finds a lock that was left broken.
fn unbroken<T>(lock: LockResult<T>) -> T {
    lock.unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use house::book_2::Book;
    use house::heard::{Report, Values, Why};
    use house::home::Home;
    use house::written::{Key, Person, Session, Written};
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::mpsc;

    const NOBODY: Written = Written { latest: 0, new_owner_key: None, people: Vec::new(), sessions: Vec::new() };

    fn with_a_book(written: Written, keep: impl FnMut(&str) -> bool + Send + 'static) -> Inside {
        let (address, home) = (Address::new("https://house.test").unwrap(), Home::read(invented::HOME).unwrap());
        let door = house::door::Door::new(&address, Box::new(kernel::chance)).unwrap();
        Inside::new(address, home, Book::new(written), door, Box::new(keep))
    }

    fn runs(inside: Inside) -> &'static House {
        House::new(inside, Address::new("https://house.test").unwrap(), Clock::new(true)).unwrap()
    }

    #[test]
    fn every_word_of_the_home_is_handed_on() {
        let mut inside = with_a_book(NOBODY, |_| true);
        let lamp = |thing: &str| {
            let values = Values::Lamp { on: Some(true), brightness: None };
            Word::Report(Report { thing: thing.to_owned(), at: 5, holds: 60, values })
        };
        let silent = |thing: &str| Word::Doubt { thing: thing.to_owned(), at: 5, why: Why::Silent };
        assert!(hands_on(&mut inside, vec![silent("lamp-1")], 5), "a doubt is news too");
        assert!(hands_on(&mut inside, vec![lamp("lamp-2"), lamp("lamp-3"), silent("lamp-1")], 5));
        for word in [silent("lamp-1"), lamp("lamp-2"), lamp("lamp-3")] {
            assert!(!hands_on(&mut inside, vec![word], 5), "the house has not heard it before");
        }
    }

    #[test]
    fn what_does_not_get_through_in_ten_seconds_is_given_up() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let _takes_nothing = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut stream, _) = listener.accept().unwrap();
        let start = Instant::now();
        assert!(!sends(&mut stream, &vec![b' '; 50_000_000]));
        assert!((10..12).contains(&start.elapsed().as_secs()), "{:?}", start.elapsed());
    }

    /// A house with one open line that has not said anything yet, and that is not tied to its connection yet. Its disk
    /// says no from the moment on that the test says.
    fn with_an_open_line() -> (&'static House, u64, TcpStream, TcpStream, &'static AtomicBool) {
        let (word, now) = ("A".repeat(43), kernel::time().unwrap());
        let keys = vec![Key { id: "key1".to_owned(), made: now, passkey: "{}".to_owned() }];
        let [id, name] = ["a", "A"].map(str::to_owned);
        let owner = Person { id: id.clone(), name, handle: [1; 16], owner: true, rooms: None, keys };
        let (mark, key) = (house::forms::mark(&word), "key1".to_owned());
        let session = Session { mark, person: id, key, began: now, last_used: now, last_yes: now };
        let written = Written { latest: now, people: vec![owner], sessions: vec![session], ..NOBODY };
        let disk_is_full: &'static AtomicBool = Box::leak(Box::default());
        let house = runs(with_a_book(written, |_| !disk_is_full.load(Relaxed)));
        let head = format!(
            "GET /api/home/v2/changes HTTP/1.1\r\nHost: house.test\r\nSec-Fetch-Site: same-origin\r\nCookie: __Host-cave={word}\r\n\r\n"
        );
        let pieces = Pieces::of(head.as_bytes()).unwrap();
        let Said::Line(number) = house.step(|inside, clocks| inside.asked(&pieces.head(), clocks)) else {
            panic!("this session may have a line");
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (stream, _) = listener.accept().unwrap();
        (house, number, stream, client, disk_is_full)
    }

    #[test]
    fn a_byte_from_the_client_ends_its_line_before_the_next_word() {
        let (house, number, mut stream, mut client, _) = with_an_open_line();
        client.write_all(b"x").unwrap();
        assert_eq!(stream.peek(&mut [0]).unwrap(), 1, "the byte is here before the first word, which is due at once");
        let start = Instant::now();
        house.stays_on_the_line(number, &mut stream);
        assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
        assert!(matches!(house.next_word(number), Next::End), "its place is free");
        closes(stream);
        assert_eq!(io::read_to_string(&mut client).unwrap().as_bytes(), wire::answer(200, Kind::Line, b""), "no word");
    }

    #[test]
    fn a_byte_on_a_line_that_gets_nothing_through_ends_it_after_ten_seconds() {
        let (house, number, mut stream, mut client, _) = with_an_open_line();
        // As much as the machine takes over while nobody reads. Whatever comes after that has to wait.
        stream.set_nonblocking(true).unwrap();
        let (mut waits, mut last) = (0, Instant::now());
        while last.elapsed() < Duration::from_millis(300) {
            if let Ok(more) = stream.write(&[b' '; 1024]) {
                (waits, last) = (waits + more, Instant::now());
            }
        }
        stream.set_nonblocking(false).unwrap();
        client.write_all(b"x").unwrap();
        let start = Instant::now();
        house.stays_on_the_line(number, &mut stream);
        assert!((10..12).contains(&start.elapsed().as_secs()), "{:?}", start.elapsed());
        drop(stream);
        let mut got = Vec::new();
        let _ = client.read_to_end(&mut got); // The end may come as a reset, because the byte was never read.
        assert!(got.len() <= waits && got.iter().all(|byte| *byte == b' '), "neither the head nor a word has left");
    }

    #[test]
    fn a_word_that_was_taken_before_the_end_does_not_leave_after_it() {
        for leaves_in_time in [true, false] {
            let (house, number, mut stream, mut client, disk_is_full) = with_an_open_line();
            house.ties(number, &stream).unwrap();
            let Next::Say(word) = house.next_word(number) else { panic!("the first word is due at once") };
            assert!(!leaves_in_time || sends(&mut stream, word.as_bytes()), "the line is open");
            // Now the step in which all lines end comes in between.
            disk_is_full.store(true, Relaxed);
            assert!(!house.step(|inside, clocks| inside.keeps(clocks)));
            assert!(!sends(&mut stream, word.as_bytes()), "the word was taken while the line was open");
            assert!(matches!(house.next_word(number), Next::End));
            let expected = if leaves_in_time { word } else { String::new() };
            assert_eq!(
                io::read_to_string(&mut client).unwrap(),
                expected,
                "what has left in time arrives, and nothing else"
            );
        }
    }

    #[test]
    fn a_client_that_reads_nothing_does_not_hold_up_the_end() {
        let (house, number, mut stream, _client, disk_is_full) = with_an_open_line();
        house.ties(number, &stream).unwrap();
        let writes = thread::spawn(move || (sends(&mut stream, &vec![b' '; 50_000_000]), Instant::now()));
        thread::sleep(Duration::from_millis(200));
        assert!(!writes.is_finished(), "nobody reads, so it waits");
        disk_is_full.store(true, Relaxed);
        let start = Instant::now();
        house.step(|inside, clocks| inside.keeps(clocks));
        let (got_through, end) = writes.join().unwrap();
        assert!(!got_through && end - start < Duration::from_secs(2), "{:?}", end - start);
    }

    #[test]
    fn the_book_is_kept_again_and_again() {
        let (tells, hears) = mpsc::channel();
        let inside = with_a_book(NOBODY, move |_| tells.send(()).is_ok());
        thread::spawn(|| runs(inside).keeps_the_book(Duration::from_millis(1)));
        for time in 1..=3 {
            assert_eq!(hears.recv_timeout(PATIENCE), Ok(()), "time {time}");
        }
    }
}
