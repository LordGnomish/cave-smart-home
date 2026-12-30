//! The door over real connections: what only the program does there.

use crate::*;
use serde_json::Value;

/// A question at the door as the page in a browser sends it, and as the server in front hands it on.
const PAGE: &str = "POST /api/door/v1/NAME HTTP/1.1\r\nHost: house.test:8443\r\nOrigin: https://house.test:8443\r\n\
    Sec-Fetch-Site: same-origin\r\nContent-Type: application/json\r\nCave-Address: 192.0.2.1\r\n\
    Cookie: look=dark; __Host-cave=WORD\r\nContent-Length: LENGTH\r\n\r\n";

fn question(name: &str, body: &str, session: &str) -> String {
    let head = PAGE.replace("NAME", name).replace("WORD", session).replace("LENGTH", &body.len().to_string());
    head + body
}

/// A 200, its body, and the word in its cookie, if it has one.
fn good(answer: &str) -> (Value, Option<String>) {
    let (head, body) = answer.split_once("\r\n\r\n").expect("a whole head");
    assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    let cookie = head.lines().find_map(|line| line.strip_prefix("Set-Cookie: __Host-cave="));
    let word = cookie.map(|cookie| {
        let (word, rest) = cookie.split_once(';').unwrap();
        assert_eq!(rest, " Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=15552000", "{cookie}");
        word.to_owned()
    });
    (serde_json::from_str(body).unwrap(), word)
}

impl House {
    /// The status of a question about the home with this session.
    fn home(&self, session: &str) -> String {
        self.asks(&BROWSER.replace("WAY", NAMES).replace("WORD", session))[9..12].to_owned()
    }
}

#[test]
fn a_question_of_another_form_or_from_elsewhere_is_a_plain_no() {
    let mut house = House::new("plain-no", now(), &[]);
    house.starts(&WITH_A_CLOCK);
    let owner = word("owner");
    let right = question("me", "{}", &owner);
    assert_eq!(good(&house.asks(&right)).0["person"], "ada");
    let too_long = format!("{{{}}}", " ".repeat(8_191));
    for (status, case, question) in [
        (400, "another method", right.replace("POST", "GET")),
        (400, "a name that is not there", right.replace("/me ", "/you ")),
        (400, "no name", right.replace("/me ", "/ ")),
        (400, "something behind the name", right.replace("/me ", "/me?a=1 ")),
        (400, "another kind of body", right.replace("application/json", "text/plain")),
        (400, "no kind of body", right.replace("Content-Type: application/json\r\n", "")),
        (400, "a body that is too long", question("me", &too_long, &owner)),
        (400, "no length", right.replace("Content-Length: 2\r\n", "")),
        (400, "a length that is no number", right.replace("Content-Length: 2", "Content-Length: two")),
        (400, "more than the length", right.replace("Content-Length: 2", "Content-Length: 1")),
        (400, "a body in pieces", right.replace("Content-Length: 2", "Transfer-Encoding: chunked")),
        (400, "a field more", question("me", r#"{"a":1}"#, &owner)),
        (403, "another page", right.replace("Origin: https://house", "Origin: https://other")),
        (403, "no page", right.replace("Origin: https://house.test:8443\r\n", "")),
        (403, "another site", right.replace("same-origin", "same-site")),
        (401, "nobody has signed in", question("me", "{}", &word("nobody"))),
        (403, "the owner with an old yes", question("people", "{}", &owner)),
        (403, "a guest", question("people", "{}", &word("guest"))),
    ] {
        assert_eq!(house.asks(&question).as_bytes(), answer(status, Kind::Nothing, b""), "{case}");
    }
    // The first question that is right goes on as before, and signing out empties the cookie.
    let gone = house.asks(&question("sign-out", "{}", &owner));
    assert!(
        gone.contains("\r\nSet-Cookie: __Host-cave=; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=0\r\n"),
        "{gone}"
    );
    assert_eq!([house.home(&owner), house.home(&word("guest"))], ["401", "200"]);
}

#[test]
fn each_address_has_a_measure_of_its_own_and_whoever_has_signed_in_has_none() {
    let mut house = House::new("measure", now(), &[]);
    house.starts(&WITH_A_CLOCK);
    let from = |address: &str| question("me", "{}", "").replace("192.0.2.1", address);
    let many = |question: &str, count: usize| {
        let all: Vec<String> = (0..count).map(|_| house.asks(question)[9..12].to_owned()).collect();
        all.iter().filter(|status| *status == "503").count()
    };
    assert!(many(&from("192.0.2.1"), 14) > 0, "ten at once, and two more in a second");
    assert_eq!(many(&from("2001:db8::7"), 5), 0, "another address");
    assert_eq!(many(&question("me", "{}", &word("owner")), 40), 0, "somebody who has signed in");
    // Without a right address all count together as one, and so do two headers.
    let without = [from("not an address"), from("192.0.2.9\r\nCave-Address: 192.0.2.8")];
    assert!(many(&without[0], 8) + many(&without[1], 8) > 0);
}

#[test]
fn a_hundred_bodies_that_never_come_keep_nobody_out() {
    let mut house = House::new("slow-bodies", now(), &[]);
    house.starts(&WITH_A_CLOCK);
    let half = question("me", "{}", &word("owner"));
    let _slow: Vec<TcpStream> = (0..100).map(|_| house.sends(&half[..half.len() - 1])).collect();
    for number in 0..10 {
        let start = Instant::now();
        assert!(house.asks(&half).starts_with("HTTP/1.1 200 "), "question {number}");
        assert!(start.elapsed() < Duration::from_secs(2), "question {number}: {:?}", start.elapsed());
    }
}
