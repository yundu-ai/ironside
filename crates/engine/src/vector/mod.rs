//! Deterministic parser for a safe SVG subset into `VectorGraphicData` (gated by the `svg` feature).

mod style;
mod svg;
#[cfg(test)]
mod tests;
mod validate;

use std::fmt;

use ironside_core::semantic::VectorGraphicData;

pub use svg::{parse_svg, svg_to_vector_graphic};

/// Policy for handling unsupported SVG elements and attributes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SvgUnsupportedPolicy {
    /// Reject any unsupported element or attribute with an error.
    #[default]
    Strict,
    /// Record structured warnings and skip unsupported nodes/attributes while retaining metadata and supported primitives.
    SkipWithWarnings,
}

/// SVG parsing policy and resource limits (`max_bytes`, `max_primitives`, `max_depth`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgParseOptions {
    pub unsupported_policy: SvgUnsupportedPolicy,
    pub max_bytes: usize,
    pub max_primitives: usize,
    pub max_depth: usize,
}

impl Default for SvgParseOptions {
    fn default() -> Self {
        Self {
            unsupported_policy: SvgUnsupportedPolicy::Strict,
            max_bytes: 256 * 1024,
            max_primitives: 2048,
            max_depth: 32,
        }
    }
}

impl SvgParseOptions {
    pub fn strict() -> Self {
        Self::default()
    }

    pub fn skip_with_warnings() -> Self {
        Self {
            unsupported_policy: SvgUnsupportedPolicy::SkipWithWarnings,
            ..Self::default()
        }
    }
}

/// Structured warning emitted under [`SvgUnsupportedPolicy::SkipWithWarnings`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgWarning {
    pub element: String,
    pub attribute: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SvgParseResult {
    pub graphic: VectorGraphicData,
    pub warnings: Vec<SvgWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SvgParseError {
    XmlError {
        message: String,
    },
    InvalidRoot {
        found: String,
    },
    MissingViewBox,
    InvalidAttribute {
        element: String,
        attribute: String,
        reason: String,
    },
    InvalidPathData {
        reason: String,
    },
    ForbiddenElement {
        element: String,
        reason: String,
    },
    UnsupportedElement {
        element: String,
    },
    UnsupportedAttribute {
        element: String,
        attribute: String,
    },
    LimitExceeded {
        kind: &'static str,
        limit: usize,
    },
}

impl fmt::Display for SvgParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::XmlError { message } => write!(f, "SVG XML parse error: {message}"),
            Self::InvalidRoot { found } => {
                write!(f, "expected root `<svg>` element, found `<{found}>`")
            }
            Self::MissingViewBox => {
                write!(
                    f,
                    "SVG `<svg>` requires a valid `viewBox` or numeric `width` and `height`"
                )
            }
            Self::InvalidAttribute {
                element,
                attribute,
                reason,
            } => write!(
                f,
                "invalid SVG attribute `{attribute}` on `<{element}>`: {reason}"
            ),
            Self::InvalidPathData { reason } => write!(f, "invalid SVG path `d` data: {reason}"),
            Self::ForbiddenElement { element, reason } => {
                write!(f, "forbidden SVG element `<{element}>`: {reason}")
            }
            Self::UnsupportedElement { element } => {
                write!(f, "unsupported SVG element `<{element}>`")
            }
            Self::UnsupportedAttribute { element, attribute } => {
                write!(
                    f,
                    "unsupported SVG attribute `{attribute}` on `<{element}>`"
                )
            }
            Self::LimitExceeded { kind, limit } => {
                write!(f, "SVG resource limit `{kind}` exceeded (limit={limit})")
            }
        }
    }
}

impl std::error::Error for SvgParseError {}
