//! Configuration, error, and idle-report types for [`super::TestHarness`].

use std::fmt;
use std::time::Duration;

use crate::harness::sanitize_scale;
use crate::locator::Locator;
use ironside_core::agent::{ActionError, Actor};
use ironside_core::geometry::Size;
use ironside_core::semantic::{SemanticKey, SemanticTreeError};
use ironside_core::types::{Error as CoreError, WidgetId};

pub(crate) const DEFAULT_VIEWPORT_WIDTH: f32 = 800.0;
pub(crate) const DEFAULT_VIEWPORT_HEIGHT: f32 = 600.0;
use ironside_kernel::{KernelHandle, StoreError};
use ironside_widget::{
    KernelSurfaceSync, SemanticRenderMetrics, ViewOverrideRegistry, WidgetSurfaceBridge,
};

#[derive(Debug)]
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

/// Summary returned by [`TestHarness::run_until_idle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleReport {
    pub steps: usize,
    pub elapsed: Duration,
    pub settled: bool,
    pub remaining_deadline: Option<Duration>,
}

/// Configuration for creating a [`TestHarness`].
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
}

pub(crate) enum KernelAttachment {
    None,
    KernelSurface {
        handle: KernelHandle,
        sync: KernelSurfaceSync,
    },
    WidgetSurface {
        handle: KernelHandle,
        bridge: WidgetSurfaceBridge,
    },
}
