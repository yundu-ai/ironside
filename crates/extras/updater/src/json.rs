//! Minimal zero-dependency strict JSON parser and serializer for updater manifests and journals.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::state::UpdaterError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum JsonValue {
    Null,
    Bool(bool),
    String(String),
    Number(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    pub(crate) fn as_object(&self) -> Result<&BTreeMap<String, JsonValue>, UpdaterError> {
        match self {
            Self::Object(map) => Ok(map),
            _ => Err(UpdaterError::InvalidManifest {
                reason: "expected JSON object".to_string(),
            }),
        }
    }
}

pub(crate) fn escape_json_str(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    push_escaped(&mut out, input);
    out
}

pub(crate) fn push_escaped(out: &mut String, input: &str) {
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            other => out.push(other),
        }
    }
}

pub(crate) fn require_str(
    obj: &BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<String, UpdaterError> {
    match obj.get(key) {
        Some(JsonValue::String(s)) => Ok(s.clone()),
        _ => Err(UpdaterError::InvalidManifest {
            reason: format!("missing or non-string field `{key}`"),
        }),
    }
}

pub(crate) fn optional_str(
    obj: &BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<Option<String>, UpdaterError> {
    match obj.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(JsonValue::String(s)) => Ok(Some(s.clone())),
        _ => Err(UpdaterError::InvalidManifest {
            reason: format!("field `{key}` must be a string or null"),
        }),
    }
}

pub(crate) fn optional_bool(
    obj: &BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<Option<bool>, UpdaterError> {
    match obj.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(JsonValue::Bool(b)) => Ok(Some(*b)),
        _ => Err(UpdaterError::InvalidManifest {
            reason: format!("field `{key}` must be a boolean"),
        }),
    }
}

pub(crate) fn parse_json(input: &str) -> Result<JsonValue, UpdaterError> {
    let mut parser = JsonParser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    let val = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(UpdaterError::InvalidManifest {
            reason: format!("trailing characters in JSON at byte {}", parser.pos),
        });
    }
    Ok(val)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl JsonParser<'_> {
    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, UpdaterError> {
        self.skip_ws();
        let Some(&b) = self.bytes.get(self.pos) else {
            return Err(UpdaterError::InvalidManifest {
                reason: "unexpected end of JSON".to_string(),
            });
        };
        match b {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => self.parse_string().map(JsonValue::String),
            b't' => self.expect_literal(b"true", JsonValue::Bool(true)),
            b'f' => self.expect_literal(b"false", JsonValue::Bool(false)),
            b'n' => self.expect_literal(b"null", JsonValue::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            other => Err(UpdaterError::InvalidManifest {
                reason: format!("unexpected JSON byte `{}` at {}", other as char, self.pos),
            }),
        }
    }

    fn expect_literal(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, UpdaterError> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(UpdaterError::InvalidManifest {
                reason: format!("invalid JSON literal at byte {}", self.pos),
            })
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, UpdaterError> {
        self.pos += 1;
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.bytes.get(self.pos) == Some(&b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.bytes.get(self.pos) != Some(&b':') {
                return Err(UpdaterError::InvalidManifest {
                    reason: format!("expected `:` after key `{key}`"),
                });
            }
            self.pos += 1;
            let value = self.parse_value()?;
            map.insert(key, value);
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(map));
                }
                _ => {
                    return Err(UpdaterError::InvalidManifest {
                        reason: format!("expected `,` or `}}` at byte {}", self.pos),
                    });
                }
            }
        }
    }

    fn parse_array(&mut self) -> Result<JsonValue, UpdaterError> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.bytes.get(self.pos) == Some(&b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => {
                    return Err(UpdaterError::InvalidManifest {
                        reason: format!("expected `,` or `]` at byte {}", self.pos),
                    });
                }
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, UpdaterError> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err(UpdaterError::InvalidManifest {
                reason: format!("expected `\"` at byte {}", self.pos),
            });
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc =
                    *self
                        .bytes
                        .get(self.pos)
                        .ok_or_else(|| UpdaterError::InvalidManifest {
                            reason: "unterminated JSON escape".to_string(),
                        })?;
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
                            self.bytes.get(self.pos..self.pos + 4).ok_or_else(|| {
                                UpdaterError::InvalidManifest {
                                    reason: "truncated \\u escape".to_string(),
                                }
                            })?,
                        )
                        .map_err(|_| UpdaterError::InvalidManifest {
                            reason: "invalid UTF-8 in \\u escape".to_string(),
                        })?;
                        let code = u32::from_str_radix(hex, 16).map_err(|_| {
                            UpdaterError::InvalidManifest {
                                reason: format!("invalid \\u escape `{hex}`"),
                            }
                        })?;
                        let ch =
                            char::from_u32(code).ok_or_else(|| UpdaterError::InvalidManifest {
                                reason: format!("unsupported unicode scalar 0x{code:04x}"),
                            })?;
                        out.push(ch);
                        self.pos += 4;
                    }
                    other => {
                        return Err(UpdaterError::InvalidManifest {
                            reason: format!("unsupported JSON escape `\\{}`", other as char),
                        });
                    }
                }
            } else {
                let slice = std::str::from_utf8(&self.bytes[self.pos..]).map_err(|_| {
                    UpdaterError::InvalidManifest {
                        reason: "invalid UTF-8 in JSON string".to_string(),
                    }
                })?;
                let ch = slice
                    .chars()
                    .next()
                    .ok_or_else(|| UpdaterError::InvalidManifest {
                        reason: "unexpected end of string".to_string(),
                    })?;
                if (ch as u32) < 0x20 {
                    return Err(UpdaterError::InvalidManifest {
                        reason: "unescaped control character in JSON string".to_string(),
                    });
                }
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err(UpdaterError::InvalidManifest {
            reason: "unterminated JSON string".to_string(),
        })
    }

    fn parse_number(&mut self) -> Result<JsonValue, UpdaterError> {
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.' | b'e' | b'E') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| {
            UpdaterError::InvalidManifest {
                reason: "invalid number".to_string(),
            }
        })?;
        Ok(JsonValue::Number(raw.to_string()))
    }
}
