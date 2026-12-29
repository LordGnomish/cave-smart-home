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
    is_json.ok_or(Refusal::BadAnswer).map(|()| body)
}

fn read_line(stream: &mut impl BufRead) -> Result<Vec<u8>, Refusal> {
    let mut line = Vec::new();
    stream.read_until(b'\n', &mut line)?;
    line.ends_with(b"\n").ok_or(Refusal::CutOff).map(|()| line)
}

/// Adds so many bytes to the body.
fn read_piece(stream: &mut impl BufRead, size: u64, body: &mut Vec<u8>) -> Result<(), Refusal> {
    let start = body.len();
    (size <= (1024 * 1024 - start) as u64).ok_or(Refusal::TooLong)?;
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
    (read_line(stream)? == b"\r\n").ok_or(Refusal::BadAnswer)?;
    Ok(size > 0)
}

/// Gives the length of the body, or nothing if the body comes in chunks.
fn check_head(head: &[u8]) -> Result<Option<u64>, Refusal> {
    let mut space = [httparse::EMPTY_HEADER; 64];
    let mut parsed = httparse::Response::new(&mut space);
    (parsed.parse(head) == Ok(Complete(head.len()))).ok_or(Refusal::BadAnswer)?;
    (!matches!(parsed.code, Some(300..400))).ok_or(Refusal::Redirect)?;
    (parsed.code == Some(200)).ok_or(Refusal::OtherStatus)?;
    let mut headers = HashMap::new();
    for header in parsed.headers {
        let value = String::from_utf8_lossy(header.value).to_lowercase();
        headers.insert(header.name.to_lowercase(), value).is_none().ok_or(Refusal::HeaderTwice)?;
    }
    let value = |name: &str| headers.get(name).map_or("", String::as_str);
    let is_json = value("content-type").split(';').next() == Some("application/json");
    is_json.ok_or(Refusal::OtherContent)?;
    match (value("content-length"), value("transfer-encoding")) {
        ("", "chunked") => Ok(None),
        // parse() alone would take a plus too.
        (size, "") if !size.contains('+') => size.parse().map(Some).or(Err(Refusal::BadAnswer)),
        _ => Err(Refusal::BadAnswer),
    }
}
