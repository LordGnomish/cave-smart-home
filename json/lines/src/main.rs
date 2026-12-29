// SPDX-License-Identifier: Apache-2.0
//! Reads documents, one in a line, and prints a line for each: the reason why there is none, or its values in their
//! order as `key: what it is and how many are inside of it`. A key and a text are shown as the list of their bytes, and
//! a number is followed by its hundredths.

use json::{BRIDGE, Entry, Kind, hundredths, read};
use std::io::{self, BufRead};

fn shown(it: &Entry) -> String {
    let what = match &it.kind {
        Kind::Number(number) => format!("{number} {:?}", hundredths(number)),
        Kind::Text(text) => format!("Text {:?}", text.as_bytes()),
        other => format!("{other:?}"),
    };
    format!("{:?}: {what} {}", it.key.as_bytes(), it.inside)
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
