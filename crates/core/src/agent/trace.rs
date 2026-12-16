use std::fmt;

use serde::{Deserialize, Serialize};

/// Maximum total byte length retained for a W3C `tracestate` header.
pub const MAX_TRACESTATE_BYTES: usize = 512;

/// Maximum number of list members retained in a W3C `tracestate` header.
pub const MAX_TRACESTATE_ENTRIES: usize = 32;

const MAX_TRACESTATE_SIMPLE_KEY_BYTES: usize = 256;
const MAX_TRACESTATE_TENANT_BYTES: usize = 241;
const MAX_TRACESTATE_SYSTEM_BYTES: usize = 14;
const MAX_TRACESTATE_VALUE_BYTES: usize = 256;

/// W3C Trace Context propagation headers for cross-boundary audit correlation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TraceContext {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traceparent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracestate: Option<String>,
}

impl TraceContext {
    pub fn from_traceparent(traceparent: impl Into<String>) -> Self {
        Self {
            traceparent: Some(traceparent.into()),
            tracestate: None,
        }
    }

    pub fn with_tracestate(mut self, tracestate: impl Into<String>) -> Self {
        self.tracestate = Some(tracestate.into());
        self
    }

    /// Parses, validates, and sanitizes headers per W3C Trace Context Level 1.
    ///
    /// Canonicalizes valid `traceparent` headers to 55-byte lowercase hex and enforces W3C
    /// `tracestate` format, entry-count, and byte limits. If `traceparent` is missing or invalid,
    /// `tracestate` is also dropped and `normalized` is `None`.
    pub fn normalize(&self) -> TraceNormalizationOutcome {
        let Some(raw_tp) = self.traceparent.as_deref() else {
            let mut diagnostics = Vec::new();
            if self
                .tracestate
                .as_deref()
                .is_some_and(|s| !trim_ows(s).is_empty())
            {
                diagnostics.push(TraceContextError::TraceStateDroppedWithoutTraceParent);
            }
            return TraceNormalizationOutcome {
                normalized: None,
                parsed_parent: None,
                parsed_state: None,
                diagnostics,
            };
        };

        let parsed_parent = match ParsedTraceParent::parse(raw_tp) {
            Ok(parsed) => parsed,
            Err(err) => {
                return TraceNormalizationOutcome {
                    normalized: None,
                    parsed_parent: None,
                    parsed_state: None,
                    diagnostics: vec![err],
                };
            }
        };

        let (parsed_state, diagnostics) = match self.tracestate.as_deref() {
            Some(raw_ts) => ParsedTraceState::parse_sanitized(raw_ts),
            None => (None, Vec::new()),
        };

        let normalized = TraceContext {
            traceparent: Some(parsed_parent.to_canonical_header()),
            tracestate: parsed_state.as_ref().map(ParsedTraceState::to_header_value),
        };

        TraceNormalizationOutcome {
            normalized: Some(normalized),
            parsed_parent: Some(parsed_parent),
            parsed_state,
            diagnostics,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TraceField {
    TraceParent,
    TraceState,
}

impl TraceField {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TraceParent => "traceparent",
            Self::TraceState => "tracestate",
        }
    }
}

/// Low-cardinality W3C Trace Context validation errors carrying no raw untrusted header bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TraceContextError {
    InvalidTraceParentFormat,
    InvalidTraceParentLength,
    InvalidTraceParentVersion,
    InvalidTraceParentHex,
    AllZeroTraceId,
    AllZeroParentId,
    TraceStateDroppedWithoutTraceParent,
    TraceStateTooLong,
    TraceStateTooManyEntries,
    InvalidTraceStateEntry,
    DuplicateTraceStateKey,
}

impl TraceContextError {
    pub const fn field(self) -> TraceField {
        match self {
            Self::InvalidTraceParentFormat
            | Self::InvalidTraceParentLength
            | Self::InvalidTraceParentVersion
            | Self::InvalidTraceParentHex
            | Self::AllZeroTraceId
            | Self::AllZeroParentId => TraceField::TraceParent,
            Self::TraceStateDroppedWithoutTraceParent
            | Self::TraceStateTooLong
            | Self::TraceStateTooManyEntries
            | Self::InvalidTraceStateEntry
            | Self::DuplicateTraceStateKey => TraceField::TraceState,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidTraceParentFormat => "invalid_traceparent_format",
            Self::InvalidTraceParentLength => "invalid_traceparent_length",
            Self::InvalidTraceParentVersion => "invalid_traceparent_version",
            Self::InvalidTraceParentHex => "invalid_traceparent_hex",
            Self::AllZeroTraceId => "all_zero_trace_id",
            Self::AllZeroParentId => "all_zero_parent_id",
            Self::TraceStateDroppedWithoutTraceParent => "tracestate_dropped_without_traceparent",
            Self::TraceStateTooLong => "tracestate_too_long",
            Self::TraceStateTooManyEntries => "tracestate_too_many_entries",
            Self::InvalidTraceStateEntry => "invalid_tracestate_entry",
            Self::DuplicateTraceStateKey => "duplicate_tracestate_key",
        }
    }
}

