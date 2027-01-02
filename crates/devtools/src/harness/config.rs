//! Configuration, structured error types, and idle reports for [`super::TestHarness`].

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use ironside_core::agent::{ActionError, Actor};
use ironside_core::geometry::Size;
use ironside_core::os_capabilities::MemoryOsCapabilities;
use ironside_core::semantic::{SemanticKey, SemanticTreeError};
use ironside_core::text::TextLayoutEngine;
use ironside_core::types::{Error as CoreError, WidgetId};
use ironside_engine::runtime::MemoryClipboard;
use ironside_kernel::StoreError;
use ironside_widget::{SemanticRenderMetrics, ViewOverrideRegistry};

use super::locator::Locator;

/// Default logical viewport width when none is specified.
pub const DEFAULT_VIEWPORT_WIDTH: f32 = 800.0;
/// Default logical viewport height when none is specified.
pub const DEFAULT_VIEWPORT_HEIGHT: f32 = 600.0;

/// Structured errors returned by [`super::TestHarness`] operations and trace replay.
#[derive(Debug, Clone, PartialEq)]
pub enum HarnessError {
    NotFound { locator: Locator },
    NoFocusedWidget,
    MissingGeometry { widget_id: WidgetId },
    Runtime(String),
    Kernel(ActionError),
    SemanticTree(SemanticTreeError),
    Store(String),
    NoKernelAttached,
    UnsupportedTraceVersion { found: u32, expected: u32 },
    Serialization(String),
    Io(String),
}

impl fmt::Display for HarnessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { locator } => write!(f, "locator `{locator}` matched no node"),
            Self::NoFocusedWidget => write!(f, "no widget currently holds focus"),
            Self::MissingGeometry { widget_id } => {
                write!(f, "widget {widget_id:?} has no computed layout geometry")
            }
            Self::Runtime(msg) => write!(f, "runtime error: {msg}"),
            Self::Kernel(err) => write!(f, "kernel error: {err}"),
            Self::SemanticTree(err) => write!(f, "semantic tree error: {err}"),
            Self::Store(msg) => write!(f, "kernel store error: {msg}"),
            Self::NoKernelAttached => {
                write!(f, "no AgentKernel is attached to this TestHarness")
            }
            Self::UnsupportedTraceVersion { found, expected } => write!(
                f,
                "unsupported UI trace format version {found} (expected {expected})"
            ),
            Self::Serialization(msg) => write!(f, "trace serialization error: {msg}"),
            Self::Io(msg) => write!(f, "trace I/O error: {msg}"),
        }
    }
}

impl std::error::Error for HarnessError {}

impl From<CoreError> for HarnessError {
    fn from(err: CoreError) -> Self {
        Self::Runtime(err.to_string())
    }
}

impl From<ActionError> for HarnessError {
    fn from(err: ActionError) -> Self {
        Self::Kernel(err)
    }
}

impl From<SemanticTreeError> for HarnessError {
    fn from(err: SemanticTreeError) -> Self {
        Self::SemanticTree(err)
    }
}

impl From<StoreError> for HarnessError {
    fn from(err: StoreError) -> Self {
        Self::Store(err.to_string())
    }
}

/// Summary returned by [`super::TestHarness::run_until_idle`] and
/// [`super::TestHarness::run_until_transitions_idle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleReport {
    pub steps: usize,
    pub elapsed: Duration,
    pub settled: bool,
    pub remaining_deadline: Option<Duration>,
}

/// Configuration for creating a [`super::TestHarness`].
#[derive(Clone)]
pub struct HarnessConfig {
    pub viewport: Size<f32>,
    pub scale_factor: f32,
    pub root_key: SemanticKey,
    pub root_label: String,
    pub metrics: SemanticRenderMetrics,
    pub actor: Actor,
    pub record_trace: bool,
    pub terminal_mode: bool,
    pub terminal_size: Option<(usize, usize)>,
    pub overrides: ViewOverrideRegistry,
    pub clipboard: Option<Arc<MemoryClipboard>>,
    pub os_capabilities: Option<Arc<MemoryOsCapabilities>>,
    pub text_layout_engine: Option<Arc<dyn TextLayoutEngine>>,
}

impl Default for HarnessConfig {
    fn default() -> Self {
        Self {
            viewport: Size::new(DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT),
            scale_factor: 1.0,
            root_key: SemanticKey::new("app/root").expect("default root key is valid"),
            root_label: "App Root".to_string(),
            metrics: SemanticRenderMetrics::desktop(),
            actor: Actor::human("test-user"),
            record_trace: true,
            terminal_mode: false,
            terminal_size: None,
            overrides: ViewOverrideRegistry::new(),
            clipboard: None,
            os_capabilities: None,
            text_layout_engine: None,
        }
    }
}

impl HarnessConfig {
    pub fn desktop(width: f32, height: f32) -> Self {
        Self {
            viewport: Size::new(width.max(1.0), height.max(1.0)),
            ..Self::default()
        }
    }

    pub fn terminal(cols: usize, rows: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Self {
            viewport: Size::new(cols as f32, rows as f32),
            scale_factor: 1.0,
            metrics: SemanticRenderMetrics::terminal(),
            terminal_mode: true,
            terminal_size: Some((cols, rows)),
            ..Self::default()
        }
    }

    pub fn with_scale_factor(mut self, scale_factor: f32) -> Self {
        self.scale_factor = sanitize_scale(scale_factor);
        self
    }

    pub fn with_root_key(mut self, key: SemanticKey, label: impl Into<String>) -> Self {
        self.root_key = key;
        self.root_label = label.into();
        self
    }

    pub fn with_actor(mut self, actor: Actor) -> Self {
        self.actor = actor;
        self
    }

    pub fn with_metrics(mut self, metrics: SemanticRenderMetrics) -> Self {
        self.metrics = metrics;
        self
    }

    pub fn with_terminal_size(mut self, cols: usize, rows: usize) -> Self {
        self.terminal_size = Some((cols.max(1), rows.max(1)));
        self
    }

    pub fn with_record_trace(mut self, record: bool) -> Self {
        self.record_trace = record;
        self
    }

    pub fn with_overrides(mut self, overrides: ViewOverrideRegistry) -> Self {
        self.overrides = overrides;
        self
    }

    /// Injects a pre-created [`MemoryClipboard`] so the tested application and harness share it.
    pub fn with_clipboard(mut self, clipboard: Arc<MemoryClipboard>) -> Self {
        self.clipboard = Some(clipboard);
        self
    }

    /// Injects a pre-created [`MemoryOsCapabilities`] double shared with the tested application.
    pub fn with_os_capabilities(mut self, os_capabilities: Arc<MemoryOsCapabilities>) -> Self {
        self.os_capabilities = Some(os_capabilities);
        self
    }

    /// Injects an explicit glyph-accurate [`TextLayoutEngine`] for layout, scene, and IME queries.
    pub fn with_text_layout_engine(mut self, engine: Arc<dyn TextLayoutEngine>) -> Self {
        self.text_layout_engine = Some(engine);
        self
    }
}

pub(super) fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}
