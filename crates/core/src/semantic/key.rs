use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct NodeId(pub u64);

impl NodeId {
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "node:{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticKeyError {
    Empty,
    LeadingOrTrailingSlash(String),
    EmptySegment(String),
    ReservedSegment(String),
    InvalidCharacter { key: String, ch: char },
}

impl fmt::Display for SemanticKeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "semantic key must not be empty"),
            Self::LeadingOrTrailingSlash(k) => {
                write!(f, "semantic key `{k}` must not start or end with `/`")
            }
            Self::EmptySegment(k) => {
                write!(f, "semantic key `{k}` must not contain empty segments")
            }
            Self::ReservedSegment(k) => {
                write!(
                    f,
                    "semantic key `{k}` must not contain `.` or `..` segments"
                )
            }
            Self::InvalidCharacter { key, ch } => {
                write!(f, "semantic key `{key}` contains invalid character `{ch}`")
            }
        }
    }
}

impl std::error::Error for SemanticKeyError {}

/// Declarative `/`-separated stable semantic path identifier (e.g. `todo.list/item:42/toggle`);
/// rejects empty, `.`, and `..` segments.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct SemanticKey(String);

impl SemanticKey {
    pub fn new(raw: impl Into<String>) -> Result<Self, SemanticKeyError> {
        let value = raw.into();
        validate_semantic_key(&value)?;
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }

    /// Returns `true` if `self` equals `prefix` or is a `/`-delimited descendant of `prefix`.
    pub fn matches_prefix(&self, prefix: &SemanticKey) -> bool {
        self.0 == prefix.0
            || (self.0.len() > prefix.0.len()
                && self.0.starts_with(&prefix.0)
                && self.0.as_bytes()[prefix.0.len()] == b'/')
    }
}

impl std::str::FromStr for SemanticKey {
    type Err = SemanticKeyError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

impl TryFrom<&str> for SemanticKey {
    type Error = SemanticKeyError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl TryFrom<String> for SemanticKey {
    type Error = SemanticKeyError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl fmt::Display for SemanticKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SemanticKey {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Self::new(raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for SemanticKey {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("SemanticKey")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "minLength": 1,
            "pattern": "^(\\.*[A-Za-z0-9_:-][A-Za-z0-9._:-]*|\\.{3,})(/(\\.*[A-Za-z0-9_:-][A-Za-z0-9._:-]*|\\.{3,}))*$",
            "description": "Declarative stable semantic path identifier separated by `/` (rejects `.` and `..` segments)"
        })
    }
}

fn validate_semantic_key(raw: &str) -> Result<(), SemanticKeyError> {
    if raw.is_empty() {
        return Err(SemanticKeyError::Empty);
    }
    if raw.starts_with('/') || raw.ends_with('/') {
        return Err(SemanticKeyError::LeadingOrTrailingSlash(raw.to_string()));
    }
    for segment in raw.split('/') {
        if segment.is_empty() {
            return Err(SemanticKeyError::EmptySegment(raw.to_string()));
        }
        if segment == "." || segment == ".." {
            return Err(SemanticKeyError::ReservedSegment(raw.to_string()));
        }
        for ch in segment.chars() {
            let valid = ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | ':');
            if !valid {
                return Err(SemanticKeyError::InvalidCharacter {
                    key: raw.to_string(),
                    ch,
                });
            }
        }
    }
    Ok(())
}
