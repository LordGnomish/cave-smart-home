// Rattle Rust dialect synthetic-only Protect normalized policy, no network/device API.
// Parser adapted from audited Rattle stdio fixture e91710219f12047176238ae34b0909d6263d47dc.
use std::io::{self, Read, Write};
const MAX_LINE: usize=8192;
const MAX_DEPTH: usize=8;
const MAX_MEMBERS: usize=32;
const MAX_NODES: usize=4096;
enum Value {
    Null,
    Boolean(bool),
    Number(Vec<u8>),
    Text(Vec<u8>),
    Array,
    Object(Vec<(Vec<u8>, Value)>),
}
#[derive(Clone, Copy)]
enum JsonError { Parse, Limit, Duplicate }
struct Parser<'a> {
    text: &'a [u8],
    at: usize,
    nodes: usize,
}
impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        if self.at < self.text.len() { Some(self.text[self.at]) } else { None }
    }
    fn take(&mut self) -> Result<u8, JsonError> {
        match self.peek() {
            Some(b) => { self.at += 1; Ok(b) }
            None => Err(JsonError::Parse),
        }
    }
    fn ws(&mut self) {
        while let Some(b) = self.peek() {
            if b == b' ' || b == b'\t' || b == b'\n' || b == b'\r' { self.at += 1; }
            else { break; }
        }
    }
    fn accept(&mut self, want: u8) -> bool {
        if self.peek() == Some(want) { self.at += 1; true } else { false }
    }
    fn expect(&mut self, want: u8) -> Result<(), JsonError> {
        if self.accept(want) { Ok(()) } else { Err(JsonError::Parse) }
    }
    fn word(&mut self, word: &[u8]) -> Result<(), JsonError> {
        for b in word { self.expect(*b)?; }
        Ok(())
    }
    fn hex4(&mut self) -> Result<u32, JsonError> {
        let mut n: u32 = 0;
        for _ in 0..4 {
            let b = self.take()?;
            let d = if b >= b'0' && b <= b'9' { b - b'0' }
                else if b >= b'a' && b <= b'f' { b - b'a' + 10 }
                else if b >= b'A' && b <= b'F' { b - b'A' + 10 }
                else { return Err(JsonError::Parse); };
            n = n * 16 + d as u32;
        }
        Ok(n)
    }
    fn string(&mut self) -> Result<Vec<u8>, JsonError> {
        self.expect(b'"')?;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let b = self.take()?;
            if b == b'"' { return Ok(out); }
            if b < 0x20 { return Err(JsonError::Parse); }
            if b != b'\\' { out.push(b); continue; }
            match self.take()? {
                b'"' => out.push(b'"'),
                b'\\' => out.push(b'\\'),
                b'/' => out.push(b'/'),
                b'b' => out.push(8),
                b'f' => out.push(12),
                b'n' => out.push(10),
                b'r' => out.push(13),
                b't' => out.push(9),
                b'u' => {
                    let mut cp = self.hex4()?;
                    if cp >= 0xd800 && cp <= 0xdbff {
                        self.expect(b'\\')?;
                        self.expect(b'u')?;
                        let low = self.hex4()?;
                        if low < 0xdc00 || low > 0xdfff { return Err(JsonError::Parse); }
                        cp = 0x10000 + (cp - 0xd800) * 1024 + (low - 0xdc00);
                    } else if cp >= 0xdc00 && cp <= 0xdfff {
                        return Err(JsonError::Parse);
                    }
                    append_utf8(&mut out, cp);
                }
                _ => return Err(JsonError::Parse),
            }
        }
    }
    fn digits(&mut self) -> bool {
        let start = self.at;
        while let Some(b) = self.peek() {
            if !digit(b) { break; }
            self.at += 1;
        }
        self.at != start
    }
    fn number(&mut self) -> Result<Value, JsonError> {
        let start = self.at;
        self.accept(b'-');
        if self.accept(b'0') {
            if let Some(b) = self.peek() {
                if digit(b) { return Err(JsonError::Parse); }
            }
        } else if !self.digits() {
            return Err(JsonError::Parse);
        }
        if self.accept(b'.') && !self.digits() { return Err(JsonError::Parse); }
        if self.accept(b'e') || self.accept(b'E') {
            if !self.accept(b'+') { self.accept(b'-'); }
            if !self.digits() { return Err(JsonError::Parse); }
        }
        Ok(Value::Number(self.text[start..self.at].to_vec()))
    }
    fn value(&mut self, depth: usize) -> Result<Value, JsonError> {
        if depth > MAX_DEPTH || self.nodes >= MAX_NODES { return Err(JsonError::Limit); }
        self.nodes += 1;
        self.ws();
        match self.peek() {
            Some(b'n') => { self.word(b"null")?; Ok(Value::Null) }
            Some(b't') => { self.word(b"true")?; Ok(Value::Boolean(true)) }
            Some(b'f') => { self.word(b"false")?; Ok(Value::Boolean(false)) }
            Some(b'"') => Ok(Value::Text(self.string()?)),
            Some(b'[') => {
                self.expect(b'[')?; self.ws();
                let mut count = 0;
                if self.accept(b']') { return Ok(Value::Array); }
                loop {
                    if count >= MAX_MEMBERS { return Err(JsonError::Limit); }
                    let _ = self.value(depth + 1)?;
                    count += 1;
                    self.ws();
                    if self.accept(b']') { return Ok(Value::Array); }
                    self.expect(b',')?; self.ws();
                }
            }
            Some(b'{') => {
                self.expect(b'{')?; self.ws();
                let mut fields: Vec<(Vec<u8>, Value)> = Vec::new();
                if self.accept(b'}') { return Ok(Value::Object(fields)); }
                loop {
                    if fields.len() >= MAX_MEMBERS { return Err(JsonError::Limit); }
                    let key = self.string()?;
                    for entry in &fields {
                        if entry.0 == key { return Err(JsonError::Duplicate); }
                    }
                    self.ws(); self.expect(b':')?;
                    let value = self.value(depth + 1)?;
                    fields.push((key,value));
                    self.ws();
                    if self.accept(b'}') { return Ok(Value::Object(fields)); }
                    self.expect(b',')?; self.ws();
                }
            }
            Some(b) if b == b'-' || digit(b) => self.number(),
            _ => Err(JsonError::Parse),
        }
    }
}
fn digit(b: u8) -> bool { b >= b'0' && b <= b'9' }
fn append_utf8(out: &mut Vec<u8>, cp: u32) {
    if cp < 0x80 { out.push(cp as u8); }
    else if cp < 0x800 {
        out.push((0xc0 | (cp >> 6)) as u8);
        out.push((0x80 | (cp & 0x3f)) as u8);
    } else if cp < 0x10000 {
        out.push((0xe0 | (cp >> 12)) as u8);
        out.push((0x80 | ((cp >> 6) & 0x3f)) as u8);
        out.push((0x80 | (cp & 0x3f)) as u8);
    } else {
        out.push((0xf0 | (cp >> 18)) as u8);
        out.push((0x80 | ((cp >> 12) & 0x3f)) as u8);
        out.push((0x80 | ((cp >> 6) & 0x3f)) as u8);
        out.push((0x80 | (cp & 0x3f)) as u8);
    }
}
fn utf8_ok(bytes: &[u8]) -> bool {
    let mut at = 0;
    while at < bytes.len() {
        let lead = bytes[at];
        at += 1;
        if lead < 0x80 { continue; }
        let (remaining, lo, hi) = if lead >= 0xc2 && lead <= 0xdf { (1,0x80,0xbf) }
            else if lead == 0xe0 { (2,0xa0,0xbf) }
            else if lead >= 0xe1 && lead <= 0xec { (2,0x80,0xbf) }
            else if lead == 0xed { (2,0x80,0x9f) }
            else if lead >= 0xee && lead <= 0xef { (2,0x80,0xbf) }
            else if lead == 0xf0 { (3,0x90,0xbf) }
            else if lead >= 0xf1 && lead <= 0xf3 { (3,0x80,0xbf) }
            else if lead == 0xf4 { (3,0x80,0x8f) }
            else { return false; };
        if bytes.len() - at < remaining { return false; }
        let first = bytes[at];
        if first < lo || first > hi { return false; }
        for i in 1..remaining {
            let b = bytes[at+i];
            if b < 0x80 || b > 0xbf { return false; }
        }
        at += remaining;
    }
    true
}
fn decode(bytes: &[u8]) -> Result<Value, JsonError> {
    if bytes.len() > MAX_LINE { return Err(JsonError::Limit); }
    if !utf8_ok(bytes) { return Err(JsonError::Parse); }
    let mut p = Parser { text: bytes, at: 0, nodes: 0 };
    let value = p.value(0)?;
    p.ws();
    if p.at != bytes.len() { return Err(JsonError::Parse); }
    Ok(value)
}
fn get<'a>(v: &'a Value, key: &[u8]) -> Option<&'a Value> {
    if let Value::Object(fields) = v {
        for entry in fields {
            if entry.0.as_slice() == key { return Some(&entry.1); }
        }
    }
    None
}
fn allowed(v: &Value, names: &[&[u8]]) -> bool {
    if let Value::Object(fields) = v {
        for entry in fields {
            let mut found = false;
            for name in names {
                if entry.0.as_slice() == *name { found = true; break; }
            }
            if !found { return false; }
        }
        true
    } else { false }
}
fn integer(bytes: &[u8]) -> Option<i64> {
    if bytes.is_empty() { return None; }
    let negative = bytes[0] == b'-';
    let mut at = if negative { 1 } else { 0 };
    if at == bytes.len() { return None; }
    let mut n: i64 = 0;
    // Negative accumulation allows the signed minimum without overflowing.
    while at < bytes.len() {
        let b = bytes[at];
        if !digit(b) { return None; }
        n = n.checked_mul(10)?.checked_sub((b-b'0') as i64)?;
        at += 1;
    }
    if negative { Some(n) } else { n.checked_neg() }
}

