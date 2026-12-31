//! The forms of the small texts that the parts of the door hand to each other. None of these functions says anything
//! about what stands behind such a text.

use sha2::{Digest, Sha256};

/// 32 bytes of chance in base64url without `=`: the word of a session, of a ticket or of a link. It is only ever compared
/// as a text. So one that no 32 bytes have is a word that nobody has made.
pub fn is_word(text: &str) -> bool {
    text.len() == 43 && text.bytes().all(is_base64url)
}

/// The SHA-256 of a text, in small hex signs. The house remembers the mark of a word and never the word.
pub fn mark(text: &str) -> String {
    Sha256::digest(text).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn is_mark(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|sign| matches!(sign, b'0'..=b'9' | b'a'..=b'f'))
}

/// What stands on both screens, so that two people can compare it.
pub fn are_digits(text: &str) -> bool {
    text.len() == 6 && text.bytes().all(|sign| sign.is_ascii_digit())
}

/// The id of a passkey: 1 to 128 bytes in base64url without `=`. Only the one text counts that such bytes have.
pub fn is_key_id(text: &str) -> bool {
    // The last sign holds bits that belong to no byte any more. They are 0.
    let ends_right = match text.len() % 4 {
        0 => true,
        2 => text.ends_with(['A', 'Q', 'g', 'w']),
        3 => text.ends_with(['A', 'E', 'I', 'M', 'Q', 'U', 'Y', 'c', 'g', 'k', 'o', 's', 'w', '0', '4', '8']),
        _ => false,
    };
    (2..=171).contains(&text.len()) && text.bytes().all(is_base64url) && ends_right
}

/// What the library for passkeys wants to have back of a key, as a text of the book.
pub fn is_passkey(text: &str) -> bool {
    (1..=2048).contains(&text.len()) && text.bytes().all(|sign| matches!(sign, b' '..=b'~'))
}

fn is_base64url(sign: u8) -> bool {
    sign.is_ascii_alphanumeric() || matches!(sign, b'-' | b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

    /// The rule of base64url, written once more and slowly.
    fn base64url(bytes: &[u8]) -> String {
        let bits: String = bytes.iter().map(|byte| format!("{byte:08b}")).collect();
        let six = |bits: &[u8]| usize::from_str_radix(&format!("{:0<6}", str::from_utf8(bits).unwrap()), 2).unwrap();
        bits.as_bytes().chunks(6).map(|bits| char::from(SIGNS.as_bytes()[six(bits)])).collect()
    }

    #[test]
    fn exactly_the_texts_of_1_to_128_bytes_are_ids_of_a_key() {
        for length in 0..=130_usize {
            for byte in [0, 0x55, 0xfb, 0xff] {
                let text = base64url(&vec![byte; length]);
                assert_eq!(is_key_id(&text), (1..=128).contains(&length), "{length} bytes: {text}");
                assert!(!is_key_id(&format!("{text}=")), "{length} bytes and =");
            }
        }
        // All texts of two and of three signs: as many count as there are rows of one and of two bytes.
        let two = SIGNS.chars().flat_map(|one| SIGNS.chars().map(move |two| format!("{one}{two}"))).collect::<Vec<_>>();
        let three = two.iter().flat_map(|two| SIGNS.chars().map(move |three| format!("{two}{three}")));
        assert_eq!(
            (two.iter().filter(|text| is_key_id(text)).count(), three.filter(|text| is_key_id(text)).count()),
            (256, 65_536)
        );
        for text in ["", "A", "AAAAA", "A+==", "AA/A", "AA A", "AAşA", "AA\nA"] {
            assert!(!is_key_id(text), "{text:?}");
        }
    }

    #[test]
    fn words_marks_and_digits_have_one_length_and_no_other_sign() {
        let every_other =
            |right: fn(char) -> bool| (0..=0x17f).filter_map(char::from_u32).filter(move |sign| !right(*sign));
        let word: fn(char) -> bool = |sign| SIGNS.contains(sign);
        let mark: fn(char) -> bool = |sign| "0123456789abcdef".contains(sign);
        let digits: fn(char) -> bool = |sign| "0123456789".contains(sign);
        for (name, is_right, length, right) in [
            ("word", is_word as fn(&str) -> bool, 43, word),
            ("mark", is_mark, 64, mark),
            ("digits", are_digits, 6, digits),
        ] {
            for sign in SIGNS.chars().filter(|sign| right(*sign)) {
                assert!(is_right(&sign.to_string().repeat(length)), "{name}: {sign}");
            }
            assert!(
                !is_right(&"0".repeat(length - 1)) && !is_right(&"0".repeat(length + 1)) && !is_right(""),
                "{name}"
            );
            for sign in every_other(right) {
                let bytes = sign.len_utf8();
                for text in
                    [format!("{}{sign}", "0".repeat(length - 1)), format!("{sign}{}", "0".repeat(length - bytes))]
                {
                    assert!(!is_right(&text), "{name}: {sign:?}");
                }
            }
        }
    }
}