impl fmt::Display for TraceContextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for TraceContextError {}

/// Validated W3C Trace Context Level 1 `traceparent` header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParsedTraceParent {
    pub version: u8,
    pub trace_id: [u8; 16],
    pub parent_id: [u8; 8],
    pub trace_flags: u8,
}

impl ParsedTraceParent {
    /// Parses a `traceparent` header per W3C Trace Context Level 1 (lowercase hex only).
    pub fn parse(raw: &str) -> Result<Self, TraceContextError> {
        let trimmed = trim_ows(raw);
        let bytes = trimmed.as_bytes();

        if bytes.len() < 55 {
            return Err(TraceContextError::InvalidTraceParentLength);
        }

        if bytes.iter().any(|&b| !(0x21..=0x7E).contains(&b)) {
            return Err(TraceContextError::InvalidTraceParentFormat);
        }

        if bytes[2] != b'-' || bytes[35] != b'-' || bytes[52] != b'-' {
            return Err(TraceContextError::InvalidTraceParentFormat);
        }

        let version = decode_hex_byte_lower(bytes[0], bytes[1])?;
        if version == 0xff {
            return Err(TraceContextError::InvalidTraceParentVersion);
        }

        if version == 0x00 {
            if bytes.len() != 55 {
                return Err(TraceContextError::InvalidTraceParentLength);
            }
        } else if bytes.len() > 55 && bytes[55] != b'-' {
            return Err(TraceContextError::InvalidTraceParentFormat);
        }

        let mut trace_id = [0u8; 16];
        decode_hex_slice_lower(&bytes[3..35], &mut trace_id)?;
        if trace_id == [0u8; 16] {
            return Err(TraceContextError::AllZeroTraceId);
        }

        let mut parent_id = [0u8; 8];
        decode_hex_slice_lower(&bytes[36..52], &mut parent_id)?;
        if parent_id == [0u8; 8] {
            return Err(TraceContextError::AllZeroParentId);
        }

        let trace_flags = decode_hex_byte_lower(bytes[53], bytes[54])?;

        Ok(Self {
            version,
            trace_id,
            parent_id,
            trace_flags,
        })
    }

    pub const fn is_sampled(&self) -> bool {
        (self.trace_flags & 0x01) != 0
    }

    pub fn trace_id_hex(&self) -> String {
        encode_hex_lower(&self.trace_id)
    }

    pub fn parent_id_hex(&self) -> String {
        encode_hex_lower(&self.parent_id)
    }

    pub fn to_canonical_header(&self) -> String {
        let mut out = String::with_capacity(55);
        push_hex_byte_lower(&mut out, self.version);
        out.push('-');
        for &b in &self.trace_id {
            push_hex_byte_lower(&mut out, b);
        }
        out.push('-');
        for &b in &self.parent_id {
            push_hex_byte_lower(&mut out, b);
        }
        out.push('-');
        push_hex_byte_lower(&mut out, self.trace_flags);
        out
    }

    pub const fn with_parent_id(mut self, parent_id: [u8; 8]) -> Self {
        self.parent_id = parent_id;
        self
    }
}

/// Validated, deduplicated, and size-bounded W3C `tracestate` member list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTraceState {
    entries: Vec<(String, String)>,
}

