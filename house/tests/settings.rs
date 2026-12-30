use decisions::json::{self, Limits, Reason};
use house::question::Address;
use house::settings::{Settings, Which};
use std::{fmt::Debug, path::Path};

const ADDRESS: &str = "https://home.example.com";
const BOOK: &str = "/srv/house/book.json";
const LAST_BOOK: &str = "/srv/last/last.json";
const MACHINE: &str = "/run/house-machine/machine";
const HOME: &str = "invented";
const LIMITS: Limits = Limits { bytes: 32_768, deep: 4, values: 315, in_a_list: 257, keys: 9, in_a_text: 4_096 };

fn quoted(text: &str) -> String {
    serde_json::to_string(text).expect("a string can be written as JSON")
}

fn document(address: &str, port: &str, book: &str, home: &str) -> String {
    let (last_book, machine) = (quoted(LAST_BOOK), quoted(MACHINE));
    format!(
        r#"{{"address":{address},"port":{port},"book":{book},"last_book":{last_book},"machine":{machine},"home":{home}}}"#
    )
}

fn valid() -> String {
    document(&quoted(ADDRESS), "8080", &quoted(BOOK), &quoted(HOME))
}

fn with_address(address: &str) -> String {
    document(&quoted(address), "8080", &quoted(BOOK), &quoted(HOME))
}

fn with_port(port: &str) -> String {
    document(&quoted(ADDRESS), port, &quoted(BOOK), &quoted(HOME))
}

fn with_book(book: &str) -> String {
    document(&quoted(ADDRESS), "8080", &quoted(book), &quoted(HOME))
}

fn with_home(home: &str) -> String {
    document(&quoted(ADDRESS), "8080", &quoted(BOOK), &quoted(home))
}

/// The right text with other ways in the place of these two.
fn with_ways(last_book: &str, machine: &str) -> String {
    valid().replace(&quoted(LAST_BOOK), &quoted(last_book)).replace(&quoted(MACHINE), &quoted(machine))
}

fn accepted(case: &str, text: &str) -> Settings {
    match Settings::read(text) {
        Ok(settings) => settings,
        Err(message) => panic!("case {case}: unexpectedly refused: {message}"),
    }
}

fn refusal(case: &str, text: &str, place: &str, secrets: &[&str]) -> String {
    let message = match Settings::read(text) {
        Ok(_) => panic!("case {case}: unexpectedly accepted"),
        Err(message) => message,
    };
    assert!(message.starts_with(place), "case {case}: refusal does not begin with {place}: {message}");
    assert!(message.ends_with('.'), "case {case}: refusal does not end with a point: {message}");
    for secret in secrets {
        let signs: Vec<char> = secret.chars().collect();
        if signs.len() < 8 {
            continue;
        }
        for window in signs.windows(8) {
            let piece: String = window.iter().collect();
            assert!(!message.contains(&piece), "case {case}: refusal contains eight or more signs of a value");
        }
    }
    message
}

fn reader_refusal(case: &str, text: &str, reason: Reason, secrets: &[&str]) -> String {
    let actual = json::read(text.as_bytes(), LIMITS).err();
    assert!(actual == Some(reason), "case {case}: the fixture has reader reason {actual:?}, not {reason:?}");
    let message = refusal(case, text, "settings", secrets);
    let lower = message.to_lowercase();
    let describes_reason = match reason {
        Reason::NoJson => lower.contains("json"),
        Reason::TooMuch => lower.contains("more") || lower.contains("much") || lower.contains("limit"),
        Reason::KeyTwice => lower.contains("twice") || lower.contains("duplicate"),
    };
    assert!(describes_reason, "case {case}: refusal does not identify {reason:?}: {message}");
    message
}

#[test]
fn example_with_reordered_fields_and_space_is_read() {
    fn common_traits<T: Clone + Eq + Debug>() {}
    fn copy_trait<T: Copy>() {}

    common_traits::<Settings>();
    common_traits::<Which>();
    copy_trait::<Which>();

    let text = r#"

        {
            "home"    :    "invented",
            "machine" :    "/run/house-machine/machine",
            "book"    :    "/srv/house/book.json",
            "last_book":   "/srv/last/last.json",

            "port"    :    8080,
            "address" :    "https://home.example.com"
        }

    "#;
    let settings = accepted("reordered example", text);
    let expected_address = Address::new(ADDRESS).expect("the example address is valid");
    assert!(settings.address() == &expected_address, "wrong address");
    assert!(settings.port() == 8080, "wrong port");
    assert!(settings.book() == Path::new(BOOK), "wrong book");
    assert!(settings.last_book() == Path::new(LAST_BOOK), "wrong second file of the book");
    assert!(settings.machine() == Path::new(MACHINE), "wrong socket of the machine");
    assert!(settings.home() == Which::Invented, "wrong home");

    let cloned = settings.clone();
    assert!(settings == cloned, "a clone differs from its original");
    assert_eq!(format!("{settings:?}"), "Settings { port: 8080, home: Invented, .. }", "nothing about the home");
}

