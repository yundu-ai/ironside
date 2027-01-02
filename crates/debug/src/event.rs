//! Core debug event model, architectural layers, and `IRONSIDE_DEBUG` filter masks.

use std::fmt;
use std::ops::{BitOr, BitOrAssign};

/// Architectural layer emitting a [`DebugEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DebugLayer {
    Reactivity = 0,
    Core = 1,
    Kernel = 2,
    Engine = 3,
    Layout = 4,
    Scene = 5,
    Render = 6,
    Platform = 7,
    Widget = 8,
    Protocol = 9,
    Plugin = 10,
}

impl DebugLayer {
    /// All defined debug layers in architectural order.
    pub const ALL: [Self; 11] = [
        Self::Reactivity,
        Self::Core,
        Self::Kernel,
        Self::Engine,
        Self::Layout,
        Self::Scene,
        Self::Render,
        Self::Platform,
        Self::Widget,
        Self::Protocol,
        Self::Plugin,
    ];

    /// Single-bit mask identifying this layer inside [`LayerMask`].
    pub const fn bit(self) -> u32 {
        1u32 << (self as u32)
    }

    /// Lowercase canonical identifier for this layer.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reactivity => "reactivity",
            Self::Core => "core",
            Self::Kernel => "kernel",
            Self::Engine => "engine",
            Self::Layout => "layout",
            Self::Scene => "scene",
            Self::Render => "render",
            Self::Platform => "platform",
            Self::Widget => "widget",
            Self::Protocol => "protocol",
            Self::Plugin => "plugin",
        }
    }

    /// Parses a layer name case-insensitively.
    pub fn parse_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "reactivity" => Some(Self::Reactivity),
            "core" => Some(Self::Core),
            "kernel" => Some(Self::Kernel),
            "engine" => Some(Self::Engine),
            "layout" => Some(Self::Layout),
            "scene" => Some(Self::Scene),
            "render" => Some(Self::Render),
            "platform" => Some(Self::Platform),
            "widget" => Some(Self::Widget),
            "protocol" => Some(Self::Protocol),
            "plugin" | "plugins" => Some(Self::Plugin),
            _ => None,
        }
    }
}

impl fmt::Display for DebugLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Bitmask selecting which [`DebugLayer`] values are enabled for recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LayerMask(u32);

impl LayerMask {
    /// No layers enabled.
    pub const NONE: Self = Self(0);

    /// All 11 layers enabled.
    pub const ALL: Self = Self((1u32 << 11) - 1);

    /// Creates a mask containing a single layer.
    pub const fn from_layer(layer: DebugLayer) -> Self {
        Self(layer.bit())
    }

    /// Returns the raw bit representation.
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Returns `true` when `layer` is enabled in this mask.
    pub const fn contains(self, layer: DebugLayer) -> bool {
        (self.0 & layer.bit()) != 0
    }

    /// Returns `true` when no layers are enabled.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns a new mask with `layer` enabled.
    pub const fn with(self, layer: DebugLayer) -> Self {
        Self(self.0 | layer.bit())
    }

    /// Returns the bitwise union of two masks.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl Default for LayerMask {
    fn default() -> Self {
        Self::ALL
    }
}

impl BitOr for LayerMask {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        self.union(rhs)
    }
}

impl BitOrAssign for LayerMask {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// Parses an `IRONSIDE_DEBUG` filter specification into a [`LayerMask`].
///
/// Supported forms:
/// - `"1"`, `"true"`, `"on"`, `"all"`, `"*"` -> [`LayerMask::ALL`]
/// - `""`, `"0"`, `"false"`, `"off"`, `"none"` -> [`LayerMask::NONE`]
/// - Comma-, semicolon-, or whitespace-separated layer names (e.g. `"layout,render"`)
pub fn parse_filter(spec: &str) -> LayerMask {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return LayerMask::NONE;
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "0" | "false" | "off" | "none" => return LayerMask::NONE,
        "1" | "true" | "on" | "all" | "*" => return LayerMask::ALL,
        _ => {}
    }

    let mut mask = LayerMask::NONE;
    for token in trimmed.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        if matches!(token.to_ascii_lowercase().as_str(), "all" | "*" | "1") {
            return LayerMask::ALL;
        }
        if let Some(layer) = DebugLayer::parse_name(token) {
            mask = mask.with(layer);
        }
    }
    mask
}

/// Reads `IRONSIDE_DEBUG` from the process environment, defaulting to [`LayerMask::ALL`]
/// when the variable is unset.
pub fn layer_mask_from_env() -> LayerMask {
    match std::env::var("IRONSIDE_DEBUG") {
        Ok(val) => parse_filter(&val),
        Err(_) => LayerMask::ALL,
    }
}

/// Severity level of a [`DebugEvent`], aligned with OpenTelemetry / `tracing` levels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum DebugSeverity {
    Trace = 0,
    #[default]
    Debug = 1,
    Info = 2,
    Warn = 3,
    Error = 4,
}

impl DebugSeverity {
    /// Canonical lowercase identifier for this severity level.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }

    /// Parses a severity name case-insensitively.
    pub fn parse_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "trace" => Some(Self::Trace),
            "debug" => Some(Self::Debug),
            "info" => Some(Self::Info),
            "warn" | "warning" => Some(Self::Warn),
            "error" => Some(Self::Error),
            _ => None,
        }
    }
}

impl fmt::Display for DebugSeverity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Typed structured attribute value attached to a [`DebugEvent`] (OTel / `tracing` style).
#[derive(Debug, Clone, PartialEq)]
pub enum DebugValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
}