fn exact(v: &Value, names: &[&[u8]]) -> bool {
    if let Value::Object(fields)=v {
        fields.len()==names.len() && allowed(v,names)
    } else { false }
}
fn txt<'a>(v: &'a Value,k: &[u8]) -> &'a [u8] {
    match get(v,k) {
        Some(Value::Text(s)) => s.as_slice(),
        _ => b"",
    }
}
fn is_text(v: &Value,k: &[u8]) -> bool {
    matches!(get(v,k),Some(Value::Text(_)))
}
fn int(v: &Value,k: &[u8]) -> i64 {
    match get(v,k) {
        Some(Value::Number(s)) => match integer(s.as_slice()) {
            Some(n) => n,
            None => -1,
        },
        _ => -1,
    }
}
fn boolean(v: &Value,k: &[u8]) -> bool {
    match get(v,k) {
        Some(Value::Boolean(b)) => *b,
        _ => false,
    }
}
fn is_bool(v: &Value,k: &[u8]) -> bool {
    matches!(get(v,k),Some(Value::Boolean(_)))
}
fn event_kind(v: &[u8]) -> bool {
    v==b"motion" || v==b"person" || v==b"vehicle"
}
fn is_status(v: &[u8]) -> bool {
    v==b"connected" || v==b"connecting" || v==b"disconnected"
}
fn decide(v: &Value) -> i64 {
    if !exact(v,&[b"source",b"context",b"record"]) || txt(v,b"source")!=b"synthetic-protect-v1" { return 1; }
    let ctx=match get(v,b"context") { Some(x)=>x, None=>return 1 };
    let rec=match get(v,b"record") { Some(x)=>x, None=>return 1 };
    if !exact(ctx,&[b"source_verified",b"scope_allowed",b"privacy_allowed",b"stream_healthy",b"capability_enabled",b"now_ms",b"camera",b"last_sequence",b"previous_id",b"previous_camera",b"previous_kind",b"previous_start_ms",b"previous_open"]) { return 1; }
    if !exact(rec,&[b"operation",b"camera",b"sequence",b"observed_ms",b"state",b"kind",b"event_id",b"start_ms",b"end_ms"]) { return 1; }
    let bool_keys: &[&[u8]]=&[b"source_verified",b"scope_allowed",b"privacy_allowed",b"stream_healthy",b"capability_enabled",b"previous_open"];
    for k in bool_keys { if !is_bool(ctx,*k) { return 1; } }
    let ctx_num: &[&[u8]]=&[b"now_ms",b"camera",b"last_sequence",b"previous_id",b"previous_camera",b"previous_start_ms"];
    for k in ctx_num { if int(ctx,*k)<0 { return 1; } }
    if !is_text(ctx,b"previous_kind") { return 1; }
    let rec_num: &[&[u8]]=&[b"camera",b"sequence",b"observed_ms",b"event_id",b"start_ms",b"end_ms"];
    for k in rec_num { if int(rec,*k)<0 { return 1; } }
    let rec_text: &[&[u8]]=&[b"operation",b"state",b"kind"];
    for k in rec_text { if !is_text(rec,*k) { return 1; } }
    // Fixtures inject trusted facts for this pure policy; production must not trust raw fields.
    if !boolean(ctx,b"source_verified") || !boolean(ctx,b"scope_allowed") || !boolean(ctx,b"privacy_allowed") || !boolean(ctx,b"stream_healthy") { return 2; }
    let camera=int(rec,b"camera");
    if (camera!=1 && camera!=2) || camera!=int(ctx,b"camera") { return 3; }
    let now=int(ctx,b"now_ms");
    let seen=int(rec,b"observed_ms");
    if now<=0 || seen<=0 || seen>now || now-seen>30000 { return 4; }
    let previous_id=int(ctx,b"previous_id");
    let previous_camera=int(ctx,b"previous_camera");
    let previous_kind=txt(ctx,b"previous_kind");
    let previous_start=int(ctx,b"previous_start_ms");
    if previous_id==0 {
        if previous_camera!=0 || previous_kind!=b"none" || previous_start!=0 || boolean(ctx,b"previous_open") { return 1; }
    } else {
        if previous_id>1000000000 || (previous_camera!=1 && previous_camera!=2) || !event_kind(previous_kind) || previous_start<=0 || previous_start>now { return 1; }
    }
    let seq=int(rec,b"sequence");
    let last=int(ctx,b"last_sequence");
    if seq<=0 || seq<=last || seq-last!=1 { return 5; }
    let op=txt(rec,b"operation");
    let kind=txt(rec,b"kind");
    let state=txt(rec,b"state");
    let id=int(rec,b"event_id");
    let start=int(rec,b"start_ms");
    let end=int(rec,b"end_ms");
    if op==b"status" {
        if !is_status(state) || kind!=b"none" || id!=0 || start!=0 || end!=0 { return 6; }
        return 0;
    }
    if op!=b"add" && op!=b"update" { return 6; }
    if state!=b"unknown" || !event_kind(kind) || !boolean(ctx,b"capability_enabled") || id<=0 || id>1000000000 { return 6; }
    if start<=0 || start>seen || (end!=0 && (end<start || end>seen)) { return 4; }
    let prev=int(ctx,b"previous_id");
    if op==b"add" {
        if prev!=0 || end!=0 { return 7; }
        if seen-start>120000 { return 4; }
    } else {
        if prev!=id || camera!=int(ctx,b"previous_camera") || kind!=txt(ctx,b"previous_kind") || start!=int(ctx,b"previous_start_ms") || !boolean(ctx,b"previous_open") || end==0 { return 7; }
        if seen-end>120000 { return 4; }
    }
    0
}
fn result(code: i64) -> String {
    format!(r#"{{"decision":{}}}"#,code)
}
fn handle(bytes: &[u8]) -> String {
    match decode(bytes) {
        Ok(v) => result(decide(&v)),
        Err(_) => result(1),
    }
}
fn emit<W: Write>(w: &mut W,line: &str) -> io::Result<()> {
    w.write_all(line.as_bytes())?;
    w.write_all(b"\n")?;
    w.flush()
}
fn serve<R: Read,W: Write>(input: &mut R,output: &mut W) -> io::Result<()> {
    let mut chunk=[0u8;8192];
    let mut line: Vec<u8>=Vec::with_capacity(MAX_LINE);
    let mut overflow=false;
    loop {
        let n=input.read(&mut chunk)?;
        if n==0 {
            if overflow || !line.is_empty() { emit(output,&result(1))?; }
            return Ok(());
        }
        for i in 0..n {
            let b=chunk[i];
            if b==b'\n' {
                if overflow { emit(output,&result(1))?; }
                else { emit(output,&handle(&line))?; }
                line.clear();
                overflow=false;
            } else if !overflow {
                if line.len()==MAX_LINE { overflow=true; line.clear(); }
                else { line.push(b); }
            }
        }
    }
}
fn main() {
    let mut input=io::stdin().lock();
    let mut output=io::stdout().lock();
    if serve(&mut input,&mut output).is_err() { panic!("fixture stdio error"); }
}