impl ParsedTraceState {
    /// Parses and sanitizes `tracestate`, dropping invalid, duplicate, or over-limit members with
    /// diagnostics.
    pub fn parse_sanitized(raw: &str) -> (Option<Self>, Vec<TraceContextError>) {
        let mut entries: Vec<(String, String)> = Vec::new();
        let mut diagnostics = Vec::new();
        let mut total_bytes = 0usize;

        if raw.len() > MAX_TRACESTATE_BYTES {
            push_unique(&mut diagnostics, TraceContextError::TraceStateTooLong);
        }

        for member in raw.split(',') {
            let trimmed = trim_ows(member);
            if trimmed.is_empty() {
                continue;
            }

            let Some((key, value)) = trimmed.split_once('=') else {
                push_unique(&mut diagnostics, TraceContextError::InvalidTraceStateEntry);
                continue;
            };

            if !is_valid_tracestate_key(key) || !is_valid_tracestate_value(value) {
                push_unique(&mut diagnostics, TraceContextError::InvalidTraceStateEntry);
                continue;
            }

            if entries.iter().any(|(existing, _)| existing == key) {
                push_unique(&mut diagnostics, TraceContextError::DuplicateTraceStateKey);
                continue;
            }

            if entries.len() >= MAX_TRACESTATE_ENTRIES {
                push_unique(
                    &mut diagnostics,
                    TraceContextError::TraceStateTooManyEntries,
                );
                break;
            }

            let sep = usize::from(!entries.is_empty());
            let entry_len = sep + key.len() + 1 + value.len();
            if total_bytes + entry_len > MAX_TRACESTATE_BYTES {
                push_unique(&mut diagnostics, TraceContextError::TraceStateTooLong);
                continue;
            }

            total_bytes += entry_len;
            entries.push((key.to_string(), value.to_string()));
        }

        let state = (!entries.is_empty()).then_some(Self { entries });
        (state, diagnostics)
    }

    pub fn entries(&self) -> &[(String, String)] {
        &self.entries
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find_map(|(k, v)| (k == key).then_some(v.as_str()))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn to_header_value(&self) -> String {
        let mut out = String::new();
        for (idx, (k, v)) in self.entries.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str(k);
            out.push('=');
            out.push_str(v);
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceNormalizationOutcome {
    pub normalized: Option<TraceContext>,
    pub parsed_parent: Option<ParsedTraceParent>,
    pub parsed_state: Option<ParsedTraceState>,
    pub diagnostics: Vec<TraceContextError>,
}

fn trim_ows(input: &str) -> &str {
    input.trim_matches(|c| c == ' ' || c == '\t')
}

fn push_unique(list: &mut Vec<TraceContextError>, err: TraceContextError) {
    if !list.contains(&err) {
        list.push(err);
    }
}

fn decode_hex_nibble_lower(b: u8) -> Result<u8, TraceContextError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        _ => Err(TraceContextError::InvalidTraceParentHex),
    }
}

fn decode_hex_byte_lower(hi: u8, lo: u8) -> Result<u8, TraceContextError> {
    let h = decode_hex_nibble_lower(hi)?;
    let l = decode_hex_nibble_lower(lo)?;
    Ok((h << 4) | l)
}

fn decode_hex_slice_lower(src: &[u8], dst: &mut [u8]) -> Result<(), TraceContextError> {
    for (slot, pair) in dst.iter_mut().zip(src.chunks_exact(2)) {
        *slot = decode_hex_byte_lower(pair[0], pair[1])?;
    }
    Ok(())
}

fn push_hex_byte_lower(out: &mut String, byte: u8) {
    const LUT: &[u8; 16] = b"0123456789abcdef";
    out.push(LUT[(byte >> 4) as usize] as char);
    out.push(LUT[(byte & 0x0f) as usize] as char);
}

fn encode_hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        push_hex_byte_lower(&mut out, b);
    }
    out
}

fn is_key_tail_char(b: u8) -> bool {
    matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'*' | b'/')
}

fn is_valid_tracestate_key(key: &str) -> bool {
    if key.is_empty() || key.len() > MAX_TRACESTATE_SIMPLE_KEY_BYTES {
        return false;
    }
    if let Some((tenant, system)) = key.split_once('@') {
        if tenant.is_empty()
            || tenant.len() > MAX_TRACESTATE_TENANT_BYTES
            || system.is_empty()
            || system.len() > MAX_TRACESTATE_SYSTEM_BYTES
        {
            return false;
        }
        let tb = tenant.as_bytes();
        let sb = system.as_bytes();
        let tenant_head_ok = tb[0].is_ascii_lowercase() || tb[0].is_ascii_digit();
        let system_head_ok = tb.iter().skip(1).all(|&b| is_key_tail_char(b))
            && sb[0].is_ascii_lowercase()
            && sb.iter().skip(1).all(|&b| is_key_tail_char(b));
        tenant_head_ok && system_head_ok
    } else {
        let kb = key.as_bytes();
        kb[0].is_ascii_lowercase() && kb.iter().skip(1).all(|&b| is_key_tail_char(b))
    }
}

fn is_valid_tracestate_value(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_TRACESTATE_VALUE_BYTES {
        return false;
    }
    if bytes[bytes.len() - 1] == b' ' {
        return false;
    }
    bytes
        .iter()
        .all(|&b| (0x20..=0x7E).contains(&b) && b != b',' && b != b'=')
}
