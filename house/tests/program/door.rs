//! The door over real connections: the owner at the machine, the first phone, a guest, and what only the program does there.

use crate::device::{Device, decode, ready};
use crate::*;
use serde_json::{Value, json};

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
    fn asks_at_the_door(&self, name: &str, body: Value, session: &str) -> Value {
        good(&self.knocks(name, &body, session)).0
    }

    /// Whoever is quicker than a person can be too quick for the door. Then he asks once more a moment later.
    fn knocks(&self, name: &str, body: &Value, session: &str) -> String {
        for _ in 0..20 {
            let answer = self.asks(&question(name, &body.to_string(), session));
            if !answer.starts_with("HTTP/1.1 503 ") {
                return answer;
            }
            thread::sleep(Duration::from_millis(500));
        }
        panic!("{name} gets no answer for ten seconds");
    }

    /// Says a command of the owner on its own screen, with this answer to its question.
    fn says(&self, words: &[&str], answer: &str) -> Result<String, String> {
        let file = self.folder.join("word");
        fs::write(&file, answer).unwrap();
        let output = self.program(words).stdin(File::open(file).unwrap()).output().unwrap();
        let [screen, sentence] = [output.stdout, output.stderr].map(|bytes| String::from_utf8(bytes).unwrap());
        if output.status.success() { Ok(screen) } else { Err(sentence.trim_end().to_owned()) }
    }

    /// The word of the link that this command shows.
    fn gets_a_link(&self, command: &str) -> String {
        let screen = self.says(&[command, "settings"], "yes\n").unwrap();
        let (_, rest) = screen.split_once("\nhttps://house.test:8443/new#").expect("the address of the link");
        let (word, rest) = rest.split_at(43);
        assert!(house::forms::is_word(word) && rest.starts_with("\n\n"), "{screen}");
        word.to_owned()
    }

    /// Brings a new device in with a link. It comes back when its digits are there, or with null for a link of the machine.
    fn brings(&self, link: &str, name: Option<&str>, seed: u8) -> (Device, Value) {
        let offer = self.asks_at_the_door("to-bring", json!({ "link": link, "name": name }), "");
        let (origin, rp_id) = ("https://house.test:8443".to_owned(), "house.test".to_owned());
        let new = Device { seed: [seed; 32], id: format!("key-{seed}").into(), origin, rp_id, ..Device::default() };
        let mut device = ready(&new, &offer["options"]);
        device.handle = Some(decode(offer["options"]["user"]["id"].as_str().unwrap()));
        let made: Value = serde_json::from_str(&device.registration()).unwrap();
        let body = json!({ "link": link, "ticket": offer["ticket"], "made": made });
        let digits = self.asks_at_the_door("bring", body, "")["digits"].clone();
        (device, digits)
    }

    /// The whole answer to a sign-in with this device.
    fn signs_in(&self, device: &mut Device) -> String {
        let offer = self.asks_at_the_door("to-sign-in", json!({}), "");
        device.challenge = offer["options"]["challenge"].as_str().unwrap().to_owned();
        device.count += 1;
        let signed: Value = serde_json::from_str(&device.authentication()).unwrap();
        self.knocks("sign-in", &json!({ "ticket": offer["ticket"], "signed": signed }), "")
    }

    fn begins(&self, device: &mut Device) -> String {
        good(&self.signs_in(device)).1.expect("a session")
    }

    /// The status of a question about the home with this session.
    fn home(&self, session: &str) -> String {
        self.asks(&BROWSER.replace("WAY", NAMES).replace("WORD", session))[9..12].to_owned()
    }

    fn starts_anew(&mut self) {
        self.dies();
        self.starts(&WITH_A_CLOCK);
    }
}

