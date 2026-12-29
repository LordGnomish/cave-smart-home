// Made from json/src/tests.rs by scripts/plain_rust.py. Change that file, not this one.
// SPDX-License-Identifier: Apache-2.0

use super::{Reason::*, *};

/// These are 300 bytes.
const EXAMPLE: &str = r#"{"errors" : [], "data" : [ {"id":"lamp-1","on":{"on":true},"dimming":{"brightness":42.50,"low":0.2000},
"color":null},{"id":"l\u0061mp-2","on":{"on":false},"dimming":{"brightness":-1.5E+2,"low":0},
"name":"K\u00fcche \ud83d\ude00 \"oben\"\\\/\b\f\n\r\t"},[[ ],{ }, [ [1,2],{"a":{"b":[3]}}]], "€" ]}"#;

const SMALL: Limits = Limits { bytes: 20, deep: 2, values: 4, in_a_list: 2, keys: 1, in_a_text: 1 };

fn why(document: &str) -> Option<Reason> { read(document.as_bytes(), BRIDGE).err() }
fn list(values: usize) -> String { format!("[{}]", vec!["0"; values].join(",")) }
fn deep(times: usize, inside: &str) -> String { "[".repeat(times) + inside + &"]".repeat(times) }

/// Each value with its key, and how many are inside of it.
fn all(document: &str) -> Vec<String> {
    read(document.as_bytes(), BRIDGE).unwrap().iter().map(|it| format!("{} {:?} {}", it.key, it.kind, it.inside)).collect()
}

