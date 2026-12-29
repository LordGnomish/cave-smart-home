// SPDX-License-Identifier: Apache-2.0
//! Reads documents, one in a line, with the limits for a bridge. It prints a line for each: the reason why there is
//! none, or every value in its order as `key: what it is and how many are inside of it`. A key and a text are printed as
//! the numbers of their bytes to the base of 16, and a number is followed by its hundredths.

use json::{BRIDGE, Entry, Kind, hundredths, read};
use std::io::{self, BufRead};

fn bytes(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

fn shown(it: &Entry) -> String {
    let kind = match &it.kind {
        Kind::Number(number) => format!("{number} {:?}", hundredths(number)),
        Kind::Text(text) => format!("Text {}", bytes(text)),
        other => format!("{other:?}"),
    };
    format!("{}: {kind} {}", bytes(&it.key), it.inside)
}

fn main() -> io::Result<()> {
    for line in io::stdin().lock().split(b'\n') {
        match read(&line?, BRIDGE) {
            Ok(document) => println!("{}", document.iter().map(shown).collect::<Vec<_>>().join(", ")),
            Err(reason) => println!("{reason:?}"),
        }
    }
    Ok(())
}