impl fmt::Display for DebugValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool(v) => write!(f, "{v}"),
            Self::Int(v) => write!(f, "{v}"),
            Self::Float(v) => write!(f, "{v}"),
            Self::Text(v) => f.write_str(v),
        }
    }
}

impl From<bool> for DebugValue {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}

impl From<i64> for DebugValue {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}

impl From<i32> for DebugValue {
    fn from(v: i32) -> Self {
        Self::Int(i64::from(v))
    }
}

impl From<u64> for DebugValue {
    fn from(v: u64) -> Self {
        Self::Int(i64::try_from(v).unwrap_or(i64::MAX))
    }
}

impl From<u32> for DebugValue {
    fn from(v: u32) -> Self {
        Self::Int(i64::from(v))
    }
}

impl From<usize> for DebugValue {
    fn from(v: usize) -> Self {
        Self::Int(i64::try_from(v).unwrap_or(i64::MAX))
    }
}

impl From<f64> for DebugValue {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}

impl From<f32> for DebugValue {
    fn from(v: f32) -> Self {
        Self::Float(f64::from(v))
    }
}

impl From<&str> for DebugValue {
    fn from(v: &str) -> Self {
        Self::Text(v.to_string())
    }
}

impl From<String> for DebugValue {
    fn from(v: String) -> Self {
        Self::Text(v)
    }
}

/// Category of an internal instrumentation event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DebugEventKind {
    SignalWrite,
    EffectRun,
    WidgetRebuild,
    LayoutPass,
    HitTest,
    FrameTiming,
    KernelAction,
    Custom,
    Span,
    Counter,
    Anomaly,
}

impl DebugEventKind {
    /// Canonical lowercase snake_case name of this event kind.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SignalWrite => "signal_write",
            Self::EffectRun => "effect_run",
            Self::WidgetRebuild => "widget_rebuild",
            Self::LayoutPass => "layout_pass",
            Self::HitTest => "hit_test",
            Self::FrameTiming => "frame_timing",
            Self::KernelAction => "kernel_action",
            Self::Custom => "custom",
            Self::Span => "span",
            Self::Counter => "counter",
            Self::Anomaly => "anomaly",
        }
    }

    /// Parses a kind name case-insensitively.
    pub fn parse_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "signal_write" | "signalwrite" => Some(Self::SignalWrite),
            "effect_run" | "effectrun" => Some(Self::EffectRun),
            "widget_rebuild" | "widgetrebuild" => Some(Self::WidgetRebuild),
            "layout_pass" | "layoutpass" => Some(Self::LayoutPass),
            "hit_test" | "hittest" => Some(Self::HitTest),
            "frame_timing" | "frametiming" => Some(Self::FrameTiming),
            "kernel_action" | "kernelaction" => Some(Self::KernelAction),
            "custom" => Some(Self::Custom),
            "span" => Some(Self::Span),
            "counter" => Some(Self::Counter),
            "anomaly" => Some(Self::Anomaly),
            _ => None,
        }
    }
}

impl fmt::Display for DebugEventKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Lightweight, unredacted local diagnostic event emitted during Debug Mode (ADR-0019 §3).
#[derive(Debug, Clone, PartialEq)]
pub struct DebugEvent {
    pub seq: u64,
    pub timestamp_us: u64,
    pub layer: DebugLayer,
    pub kind: DebugEventKind,
    pub severity: DebugSeverity,
    pub frame_id: u64,
    pub span_id: Option<u64>,
    pub parent_span_id: Option<u64>,
    pub trace_id: Option<String>,
    pub target: String,
    pub detail: String,
    pub duration_us: Option<u64>,
    pub fields: Vec<(String, DebugValue)>,
}

impl DebugEvent {
    /// Creates a new debug event with optional duration and default metadata fields.
    pub fn new(
        seq: u64,
        timestamp_us: u64,
        layer: DebugLayer,
        kind: DebugEventKind,
        target: impl Into<String>,
        detail: impl Into<String>,
        duration_us: Option<u64>,
    ) -> Self {
        Self {
            seq,
            timestamp_us,
            layer,
            kind,
            severity: DebugSeverity::Debug,
            frame_id: 0,
            span_id: None,
            parent_span_id: None,
            trace_id: None,
            target: target.into(),
            detail: detail.into(),
            duration_us,
            fields: Vec::new(),
        }
    }

    /// Sets the severity level of this event.
    pub fn with_severity(mut self, severity: DebugSeverity) -> Self {
        self.severity = severity;
        self
    }

    /// Appends a typed structured field to this event.
    pub fn with_field(mut self, key: impl Into<String>, value: impl Into<DebugValue>) -> Self {
        self.fields.push((key.into(), value.into()));
        self
    }

    /// Appends multiple typed structured fields to this event.
    pub fn with_fields(mut self, fields: impl IntoIterator<Item = (String, DebugValue)>) -> Self {
        self.fields.extend(fields);
        self
    }

    /// Associates a W3C Trace Context `trace_id` with this event.
    pub fn with_trace_id(mut self, trace_id: impl Into<String>) -> Self {
        self.trace_id = Some(trace_id.into());
        self
    }

    /// Sets `span_id` and `parent_span_id` for hierarchical span correlation.
    pub fn with_span_ids(mut self, span_id: Option<u64>, parent_span_id: Option<u64>) -> Self {
        self.span_id = span_id;
        self.parent_span_id = parent_span_id;
        self
    }

    /// Associates this event with a monotonic render frame identifier.
    pub fn with_frame_id(mut self, frame_id: u64) -> Self {
        self.frame_id = frame_id;
        self
    }
}
