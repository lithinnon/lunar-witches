//! Event-driven Niri event-stream listener for Steam game hint toasts.
//!
//! Connects directly to `$NIRI_SOCKET` via Unix domain socket, sends `"EventStream"\n`,
//! blocks on `BufReader::read_line` (zero polling, zero GC, zero `unsafe`), and spawns
//! `niri-steam-hint-toast` once per newly opened `steam_app_*` window.

use std::collections::{HashMap, HashSet};
use std::env;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

const TOAST_BIN: &str = env!("TOAST_BIN");

#[derive(Debug)]
enum Json {
    Null,
    Bool(bool),
    Num(u64),
    Str(String),
    Arr(Vec<Json>),
    Obj(HashMap<String, Json>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.get(key),
            _ => None,
        }
    }
    fn as_u64(&self) -> Option<u64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self { b: s.as_bytes(), i: 0 }
    }
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.b.get(self.i).copied()
    }
    fn parse_val(&mut self) -> Option<Json> {
        match self.peek()? {
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b'"' => self.parse_str().map(Json::Str),
            b't' => {
                if self.b.get(self.i..self.i + 4) == Some(b"true") {
                    self.i += 4;
                    Some(Json::Bool(true))
                } else {
                    None
                }
            }
            b'f' => {
                if self.b.get(self.i..self.i + 5) == Some(b"false") {
                    self.i += 5;
                    Some(Json::Bool(false))
                } else {
                    None
                }
            }
            b'n' => {
                if self.b.get(self.i..self.i + 4) == Some(b"null") {
                    self.i += 4;
                    Some(Json::Null)
                } else {
                    None
                }
            }
            b'-' | b'0'..=b'9' => self.parse_num(),
            _ => None,
        }
    }
    fn parse_obj(&mut self) -> Option<Json> {
        self.i += 1; // '{'
        let mut map = HashMap::new();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Some(Json::Obj(map));
        }
        loop {
            if self.peek() != Some(b'"') {
                return None;
            }
            let k = self.parse_str()?;
            if self.peek() != Some(b':') {
                return None;
            }
            self.i += 1;
            let v = self.parse_val()?;
            map.insert(k, v);
            match self.peek()? {
                b',' => self.i += 1,
                b'}' => {
                    self.i += 1;
                    return Some(Json::Obj(map));
                }
                _ => return None,
            }
        }
    }
    fn parse_arr(&mut self) -> Option<Json> {
        self.i += 1; // '['
        let mut out = Vec::new();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Some(Json::Arr(out));
        }
        loop {
            out.push(self.parse_val()?);
            match self.peek()? {
                b',' => self.i += 1,
                b']' => {
                    self.i += 1;
                    return Some(Json::Arr(out));
                }
                _ => return None,
            }
        }
    }
    fn parse_str(&mut self) -> Option<String> {
        self.i += 1; // '"'
        let mut out = String::new();
        while self.i < self.b.len() {
            let start = self.i;
            while self.i < self.b.len() && self.b[self.i] != b'"' && self.b[self.i] != b'\\' {
                self.i += 1;
            }
            if self.i > start {
                let slice = std::str::from_utf8(&self.b[start..self.i]).ok()?;
                out.push_str(slice);
            }
            if self.i >= self.b.len() {
                return None;
            }
            if self.b[self.i] == b'"' {
                self.i += 1;
                return Some(out);
            }
            // Escape sequence
            self.i += 1;
            let esc = *self.b.get(self.i)?;
            self.i += 1;
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'b' => out.push('\u{0008}'),
                b'f' => out.push('\u{000C}'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' => {
                    let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                    self.i += 4;
                    let code = u32::from_str_radix(hex, 16).ok()?;
                    if (0xD800..=0xDBFF).contains(&code)
                        && self.b.get(self.i..self.i + 2) == Some(b"\\u")
                    {
                        self.i += 2;
                        let hex2 = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                        self.i += 4;
                        let low = u32::from_str_radix(hex2, 16).ok()?;
                        if (0xDC00..=0xDFFF).contains(&low) {
                            let cp = 0x10000 + (((code - 0xD800) << 10) | (low - 0xDC00));
                            if let Some(c) = char::from_u32(cp) {
                                out.push(c);
                            }
                        }
                    } else if let Some(c) = char::from_u32(code) {
                        out.push(c);
                    }
                }
                _ => return None,
            }
        }
        None
    }
    fn parse_num(&mut self) -> Option<Json> {
        let start = self.i;
        if self.b.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        while self.i < self.b.len()
            && matches!(self.b[self.i], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
        {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).ok()?;
        Some(Json::Num(s.parse::<u64>().unwrap_or(0)))
    }
}

fn spawn_toast(title: Option<&str>) {
    let mut cmd = Command::new(TOAST_BIN);
    if let Some(t) = title.filter(|t| !t.is_empty()) {
        cmd.arg(t);
    }
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn handle_event(root: &Json, seen: &mut HashSet<u64>) {
    if let Some(obj) = root.get("WindowsChanged") {
        seen.clear();
        if let Some(wins) = obj.get("windows").and_then(Json::as_arr) {
            for w in wins {
                if let Some(id) = w.get("id").and_then(Json::as_u64) {
                    seen.insert(id);
                }
            }
        }
        return;
    }

    if let Some(obj) = root.get("WindowOpenedOrChanged") {
        if let Some(w) = obj.get("window") {
            if let Some(id) = w.get("id").and_then(Json::as_u64) {
                if seen.insert(id) {
                    if let Some(app_id) = w.get("app_id").and_then(Json::as_str) {
                        if app_id.starts_with("steam_app_") {
                            let title = w.get("title").and_then(Json::as_str);
                            spawn_toast(title);
                        }
                    }
                }
            }
        }
        return;
    }

    if let Some(obj) = root.get("WindowClosed") {
        if let Some(id) = obj.get("id").and_then(Json::as_u64) {
            seen.remove(&id);
        }
    }
}

fn main() {
    let sock_path = match env::var("NIRI_SOCKET") {
        Ok(p) if !p.is_empty() => p,
        _ => {
            eprintln!("niri-steam-hint: NIRI_SOCKET not set");
            std::process::exit(1);
        }
    };

    let mut stream = match UnixStream::connect(&sock_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("niri-steam-hint: connect({sock_path}): {e}");
            std::process::exit(1);
        }
    };

    if let Err(e) = stream.write_all(b"\"EventStream\"\n") {
        eprintln!("niri-steam-hint: write: {e}");
        std::process::exit(1);
    }

    let mut reader = BufReader::new(stream);
    let mut seen: HashSet<u64> = HashSet::new();
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(root) = Parser::new(trimmed).parse_val() {
                    handle_event(&root, &mut seen);
                }
            }
        }
    }
}
