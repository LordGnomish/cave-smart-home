//! The answer of a bridge: a head, a body of at most 1 MiB, and in it one JSON document.

use crate::Refusal;
use httparse::Status::Complete;
use std::{collections::HashMap, io::BufRead};

/// Reads one answer up to its last byte.
pub fn read(stream: &mut impl BufRead) -> Result<Vec<u8>, Refusal> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.extend(read_line(stream)?);
    }
    let mut body = Vec::new();
    match check_head(&head)? {
        Some(length) => read_piece(stream, length, &mut body)?,
        None => while read_chunk(stream, &mut body)? {},
    }
    let is_json = serde_json::from_slice::<serde_json::Value>(&body).is_ok();
    if is_json { Ok(body) } else { Err(Refusal::BadAnswer) }
}

fn read_line(stream: &mut impl BufRead) -> Result<Vec<u8>, Refusal> {
    let mut line = Vec::new();
    stream.read_until(b'\n', &mut line)?;
    if line.ends_with(b"\n") { Ok(line) } else { Err(Refusal::CutOff) }
}

/// Adds so many bytes to the body.
fn read_piece(stream: &mut impl BufRead, size: u64, body: &mut Vec<u8>) -> Result<(), Refusal> {
    let start = body.len();
    if size > (1024 * 1024 - start) as u64 {
        return Err(Refusal::TooLong);
    }
    body.resize(start + size as usize, 0);
    Ok(stream.read_exact(&mut body[start..])?)
}

/// Adds the next chunk to the body. The last one is empty, and no more headers may follow it.
fn read_chunk(stream: &mut impl BufRead, body: &mut Vec<u8>) -> Result<bool, Refusal> {
    let line = read_line(stream)?;
    let size = match httparse::parse_chunk_size(&line) {
        // httparse takes a line without a number for a zero.
        Ok(Complete((_, size))) if line[0].is_ascii_hexdigit() => size,
        _ => return Err(Refusal::BadAnswer),
    };
    read_piece(stream, size, body)?;
    if read_line(stream)? == b"\r\n" { Ok(size > 0) } else { Err(Refusal::BadAnswer) }
}

/// Gives the length of the body, or nothing if the body comes in chunks.
fn check_head(head: &[u8]) -> Result<Option<u64>, Refusal> {
    let mut space = [httparse::EMPTY_HEADER; 64];
    let mut parsed = httparse::Response::new(&mut space);
    if parsed.parse(head) != Ok(Complete(head.len())) {
        return Err(Refusal::BadAnswer);
    }
    match parsed.code {
        Some(200) => {}
        Some(300..400) => return Err(Refusal::Redirect),
        _ => return Err(Refusal::OtherStatus),
    }
    let mut headers = HashMap::new();
    for header in parsed.headers {
        let value = String::from_utf8_lossy(header.value).to_lowercase();
        if headers.insert(header.name.to_lowercase(), value).is_some() {
            return Err(Refusal::HeaderTwice);
        }
    }
    let value = |name: &str| headers.get(name).map_or("", String::as_str);
    if value("content-type").split(';').next() != Some("application/json") {
        return Err(Refusal::OtherContent);
    }
    match (value("content-length"), value("transfer-encoding")) {
        ("", "chunked") => Ok(None),
        (length, "") => length.parse().map(Some).or(Err(Refusal::BadAnswer)),
        _ => Err(Refusal::BadAnswer),
    }
}
