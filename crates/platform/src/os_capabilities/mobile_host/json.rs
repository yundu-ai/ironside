//! Minimal zero-dependency strict JSON parser and serializer for [`super::CallbackOsCapabilityHost`].

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ironside_core::os_capabilities::{OsCapabilityError, OsCapabilityResult};

#[derive(Debug, Clone)]
pub(super) struct JsonObj(BTreeMap<String, JsonVal>);

impl JsonObj {
    pub(super) fn str(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(JsonVal::as_str)
    }

    pub(super) fn bool(&self, key: &str) -> Option<bool> {
        match self.0.get(key) {
            Some(JsonVal::Bool(b)) => Some(*b),
            _ => None,
        }
    }

    pub(super) fn u64(&self, key: &str) -> Option<u64> {
        match self.0.get(key) {
            Some(JsonVal::Num(n)) => n.parse().ok(),
            _ => None,
        }
    }

    pub(super) fn f64(&self, key: &str) -> Option<f64> {
        match self.0.get(key) {
            Some(JsonVal::Num(n)) => n.parse().ok(),
            _ => None,
        }
    }

    pub(super) fn arr(&self, key: &str) -> Option<&[JsonVal]> {
        match self.0.get(key) {
            Some(JsonVal::Arr(a)) => Some(a),
            _ => None,
        }
    }

    pub(super) fn obj(&self, key: &str) -> Option<&JsonObj> {
        self.0.get(key).and_then(JsonVal::as_obj)
    }
}

#[derive(Debug, Clone)]
pub(super) enum JsonVal {
    Null,
    Bool(bool),
    Str(String),
    Num(String),
    Arr(Vec<JsonVal>),
    Obj(JsonObj),
}

impl JsonVal {
    pub(super) fn as_str(&self) -> Option<&str> {
        if let Self::Str(s) = self {
            Some(s)
        } else {
            None
        }
    }

    pub(super) fn as_obj(&self) -> Option<&JsonObj> {
        if let Self::Obj(o) = self {
            Some(o)
        } else {
            None
        }
    }

    pub(super) fn into_obj(self) -> OsCapabilityResult<JsonObj> {
        if let Self::Obj(o) = self {
            Ok(o)
        } else {
            Err(OsCapabilityError::Internal("expected JSON object".into()))
        }
    }
}

pub(super) fn j_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub(super) fn j_opt(s: Option<&str>) -> String {
    s.map_or_else(|| "null".to_string(), j_str)
}

pub(super) fn j_arr(items: &[String]) -> String {
    let mut out = String::from("[");
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&j_str(item));
    }
    out.push(']');
    out
}

pub(super) fn parse_json(input: &str) -> OsCapabilityResult<JsonVal> {
    let mut parser = Parser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    let val = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(OsCapabilityError::Internal("trailing JSON bytes".into()));
    }
    Ok(val)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn skip_ws(&mut self) {
        while matches!(self.bytes.get(self.pos), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }

    fn err(msg: &str) -> OsCapabilityError {
        OsCapabilityError::Internal(format!("json parse error: {msg}"))
    }

    fn parse_value(&mut self) -> OsCapabilityResult<JsonVal> {
        self.skip_ws();
        match self.bytes.get(self.pos).copied() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonVal::Str),
            Some(b't') => self.expect_lit(b"true", JsonVal::Bool(true)),
            Some(b'f') => self.expect_lit(b"false", JsonVal::Bool(false)),
            Some(b'n') => self.expect_lit(b"null", JsonVal::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            _ => Err(Self::err("unexpected token")),
        }
    }

    fn expect_lit(&mut self, lit: &[u8], out: JsonVal) -> OsCapabilityResult<JsonVal> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(out)
        } else {
            Err(Self::err("invalid literal"))
        }
    }

    fn parse_object(&mut self) -> OsCapabilityResult<JsonVal> {
        self.pos += 1;
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.bytes.get(self.pos) == Some(&b'}') {
            self.pos += 1;
            return Ok(JsonVal::Obj(JsonObj(map)));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.bytes.get(self.pos) != Some(&b':') {
                return Err(Self::err("expected ':'"));
            }
            self.pos += 1;
            map.insert(key, self.parse_value()?);
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(JsonObj(map)));
                }
                _ => return Err(Self::err("expected ',' or '}'")),
            }
        }
    }

    fn parse_array(&mut self) -> OsCapabilityResult<JsonVal> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.bytes.get(self.pos) == Some(&b']') {
            self.pos += 1;
            return Ok(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(items));
                }
                _ => return Err(Self::err("expected ',' or ']'")),
            }
        }
    }

    fn parse_string(&mut self) -> OsCapabilityResult<String> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err(Self::err("expected '\"'"));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let esc = *self
                        .bytes
                        .get(self.pos)
                        .ok_or_else(|| Self::err("unterminated escape"))?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = std::str::from_utf8(
                                self.bytes
                                    .get(self.pos..self.pos + 4)
                                    .ok_or_else(|| Self::err("short \\u escape"))?,
                            )
                            .map_err(|_| Self::err("invalid \\u utf8"))?;
                            let code = u32::from_str_radix(hex, 16)
                                .map_err(|_| Self::err("invalid \\u hex"))?;
                            let ch =
                                char::from_u32(code).ok_or_else(|| Self::err("invalid scalar"))?;
                            out.push(ch);
                            self.pos += 4;
                        }
                        _ => return Err(Self::err("unsupported escape")),
                    }
                }
                _ => {
                    let s = std::str::from_utf8(&self.bytes[self.pos..])
                        .map_err(|_| Self::err("invalid utf8"))?;
                    let ch = s
                        .chars()
                        .next()
                        .ok_or_else(|| Self::err("unexpected eof"))?;
                    if (ch as u32) < 0x20 {
                        return Err(Self::err("unescaped control character"));
                    }
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
        Err(Self::err("unterminated string"))
    }

    fn parse_number(&mut self) -> OsCapabilityResult<JsonVal> {
        let start = self.pos;
        while matches!(
            self.bytes.get(self.pos),
            Some(b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
        ) {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| Self::err("invalid number"))?;
        Ok(JsonVal::Num(s.to_string()))
    }
}