/// Each example is what is asked, and what the answer has to be.
macro_rules! examples {
    ($($name:ident: $($asked:expr => $answer:expr),+;)+) => { $(#[test] fn $name() { $(assert_eq!($asked, $answer);)+ })+ };
}

examples! {
    what_is_right_is_read_as_it_was_written:
        all(r#" { "a" : [ 1.50 , -0 , 2E-3 ] , "b\u0063" : { "" : "" } , "d" : [ [ ] , { } ] , "e" : null } "#) => [
            " Object 10", "a List 3", " Number(\"1.50\") 0", " Number(\"-0\") 0", " Number(\"2E-3\") 0", "bc Object 1",
            " Text(\"\") 0", "d List 2", " List 0", " Object 0", "e Null 0"],
        all(r#""\"\\\/\b\f\n\r\t\u00e9\ud83d\uDE00é😀""#) => [format!(" Text({:?}) 0", "\"\\/\u{8}\u{c}\n\r\té😀é😀")],
        ["true", "\tfalse\r\n", "0", "10", "0.0e0", "1e+5", "\"\u{7f}\"", r#""\u0000""#].map(why) => [None; 8];
    a_document_that_is_cut_off_at_every_single_place:
        (EXAMPLE.len(), why(EXAMPLE)) => (300, None),
        (0..300).all(|end| read(&EXAMPLE.as_bytes()[..end], BRIDGE).err() == Some(NoJson)) => true;
    a_list_in_a_list_100000_deep:
        [deep(100_000, ""), "[".repeat(100_000)].map(|it| why(&it)) => [Some(TooMuch); 2];
    one_byte_more:
        [1_048_575, 1_048_576].map(|spaces| why(&(" ".repeat(spaces) + "1"))) => [None, Some(TooMuch)];
    one_value_more:
        [998, 999].map(|last| why(&format!("[{}{}]", (list(999) + ",").repeat(199), list(last)))) => [None, Some(TooMuch)];
    one_key_more:
        [64, 65].map(|keys| (0..keys).map(|key| format!("\"{key}\":0")).collect::<Vec<_>>().join(","))
        .map(|keys| why(&format!("{{{keys}}}"))) => [None, Some(TooMuch)];
    one_more_in_a_list:
        [1_024, 1_025].map(|values| why(&list(values))) => [None, Some(TooMuch)];
    one_deeper:
        [12, 13].map(|times| why(&deep(times, ""))) => [None, Some(TooMuch)],
        [11, 12].map(|times| why(&deep(times, r#"{"a":1}"#))) => [None, Some(TooMuch)],
        read(deep(255, "1").as_bytes(), Limits { deep: 255, ..BRIDGE }).err() => None;
    one_byte_more_in_a_text_and_in_a_key:
        [4_096, 4_097].map(|bytes| why(&format!("\"{}\"", "a".repeat(bytes)))) => [None, Some(TooMuch)],
        [4_096, 4_097].map(|times| why(&format!("{{\"{}\":0}}", "\\u0061".repeat(times)))) => [None, Some(TooMuch)],
        ["", "a"].map(|more| why(&format!("\"{}{more}\"", "é".repeat(2_048)))) => [None, Some(TooMuch)];
    the_limits_are_those_that_are_handed_in:
        ["[[1],{}]", "[1,1]", r#"{"a":"a"}"#, "1                   "].map(|it| read(it.as_bytes(), SMALL).err()) => [None; 4],
        ["[[[]]]", "[[1,1],1]", "[1,1,1]", r#"{"a":1,"b":1}"#, "\"ab\"", r#"{"ab":1}"#, "1                    "]
            .map(|it| read(it.as_bytes(), SMALL).err()) => [Some(TooMuch); 7];
    the_same_key_twice_with_an_escape_and_without:
        [r#"{"a":1,"\u0061":2}"#, r#"{"\u0061":[{}],"b":2,"a":1}"#, r#"[{"a":{"b":1,"b":1}}]"#].map(why) => [Some(KeyTwice); 3],
        [r#"{"a":{"a":1},"b":{"a":1}}"#, r#"[{"a":1},{"a":1}]"#, r#"{"a":1,"A":1}"#].map(why) => [None; 3];
    two_documents_and_anything_else_after_the_end:
        ["{} {}", "1 2", "[][]", "null,", "[]]", "{}x", "true false", "\"\"\""].map(why) => [Some(NoJson); 8];
    half_of_a_pair_and_a_pair_in_the_wrong_order:
        [r#""\ud800""#, r#""\udc00""#, r#""\udc00\ud800""#, r#""\ud800\u0061""#, r#""\ud800\ud800""#, r#""\ud83dde00""#]
            .map(why) => [Some(NoJson); 6];
    a_byte_0xff_an_overlong_slash_and_a_surrogate_as_three_bytes:
        [&b"\"\xff\""[..], b"\"\xc0\xaf\"", b"\"\xed\xa0\x80\"", b"1\xff"].map(|it| read(it, BRIDGE).err()) => [Some(NoJson); 4];
    what_is_no_number:
        ["01", "1.", ".5", "+1", "1e", "-", "NaN", "Infinity", "-Infinity", "-01", "1.e1", "1e+", "0x1", "1\u{663}"]
        .map(why) => [Some(NoJson); 14];
    a_control_character_and_what_else_is_no_text:
        ["\"\n\"", "\"\t\"", "\"\0\"", "\"\u{1f}\"", "\"a", "\"\\", r#""\x""#, r#""\u12""#, r#""\u12g4""#,
            r#""\u123é""#, r#""\u+123""#, "'a'"].map(why) => [Some(NoJson); 12];
    a_comma_too_many_a_comment_and_a_mark_of_the_byte_order:
        ["[1,]", "[,1]", "[1,,2]", "[,]", "{\"a\":1,}", "{,}", "[1 2]", "{\"a\" 1}", "{\"a\"}", "{a:1}", "{1:1}",
            "/**/1", "1//", "[1#\n]", "\u{feff}1", "", " ", "[1}", "{\"a\":1]", "nul", "True", "\u{a0}1"]
            .map(why) => [Some(NoJson); 22];
    hundredths_are_exact_and_a_half_goes_up:
        ["42.5", "0.394", "100", "0.005", "0.0049999", "42949672.95", "42949672.954", "0.395", "7.995", "1.05", "-0", "-0.00"]
            .map(hundredths) => [4_250, 39, 10_000, 1, 0, u32::MAX, u32::MAX, 40, 800, 105, 0, 0].map(Some),
        ["0.00", "7.004", "7.005"].map(|it| hundredths(&(it.to_string() + &"9".repeat(3_996)))) => [Some(1), Some(700), Some(701)];
    no_hundredths_below_zero_with_an_exponent_and_of_what_does_not_fit:
        ["42949672.96", "42949672.955", "1e2", "1.2345e1", "0E0", "-1", "-0.001"].map(hundredths) => [None; 7],
        // With these a sum would run over in 64 bits.
        ["2305843009213693960", "18446744073709552", "18446744073709551.615"].map(hundredths) => [None; 3],
        ["", "1.", ".5", "01", "+1", "1.2.3", "1 ", "a", &"1".repeat(4_000)].map(hundredths) => [None; 9];
}

#[test]
fn a_key_that_is_not_there_and_one_that_holds_another_kind() {
    let document = read(br#"{"a":{"b":1,"c":[1,[2,3],"x"]},"b":true,"":"","n":null}"#, BRIDGE).unwrap();
    let (whole, _) = first(&document).unwrap();
    let [object, truth, empty, null] = ["a", "b", "", "n"].map(|key| whole.key(key).unwrap());
    let list = object.key("c").unwrap();
    let [one, inner, last] = [0, 1, 2].map(|place| list.place(place).unwrap());
    assert_eq!((truth.truth(), empty.text(), last.text()), (Some(true), Some(""), Some("x")));
    assert_eq!((one.number(), inner.place(1).unwrap().number()), (Some("1"), Some("3")));
    assert!([object, truth, one, list, null].iter().all(|it| it.text().is_none()));
    assert!([object, truth, empty, list, null].iter().all(|it| it.number().is_none()));
    assert!([object, one, empty, list, null].iter().all(|it| it.truth().is_none()));
    assert!([object, truth, one, empty, null].iter().all(|it| it.place(0).is_none()));
    assert!([truth, one, empty, list, null].iter().all(|it| it.key("").is_none()));
    assert!(whole.key("c").is_none() && object.key("a").is_none() && list.place(3).is_none() && inner.place(usize::MAX).is_none());
}
