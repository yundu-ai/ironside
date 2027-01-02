//! WHATWG URLPattern-style route path pattern parsing, specificity ranking, and parameter extraction.

use std::collections::BTreeMap;

use super::RouteEntry;

/// Individual segment in a compiled [`RoutePattern`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternSegment {
    /// Exact static path segment (e.g. `"users"`).
    Static(String),
    /// Named parameter segment (e.g. `:id` captures under `"id"`).
    Param(String),
    /// Catch-all wildcard segment (`*` captures remaining path under `"*"`).
    Wildcard,
}

/// Specificity rank used to deterministically pick the most specific matching [`RoutePattern`].
///
/// Ordering guarantees:
/// 1. Non-wildcard patterns beat wildcard patterns (e.g. `/users/:id` > `/users/*`, `/files` > `/files/*`).
/// 2. Segment-by-segment left-to-right: `Static` > `Param` > `Wildcard`
///    (e.g. `/users/new` > `/users/:id`, `/docs/api/*` > `/docs/*` > `/*`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RouteSpecificity {
    non_wildcard: bool,
    segment_ranks: Vec<u8>,
}

/// Result of successfully matching a concrete path against a [`RoutePattern`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteMatch {
    pub normalized_path: String,
    pub params: BTreeMap<String, String>,
    pub specificity: RouteSpecificity,
}

impl RouteMatch {
    /// Returns a cloned [`RouteEntry`] whose `params` include all extracted pattern parameters,
    /// preserving any explicit parameters already set on `entry`.
    pub fn merge_into_entry(&self, entry: &RouteEntry) -> RouteEntry {
        let mut merged = self.params.clone();
        for (k, v) in &entry.params {
            merged.insert(k.clone(), v.clone());
        }
        RouteEntry {
            path: entry.path.clone(),
            title: entry.title.clone(),
            params: merged,
        }
    }
}

/// Normalizes leading, trailing, and repeated `/` slashes in a route path.
///
/// Examples: `""` / `"/"` / `"///"` -> `"/"`, `"users//42/"` -> `"/users/42"`.
pub fn normalize_path(path: &str) -> String {
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", segs.join("/"))
    }
}

/// Compiled URLPattern-style route path pattern supporting static segments, `:param` captures,
/// and `*` catch-all wildcards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutePattern {
    raw: String,
    normalized: String,
    segments: Vec<PatternSegment>,
    specificity: RouteSpecificity,
}

impl RoutePattern {
    /// Parses and compiles a route pattern string (e.g. `"/users/:id"`, `"/docs/*"`).
    pub fn new(pattern: impl Into<String>) -> Self {
        let raw = pattern.into();
        let raw_segs: Vec<&str> = raw.split('/').filter(|s| !s.is_empty()).collect();
        let normalized = if raw_segs.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", raw_segs.join("/"))
        };

        let mut segments = Vec::with_capacity(raw_segs.len());
        let mut segment_ranks = Vec::with_capacity(raw_segs.len());
        let mut has_wildcard = false;

        for seg in raw_segs {
            if seg == "*" {
                has_wildcard = true;
                segments.push(PatternSegment::Wildcard);
                segment_ranks.push(1);
            } else if let Some(name) = seg.strip_prefix(':')
                && !name.is_empty()
            {
                segments.push(PatternSegment::Param(name.to_string()));
                segment_ranks.push(2);
            } else {
                segments.push(PatternSegment::Static(seg.to_string()));
                segment_ranks.push(3);
            }
        }

        Self {
            raw,
            normalized,
            segments,
            specificity: RouteSpecificity {
                non_wildcard: !has_wildcard,
                segment_ranks,
            },
        }
    }

    pub fn raw(&self) -> &str {
        &self.raw
    }

    pub fn normalized(&self) -> &str {
        &self.normalized
    }

    pub fn segments(&self) -> &[PatternSegment] {
        &self.segments
    }

    pub fn specificity(&self) -> &RouteSpecificity {
        &self.specificity
    }

    /// Matches a concrete path against this pattern, extracting percent-decoded parameter values.
    pub fn matches(&self, path: &str) -> Option<RouteMatch> {
        let path_segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let normalized_path = if path_segs.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", path_segs.join("/"))
        };

        let mut params = BTreeMap::new();
        let mut pi = 0usize;

        for (si, seg) in self.segments.iter().enumerate() {
            match seg {
                PatternSegment::Static(expected) => {
                    let actual = *path_segs.get(pi)?;
                    if actual != expected && percent_decode(actual) != *expected {
                        return None;
                    }
                    pi += 1;
                }
                PatternSegment::Param(name) => {
                    let actual = *path_segs.get(pi)?;
                    params.insert(name.clone(), percent_decode(actual));
                    pi += 1;
                }
                PatternSegment::Wildcard => {
                    if si == self.segments.len() - 1 {
                        let rest = path_segs[pi..]
                            .iter()
                            .map(|s| percent_decode(s))
                            .collect::<Vec<_>>()
                            .join("/");
                        params.insert("*".to_string(), rest);
                        pi = path_segs.len();
                        break;
                    } else {
                        let actual = *path_segs.get(pi)?;
                        params.insert("*".to_string(), percent_decode(actual));
                        pi += 1;
                    }
                }
            }
        }

        if pi != path_segs.len() {
            return None;
        }

        Some(RouteMatch {
            normalized_path,
            params,
            specificity: self.specificity.clone(),
        })
    }
}

fn percent_decode(input: &str) -> String {
    if !input.contains('%') {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    match String::from_utf8(out) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    }
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