#[test]
fn fields_must_be_exactly_the_six_described() {
    let missing = [
        ("address", quoted(ADDRESS), BOOK),
        ("port", "8080".to_owned(), BOOK),
        ("book", quoted(BOOK), ADDRESS),
        ("last_book", quoted(LAST_BOOK), ADDRESS),
        ("machine", quoted(MACHINE), ADDRESS),
        ("home", quoted(HOME), BOOK),
    ];
    for (place, value, secret) in missing {
        let field = format!(r#""{place}":{value}"#);
        let text = valid().replacen(&format!("{field},"), "", 1).replacen(&format!(",{field}"), "", 1);
        assert!(!text.contains(&field), "the field {place} still stands there");
        let _ = refusal(&format!("{place} missing"), &text, place, &[secret]);
    }

    let extra = valid().replacen('}', r#","note":"12345678"}"#, 1);
    let _ = refusal("extra field", &extra, "settings", &["12345678", ADDRESS, BOOK]);

    let duplicate = valid().replacen('{', &format!(r#"{{"address":{},"#, quoted(ADDRESS)), 1);
    let _ = reader_refusal("address twice", &duplicate, Reason::KeyTwice, &[ADDRESS, BOOK]);

    let a = quoted(ADDRESS);
    let b = quoted(BOOK);
    let h = quoted(HOME);
    let wrong = [
        ("address number", document("7", "8080", &b, &h), "address"),
        ("port text", document(&a, "\"8080\"", &b, &h), "port"),
        ("book boolean", document(&a, "8080", "false", &h), "book"),
        ("home number", document(&a, "8080", &b, "7"), "home"),
        ("address null", document("null", "8080", &b, &h), "address"),
        ("port null", document(&a, "null", &b, &h), "port"),
        ("book null", document(&a, "8080", "null", &h), "book"),
        ("home null", document(&a, "8080", &b, "null"), "home"),
    ];
    for (name, text, place) in wrong {
        let _ = refusal(name, &text, place, &[ADDRESS, BOOK]);
    }
}

#[test]
fn whole_text_refusals_name_the_reader_reason() {
    let not_objects = [
        ("list", "[]", ""),
        ("list of four", "[1,2,3,4]", ""),
        ("number", "12", ""),
        ("text", "\"abcdefgh\"", "abcdefgh"),
        ("null", "null", ""),
    ];
    for (name, text, secret) in not_objects {
        let _ = refusal(name, text, "settings", &[secret]);
    }

    let _ = reader_refusal("nothing", "", Reason::NoJson, &[]);

    let mut cut_off = valid();
    cut_off.pop();
    let _ = reader_refusal("cut off", &cut_off, Reason::NoJson, &[ADDRESS, BOOK]);

    let base = valid();
    let oversized = format!("{base}{}", " ".repeat(33_000 - base.len()));
    assert!(oversized.len() == 33_000, "the large fixture is not 33000 bytes");
    let _ = reader_refusal("33000 bytes", &oversized, Reason::TooMuch, &[ADDRESS, BOOK]);
}

#[test]
fn address_rules_are_enforced() {
    let cases = [
        ("http", "http://home.example.com"),
        ("trailing slash", "https://home.example.com/"),
        ("large letter", "https://Home.example.com"),
        ("port 443", "https://home.example.com:443"),
        ("no host", "https://"),
    ];
    for (name, address) in cases {
        assert!(Address::new(address).is_none(), "case {name}: the address fixture is unexpectedly valid");
        let text = with_address(address);
        let _ = refusal(name, &text, "address", &[address]);
    }
}

#[test]
fn ports_are_digits_in_the_allowed_range() {
    let cases = [
        ("zero", "0", None),
        ("below range", "1023", None),
        ("lowest", "1024", Some(1024_u16)),
        ("highest", "65535", Some(65535_u16)),
        ("above range", "65536", None),
        ("negative", "-1", None),
        ("decimal point", "8080.0", None),
        ("decimal exponent", "8.08e3", None),
        ("exponent", "1e4", None),
        ("twenty digits", "12345678901234567890", None),
        ("text", "\"8080\"", None),
    ];
    for (name, raw, expected) in cases {
        let text = with_port(raw);
        if let Some(expected) = expected {
            let settings = accepted(name, &text);
            assert!(settings.port() == expected, "case {name}: wrong port");
        } else {
            let _ = refusal(name, &text, "port", &[raw, ADDRESS, BOOK]);
        }
    }
}

#[test]
fn book_paths_follow_the_rules() {
    let longest = format!("/{}", "a".repeat(4_095));
    let good = [
        ("shortest", "/a".to_owned()),
        ("space", "/srv/house/my book.json".to_owned()),
        ("Turkish letters", "/srv/ev/kitapçığ.json".to_owned()),
        ("picture", "/srv/house/book📚.json".to_owned()),
        ("reserved text inside name", "/srv/house/book.lock.json".to_owned()),
        ("4096 bytes", longest),
    ];
    for (name, book) in good {
        let settings = accepted(name, &with_book(&book));
        assert!(settings.book() == Path::new(book.as_str()), "case {name}: wrong book path");
    }

    let bad = [
        ("empty", "".to_owned()),
        ("relative", "srv/house/book.json".to_owned()),
        ("trailing slash", "/srv/house/".to_owned()),
        ("empty part", "/srv/house//book.json".to_owned()),
        ("dot part", "/srv/./book.json".to_owned()),
        ("dot dot part", "/srv/../book.json".to_owned()),
        ("only slash", "/".to_owned()),
        ("line break", "/srv/house/book\n.json".to_owned()),
        ("zero sign", "/srv/house/book\0.json".to_owned()),
        ("delete control", "/srv/house/book\u{7f}.json".to_owned()),
        ("lock ending", "/srv/house/book.json.lock".to_owned()),
        ("new ending", "/srv/house/book.json.new".to_owned()),
    ];
    for (name, book) in bad {
        let text = with_book(&book);
        let _ = refusal(name, &text, "book", &[book.as_str(), ADDRESS]);
    }

    let too_long = format!("/{}", "a".repeat(4_096));
    let _ = reader_refusal("4097 byte book", &with_book(&too_long), Reason::TooMuch, &[too_long.as_str()]);
}

#[test]
fn the_second_file_and_the_socket_follow_the_same_rules_and_no_two_ways_are_the_same() {
    let longest_socket = format!("/{}", "a".repeat(106));
    for (name, last_book, machine) in [
        ("both short", "/a", "/b"),
        ("a socket of 107 bytes", LAST_BOOK, &longest_socket),
        ("beside each other", "/srv/house/last.json", "/srv/house/machine"),
    ] {
        let settings = accepted(name, &with_ways(last_book, machine));
        assert!(settings.last_book() == Path::new(last_book), "case {name}: wrong second file");
        assert!(settings.machine() == Path::new(machine), "case {name}: wrong socket");
    }
    for way in
        ["srv/private/second-file", "/srv/private/", "/srv/../private", "/srv/private.lock", "/srv/private.new", ""]
    {
        let _ = refusal("second file", &with_ways(way, MACHINE), "last_book", &[way]);
        let _ = refusal("socket", &with_ways(LAST_BOOK, way), "machine", &[way]);
    }
    let too_long = format!("/{}", "a".repeat(107));
    let _ = refusal("a socket of 108 bytes", &with_ways(LAST_BOOK, &too_long), "machine", &[&too_long]);
    let _ = refusal("the book twice", &with_ways(BOOK, MACHINE), "last_book", &[BOOK]);
    let _ = refusal("the book as socket", &with_ways(LAST_BOOK, BOOK), "machine", &[BOOK]);
    let _ = refusal("the second file as socket", &with_ways(LAST_BOOK, LAST_BOOK), "machine", &[LAST_BOOK]);
}

#[test]
fn only_the_invented_home_and_a_file_can_run() {
    let cases = [
        ("another word", "real"),
        ("large letter", "Invented"),
        ("trailing space", "invented "),
        ("empty", ""),
        ("two words", "another home"),
    ];
    for (name, home) in cases {
        // The word itself stands in the sentence, whatever the owner has written. So a space behind it is no secret.
        let secret = if home.trim() == HOME { "" } else { home };
        let message = refusal(name, &with_home(home), "home", &[secret, ADDRESS]);
        let refusal_is_clear = message.contains("invented") && message.contains("a file");
        assert!(refusal_is_clear, "case {name}: refusal does not say which homes can run: {message}");
    }
}

#[test]
fn refusal_sentences_have_place_point_and_no_value_pieces() {
    let address = "https://long-name.example.com/";
    let book = "/srv/house/long-private-name/";
    let home = "another-home";
    let cases = [
        ("address sentence", with_address(address), "address", address),
        ("port sentence", with_port("12345678901234567890"), "port", "12345678901234567890"),
        ("book sentence", with_book(book), "book", book),
        ("home sentence", with_home(home), "home", home),
    ];
    for (name, text, place, secret) in cases {
        let _ = refusal(name, &text, place, &[secret]);
    }
}

#[test]
fn chance_ports_follow_the_same_rule() {
    let mut state = 7_u32;
    for round in 0..48 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let number = state % 70_000;
        let text = with_port(&number.to_string());
        let case = format!("chance port {round}");
        if (1024..=65535).contains(&number) {
            let settings = accepted(&case, &text);
            assert!(u32::from(settings.port()) == number, "case {case}: wrong port");
        } else {
            let _ = refusal(&case, &text, "port", &[ADDRESS, BOOK]);
        }
    }
}