#[test]
fn from_an_empty_disk_to_two_people_and_back_to_the_owner_alone() {
    let mut house = House::without_a_book("door");
    house.has_a_port();
    assert_eq!(sentence(&house, &WITH_A_CLOCK), "book: The folder or the file is not there.");
    let screen = house.says(&["first", "settings", "clock-is-set"], "").unwrap();
    assert!(screen.starts_with("A new book was made. Nobody is known here yet.\n"), "{screen}");
    let nobody_runs = Err("machine: the house does not run, or not with these settings.".to_owned());
    assert_eq!(house.says(&["first", "settings"], "yes\n"), nobody_runs);

    // The very first person.
    house.starts(&WITH_A_CLOCK);
    assert_eq!(house.says(&["first", "settings"], "y\n"), Err("Nothing was changed.".to_owned()));
    let link = house.gets_a_link("first");
    assert_eq!(house.asks_at_the_door("look", json!({ "link": link }), ""), json!({ "name": null }));
    let (mut phone, digits) = house.brings(&link, Some("Ada"), 1);
    assert_eq!(digits, Value::Null, "nobody is there who could compare them");
    let ada = house.begins(&mut phone);
    let me = house.asks_at_the_door("me", json!({}), &ada);
    assert_eq!((&me["name"], &me["owner"]), (&json!("Ada"), &json!(true)));
    assert_eq!([house.home(&ada), house.home("")], ["200", "401"]);
    let known = "The house says no. Somebody is known here already, or its clock does not count.";
    assert_eq!(house.says(&["first", "settings"], "yes\n"), Err(known.to_owned()));

    // Somebody new.
    let invited = house.asks_at_the_door("invite", json!({ "person": null, "name": "Robin" }), &ada);
    let (robin_id, link) = (&invited["person"], invited["link"].as_str().unwrap());
    let (mut tablet, digits) = house.brings(link, None, 2);
    let people = house.asks_at_the_door("people", json!({}), &ada);
    let waits = people["people"].as_array().unwrap().iter().find(|person| person["person"] == *robin_id).unwrap();
    assert_eq!(waits["waits"], json!({ "digits": digits, "accepted": false }), "both screens show the same");
    assert!(house.signs_in(&mut tablet).starts_with("HTTP/1.1 401 "), "nobody has accepted the key");
    house.asks_at_the_door("accept", json!({ "person": robin_id, "digits": digits }), &ada);
    let robin = house.begins(&mut tablet);
    assert_eq!([house.home(&ada), house.home(&robin)], ["200", "200"]);
    let of_the_owner = question("people", "{}", &robin);
    assert!(house.asks(&of_the_owner).starts_with("HTTP/1.1 403 "), "only the owner sees the people");

    // The program is killed, and both are still signed in. The links are gone.
    house.starts_anew();
    assert_eq!([house.home(&ada), house.home(&robin)], ["200", "200"]);

    // A key is taken away. The open line of its session ends with it, and so does the session.
    let mut line = BufReader::new(house.sends(&BROWSER.replace("WAY", LINE).replace("WORD", &robin)));
    let mut read = String::new();
    while !read.ends_with(HERE) {
        assert!(line.read_line(&mut read).unwrap() > 0, "the line is open: {read}");
    }
    house.asks_at_the_door("take-key", json!({ "person": robin_id, "key": device::b64(&tablet.id) }), &ada);
    assert_eq!(next_word(&mut line, 5_000), "", "the end comes at once");
    assert_eq!([house.home(&ada), house.home(&robin)], ["200", "401"]);
    assert!(house.signs_in(&mut tablet).starts_with("HTTP/1.1 401 "));

    // The owner has lost every key.
    let backup = house.folder.join("backup");
    fs::copy(house.book(), &backup).unwrap();
    let (mut new_phone, _) = house.brings(&house.gets_a_link("owner-again"), None, 3);
    let again = house.begins(&mut new_phone);
    assert_eq!([house.home(&ada), house.home(&again)], ["401", "200"], "everybody else has to sign in again");
    assert!(house.signs_in(&mut phone).starts_with("HTTP/1.1 401 "), "the old key of the owner is gone");
    assert!(house.asks_at_the_door("me", json!({}), &again)["new_owner_key"].is_u64());

    // A book out of a backup knows the people, and nobody has a key.
    let from_backup = ["book-from-backup", "settings", "backup", "clock-is-set"];
    let held = Err("book: Another keeper holds the lock.".to_owned());
    assert_eq!(house.says(&from_backup, "yes\n"), held, "while the house runs");
    house.dies();
    assert_eq!(house.says(&from_backup, "no\n"), Err("Nothing was changed.".to_owned()));
    // It also helps when the second disk has lost what it had.
    fs::write(house.last_book(), [0xff]).unwrap();
    let broken = sentence(&house, &WITH_A_CLOCK);
    assert!(broken.starts_with("last_book: ") && broken.contains(" book-from-backup "), "{broken}");
    let screen = house.says(&from_backup, "yes\n").unwrap();
    assert!(screen.contains("knows 2 people"), "{screen}");
    house.starts(&WITH_A_CLOCK);
    assert_eq!(house.home(&again), "401");
    let (mut last_phone, _) = house.brings(&house.gets_a_link("owner-again"), None, 4);
    let people = house.asks_at_the_door("people", json!({}), &house.begins(&mut last_phone));
    let names: Vec<&Value> = people["people"].as_array().unwrap().iter().map(|person| &person["name"]).collect();
    assert_eq!(names, ["Ada", "Robin"]);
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
