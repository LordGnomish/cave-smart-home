//! Tests for the file in which the owner has written the home down, from outside.

use house::home::Home;

fn jstr(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

fn room_json(id: &str, name: &str) -> String {
    format!("{{\"id\": {}, \"name\": {}}}", jstr(id), jstr(name))
}

fn thing_json(id: &str, room: &str, kind: &str, name: &str, extra: &str) -> String {
    format!(
        "{{\"id\": {}, \"room\": {}, \"kind\": {}, \"name\": {}{}}}",
        jstr(id),
        jstr(room),
        jstr(kind),
        jstr(name),
        extra
    )
}

fn home_text(site: &str, rooms: &[String], things: &[String]) -> String {
    format!("{{\"site\": {}, \"rooms\": [{}], \"things\": [{}]}}", jstr(site), rooms.join(", "), things.join(", "))
}

fn read_ok(text: &str) -> Home {
    Home::read(text).unwrap_or_else(|e| panic!("a good file was refused: {e}"))
}

fn read_err(text: &str) -> String {
    match Home::read(text) {
        Ok(_) => {
            let head: String = text.chars().take(120).collect();
            panic!("a wrong file was accepted: {head}")
        }
        Err(e) => e,
    }
}

fn wrong_file(word: &str, text: &str, place: Option<&str>) {
    let err = read_err(text);
    if let Some(p) = place {
        assert!(err.contains(p), "{word}: the sentence does not name the place {p}: {err}");
    }
    for m in ["rk0", "rk1", "rk9", "rn0", "rn1", "tk0", "tk1", "tn0", "tn1"] {
        assert!(!err.contains(m), "{word}: the sentence leaks {m}: {err}");
    }
}

#[test]
fn reading_the_home_file() {
    let rooms = [room_json("r1", "Kitchen"), room_json("r2", "Hall")];
    let things = [
        thing_json("t1", "r1", "lamp", "Ceiling", ", \"dim_from\": 1, \"dim_step\": 0.5"),
        thing_json("t3", "r2", "air", "Sensor", ""),
    ];
    let h = read_ok(&home_text("site-1", &rooms, &things));
    assert_eq!(h.site(), "site-1");
    assert!(h.has_room("r1") && h.has_room("r2"));
    assert!(!h.has_room("r3") && !h.has_room(""));
    assert_eq!(h.room_of("t1"), Some("r1"));
    assert_eq!(h.room_of("t3"), Some("r2"));
    assert_eq!(h.room_of("ghost"), None);
    let h = read_ok("{ \"things\": [], \"rooms\": [], \"site\": \"s9\" }");
    assert_eq!(h.site(), "s9");
    assert!(!h.has_room("r"));
    let site = "s".repeat(64);
    let id = "i".repeat(64);
    let thing = format!("{{\"name\": \"N\", \"kind\": \"air\", \"room\": {}, \"id\": \"t\"}}", jstr(&id));
    let h = read_ok(&home_text(&site, &[room_json(&id, &"n".repeat(60))], &[thing]));
    assert_eq!(h.site(), site);
    assert!(h.has_room(&id));
    assert_eq!(h.room_of("t"), Some(id.as_str()));
    let h = read_ok(&home_text(
        "s9",
        &[room_json("r", "n")],
        &[thing_json("l", "r", "lamp", "L", ", \"dim_step\": 0.5, \"dim_from\": 1")],
    ));
    assert_eq!(h.room_of("l"), Some("r"));
}

#[test]
fn wrong_files_are_refused_with_the_place_and_never_a_name() {
    let h0 = |rooms: &[String], things: &[String]| home_text("smark", rooms, things);
    let r0 = room_json("rk0", "rn0");
    let t0 = thing_json("tk0", "rk0", "lamp", "tn0", "");
    for (w, t) in [
        ("no json at all", "hello"),
        ("empty text", ""),
        ("cut off", "{\"site\": \"smark\", \"rooms\": ["),
        ("a list", "[1, 2]"),
        ("a number", "42"),
        ("a text", "\"x\""),
        ("null", "null"),
    ] {
        wrong_file(w, t, None);
    }
    for (w, t, p) in [
        ("missing site", "{\"rooms\": [], \"things\": []}", None),
        ("missing rooms", "{\"site\": \"smark\", \"things\": []}", None),
        ("missing things", "{\"site\": \"smark\", \"rooms\": []}", None),
        ("extra field at the top", "{\"site\": \"smark\", \"rooms\": [], \"things\": [], \"x\": 1}", None),
        ("site a number", "{\"site\": 1, \"rooms\": [], \"things\": []}", Some("site")),
        ("rooms not a list", "{\"site\": \"smark\", \"rooms\": {}, \"things\": []}", Some("rooms")),
        ("things not a list", "{\"site\": \"smark\", \"rooms\": [], \"things\": 5}", Some("things")),
    ] {
        wrong_file(w, t, p);
    }
    let sites: Vec<(&str, String)> = vec![
        ("empty", "\"\"".into()),
        ("too long", format!("\"{}\"", "s".repeat(65))),
        ("a capital", "\"Smark\"".into()),
        ("dash first", "\"-s\"".into()),
        ("dot first", "\".s\"".into()),
        ("a space", "\"s s\"".into()),
        ("a bang", "\"s!\"".into()),
    ];
    for (w, s) in &sites {
        wrong_file(&format!("site {w}"), &format!("{{\"site\": {s}, \"rooms\": [], \"things\": []}}"), Some("site"));
    }
    let room_ids: Vec<(&str, String)> = vec![
        ("empty", "\"\"".into()),
        ("too long", format!("\"{}\"", "r".repeat(65))),
        ("a capital", "\"Rk0\"".into()),
        ("dot first", "\".rk0\"".into()),
        ("dash first", "\"-rk0\"".into()),
        ("a space", "\"r k0\"".into()),
    ];
    for (w, id) in &room_ids {
        wrong_file(
            &format!("room id {w}"),
            &h0(&[format!("{{\"id\": {id}, \"name\": \"rn0\"}}")], &[]),
            Some("rooms[0]"),
        );
    }
    let room_names: Vec<(&str, String)> = vec![
        ("empty", "\"\"".into()),
        ("too long", format!("\"{}\"", "n".repeat(61))),
        ("space first", "\" rn0\"".into()),
        ("space last", "\"rn0 \"".into()),
        ("a tab", jstr("r\tn0")),
        ("a newline", jstr("r\nn0")),
        ("a control sign", jstr("r\u{1}n0")),
        ("a no-break space", jstr("r\u{a0}n0")),
    ];
    for (w, n) in &room_names {
        wrong_file(
            &format!("room name {w}"),
            &h0(&[format!("{{\"id\": \"rk0\", \"name\": {n}}}")], &[]),
            Some("rooms[0]"),
        );
    }
    for (w, r) in [
        ("not an object", "5"),
        ("without id", "{\"name\": \"rn0\"}"),
        ("without name", "{\"id\": \"rk0\"}"),
        ("extra field", "{\"id\": \"rk0\", \"name\": \"rn0\", \"x\": 1}"),
    ] {
        wrong_file(&format!("room {w}"), &h0(&[r.to_string()], &[]), Some("rooms[0]"));
    }
    let thing_shapes: Vec<(&str, String)> = vec![
        ("not an object", "\"x\"".into()),
        ("without id", "{\"room\": \"rk0\", \"kind\": \"lamp\", \"name\": \"tn0\"}".into()),
        ("without room", "{\"id\": \"tk0\", \"kind\": \"lamp\", \"name\": \"tn0\"}".into()),
        ("without kind", "{\"id\": \"tk0\", \"room\": \"rk0\", \"name\": \"tn0\"}".into()),
        ("without name", "{\"id\": \"tk0\", \"room\": \"rk0\", \"kind\": \"lamp\"}".into()),
        ("extra field", "{\"id\": \"tk0\", \"room\": \"rk0\", \"kind\": \"lamp\", \"name\": \"tn0\", \"x\": 1}".into()),
        ("id a number", "{\"id\": 1, \"room\": \"rk0\", \"kind\": \"lamp\", \"name\": \"tn0\"}".into()),
        ("room a number", "{\"id\": \"tk0\", \"room\": 1, \"kind\": \"lamp\", \"name\": \"tn0\"}".into()),
        ("kind a number", "{\"id\": \"tk0\", \"room\": \"rk0\", \"kind\": 1, \"name\": \"tn0\"}".into()),
        ("kind another word", thing_json("tk0", "rk0", "fan", "tn0", "")),
        ("kind empty", thing_json("tk0", "rk0", "", "tn0", "")),
        ("name empty", "{\"id\": \"tk0\", \"room\": \"rk0\", \"kind\": \"lamp\", \"name\": \"\"}".into()),
        (
            "name too long",
            format!("{{\"id\": \"tk0\", \"room\": \"rk0\", \"kind\": \"lamp\", \"name\": \"{}\"}}", "n".repeat(61)),
        ),
        ("name space last", "{\"id\": \"tk0\", \"room\": \"rk0\", \"kind\": \"lamp\", \"name\": \"tn0 \"}".into()),
    ];
    for (w, t) in &thing_shapes {
        wrong_file(&format!("thing {w}"), &h0(std::slice::from_ref(&r0), std::slice::from_ref(t)), Some("things[0]"));
    }
    let dims: Vec<(&str, String)> = vec![
        ("dim_from alone", ", \"dim_from\": 1".into()),
        ("dim_step alone", ", \"dim_step\": 1".into()),
        ("dim_from a text", ", \"dim_from\": \"1\", \"dim_step\": 1".into()),
        ("dim_from true", ", \"dim_from\": true, \"dim_step\": 1".into()),
        ("dim_from zero", ", \"dim_from\": 0, \"dim_step\": 1".into()),
        ("dim_from negative", ", \"dim_from\": -1, \"dim_step\": 1".into()),
        ("dim_from over 100", ", \"dim_from\": 101, \"dim_step\": 1".into()),
        ("dim_from 100.0001", ", \"dim_from\": 100.0001, \"dim_step\": 1".into()),
        ("dim_from with an exponent", ", \"dim_from\": 1e1, \"dim_step\": 1".into()),
        ("dim_from 0.00001", ", \"dim_from\": 0.00001, \"dim_step\": 1".into()),
        ("dim_from five digits", ", \"dim_from\": 1.23456, \"dim_step\": 1".into()),
        ("dim_step zero", ", \"dim_from\": 1, \"dim_step\": 0".into()),
    ];
    for (w, d) in &dims {
        wrong_file(
            &format!("lamp {w}"),
            &h0(std::slice::from_ref(&r0), &[thing_json("tk0", "rk0", "lamp", "tn0", d)]),
            Some("things[0]"),
        );
    }
    wrong_file(
        "air with dim",
        &h0(std::slice::from_ref(&r0), &[thing_json("tk0", "rk0", "air", "tn0", ", \"dim_from\": 1, \"dim_step\": 1")]),
        Some("things[0]"),
    );
    wrong_file(
        "thing in an unknown room",
        &h0(std::slice::from_ref(&r0), &[t0.clone(), thing_json("tk1", "rk9", "lamp", "tn1", "")]),
        Some("things[1]"),
    );
    wrong_file("room id twice", &h0(&[r0.clone(), room_json("rk0", "rn1")], &[]), None);
    wrong_file(
        "thing id twice",
        &h0(std::slice::from_ref(&r0), &[t0.clone(), thing_json("tk0", "rk0", "lamp", "tn1", "")]),
        None,
    );
    let many_rooms: Vec<String> = (0..65).map(|i| room_json(&format!("rk{i}"), "rn")).collect();
    wrong_file("65 rooms", &h0(&many_rooms, &[]), Some("rooms"));
    let many_things: Vec<String> = (0..257).map(|i| thing_json(&format!("tk{i}"), "rk0", "lamp", "tn", "")).collect();
    wrong_file("257 things", &h0(std::slice::from_ref(&r0), &many_things), Some("things"));
}

#[test]
fn signs_nobody_can_see_are_refused_and_real_names_are_read() {
    let mut signs: Vec<(&str, char)> = vec![
        ("soft hyphen", '\u{00AD}'),
        ("combining grapheme joiner", '\u{034F}'),
        ("arabic letter mark", '\u{061C}'),
        ("hangul choseong filler", '\u{115F}'),
        ("hangul jungseong filler", '\u{1160}'),
        ("khmer inherent aq", '\u{17B4}'),
        ("khmer inherent aa", '\u{17B5}'),
        ("mongolian vowel separator", '\u{180E}'),
        ("hangul filler", '\u{3164}'),
        ("zero width no-break space", '\u{FEFF}'),
        ("halfwidth hangul filler", '\u{FFA0}'),
        ("tab", '\t'),
        ("newline", '\n'),
        ("bell", '\u{7}'),
        ("NEL", '\u{85}'),
        ("no-break space", '\u{A0}'),
        ("line separator", '\u{2028}'),
        ("paragraph separator", '\u{2029}'),
    ];
    for (w, range) in [
        ("zero width signs", '\u{200B}'..='\u{200F}'),
        ("bidi controls", '\u{202A}'..='\u{202E}'),
        ("invisible operators", '\u{2060}'..='\u{206F}'),
        ("specials", '\u{FFF0}'..='\u{FFF8}'),
        ("shorthand controls", '\u{1BCA0}'..='\u{1BCA3}'),
        ("musical controls", '\u{1D173}'..='\u{1D17A}'),
        ("tag signs", '\u{E0000}'..='\u{E00FF}'),
        ("variation selectors", '\u{E01F0}'..='\u{E0FFF}'),
    ] {
        for c in range {
            signs.push((w, c));
        }
    }
    for (word, c) in &signs {
        let cp = *c as u32;
        let text = home_text("s9", &[room_json("rk0", &format!("namemark{c}x"))], &[]);
        let err = read_err(&text);
        assert!(!err.contains("namemark"), "{word} U+{cp:04X}: the sentence leaks the name: {err}");
    }
    let good: Vec<String> = vec![
        "Çiçek".into(),
        "Şeker".into(),
        "キッチン".into(),
        "台所".into(),
        "Lamp 😀".into(),
        "a b".into(),
        "n".repeat(60),
        "😀".repeat(60),
    ];
    for name in &good {
        read_ok(&home_text("s9", &[room_json("rk0", name)], &[]));
    }
}

#[test]
fn read_errors_say_which_of_the_three_and_hold_nothing_of_the_file() {
    let mut big = String::from("{\"site\": \"smark\", \"rooms\": [");
    for i in 0..1000 {
        if i > 0 {
            big.push_str(", ");
        }
        big.push_str(&room_json(&format!("rk{i}mark"), &"n".repeat(250)));
    }
    big.push_str("], \"things\": []}");
    assert!(big.len() > 262144, "the test file is only {} bytes", big.len());
    let e_big = read_err(&big);
    let e_cut = read_err("{\"site\": \"cutmark\", \"rooms\": [{\"id\": \"cutmark2\"");
    let e_twice = read_err("{\"site\": \"smark\", \"site\": \"twicemark\", \"rooms\": [], \"things\": []}");
    assert_ne!(e_big, e_cut);
    assert_ne!(e_big, e_twice);
    assert_ne!(e_cut, e_twice);
    for e in [&e_big, &e_cut, &e_twice] {
        for m in ["smark", "cutmark", "cutmark2", "twicemark", "rk0mark", "rk999mark"] {
            assert!(!e.contains(m), "the sentence leaks {m}: {e}");
        }
    }
    let deep = "{\"site\": \"s9\", \"rooms\": [], \"things\": [[[[[\"x\"]]]]]}".to_string();
    let long_text = format!(
        "{{\"site\": \"s9\", \"rooms\": [{{\"id\": \"txtmark\", \"name\": \"{}\"}}], \"things\": []}}",
        "n".repeat(5000)
    );
    let long_list = format!(
        "{{\"site\": \"s9\", \"rooms\": [{}], \"things\": []}}",
        (0..1025).map(|i| room_json(&format!("lm{i}mark"), "n")).collect::<Vec<_>>().join(", ")
    );
    let many_keys = format!(
        "{{\"site\": \"s9\", \"rooms\": [], \"things\": [], {}}}",
        (0..17).map(|i| format!("\"k{i}\": {i}")).collect::<Vec<_>>().join(", ")
    );
    for (w, t) in [
        ("too deep", &deep),
        ("a text too long", &long_text),
        ("a list too long", &long_list),
        ("too many keys", &many_keys),
    ] {
        let e = read_err(t);
        assert!(!e.contains("mark"), "{w}: the sentence leaks the file: {e}");
    }
}
