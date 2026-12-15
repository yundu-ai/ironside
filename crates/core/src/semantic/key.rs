use std::fmt;

use serde::{Deserialize, Serialize};

/// 语义树内部分配的节点序号。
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

/// 声明式稳定语义路径标识校验错误。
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

/// 赋予 `SemanticTree` 节点的声明式稳定语义路径标识（例如 `todo.list/item:42/toggle`）。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct SemanticKey(String);

impl SemanticKey {
    /// 验证并构造合法的 `SemanticKey`。
    pub fn new(raw: impl Into<String>) -> Result<Self, SemanticKeyError> {
        let value = raw.into();
        validate_semantic_key(&value)?;
        Ok(Self(value))
    }

    /// 返回底层路径字符串切片。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 按 `/` 拆分路径段。
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }

    /// 判断当前路径是否与给定前缀一致或是其后代路径。
    pub fn matches_prefix(&self, prefix: &SemanticKey) -> bool {
        self.0 == prefix.0
            || (self.0.len() > prefix.0.len()
                && self.0.starts_with(&prefix.0)
                && self.0.as_bytes()[prefix.0.len()] == b'/')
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
