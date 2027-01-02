//! Lightweight single-crate public entry point for **Ironside** (ADR-0038, ADR-0043, ADR-0052, ADR-0053).
//!
//! Assembles published Layer 1–4 crates behind a concise `prelude`, native desktop window launcher
//! with default AccessKit accessibility, programmable [`DesktopSession`] for testing, and
//! [`HeadlessSession`] for Sans-I/O `AgentKernel` governance.
//!
//! For declarative UI authoring, **prefer the [`rsx!`] proc-macro** (from `ironside-widget-macros`,
//! re-exported in [`prelude`]), which compiles at build time with zero runtime overhead directly
//! into native widget trees.
//!
//! **Stability Tier:** Tier 2 (0.x convergence toward 1.0 freeze — see `docs/STABILITY.md`).

mod app;
mod headless;
mod rsx;
mod session;
#[cfg(all(feature = "desktop", not(target_arch = "wasm32")))]
mod window;

pub use ironside_core as core;
pub use ironside_engine as engine;
pub use ironside_kernel as kernel;
#[cfg(feature = "desktop")]
pub use ironside_platform as platform;
#[cfg(feature = "protocol")]
pub use ironside_protocol as protocol;
pub use ironside_reactivity as reactivity;
#[cfg(feature = "desktop")]
pub use ironside_render_gpu as gpu;
#[cfg(feature = "software")]
pub use ironside_render_software as software;
#[cfg(feature = "terminal")]
pub use ironside_render_terminal as terminal;
pub use ironside_widget as widget;
pub use ironside_widget_macros as macros;
pub use serde_json;

pub use app::{AppBuilder, IronsideApp, is_headless_environment, run_window};
pub use headless::HeadlessSession;
pub use session::{DesktopSession, HeadlessRunReport};

#[doc(hidden)]
pub mod __private {
    pub use ironside_widget;
}

/// Builds a theme-tokenized clickable button [`ironside_core::component::WidgetNode`].
pub fn button(
    label: impl Into<String>,
    handler: impl Fn() + 'static,
) -> ironside_core::component::WidgetNode {
    ironside_core::component::WidgetNode::component(
        ironside_widget::Button::new(label).on_click(handler),
    )
}

/// Builds a reactive single-line text input [`ironside_core::component::WidgetNode`] bound to `editor`.
pub fn text_input(
    editor: ironside_reactivity::Signal<ironside_core::text::TextEditor>,
) -> ironside_core::component::WidgetNode {
    ironside_core::component::WidgetNode::component(ironside_widget::TextInput::new(editor))
}

/// Curated single-import prelude for building pure-native Ironside desktop and Agent-First apps.
pub mod prelude {
    pub use crate::{
        AppBuilder, DesktopSession, HeadlessRunReport, HeadlessSession, IronsideApp, button,
        is_headless_environment, rsx, run_window, text_input,
    };
    pub use ironside_core::a11y::{
        A11yActionKind, A11yActionPayload, A11yActionRequestDto, AccessibilityTree,
        AccessibilityTreeUpdate,
    };
    pub use ironside_core::agent::{
        ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
        CapabilityPolicy, CapabilityRule, DispatchOutcome, Revision, SemanticSummary,
    };
    pub use ironside_core::component::{
        BuildContext, Component, Event, EventPropagation, PointerButton, PointerEvent,
        PointerEventKind, WidgetNode, WidgetSemantics,
    };
    pub use ironside_core::geometry::{Insets, Point, Rect, Size};
    pub use ironside_core::semantic::{
        ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree,
        SemanticTreeBuilder, SemanticTreeError,
    };
    pub use ironside_core::style::{Color, Style};
    pub use ironside_core::system_ui::{
        DisplayInfo, EdgeToEdgeMode, HapticFeedbackKind, KeyboardInsets, PlatformCapabilities,
        SafeAreaInsets, ScreenOrientation, SystemAppearance, SystemBarStyle, SystemBarsConfig,
        TitleBarMode, WindowDecorations, WindowInsets,
    };
    pub use ironside_core::text::TextEditor;
    pub use ironside_core::types::Error;
    pub use ironside_core::viewport::{TargetPlatform, current_target_platform};
    pub use ironside_kernel::{
        AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle,
    };
    pub use ironside_reactivity::{
        Effect, Memo, ReadSignal, Scope, Signal, WriteSignal, batch, signal, split_signal,
    };
    pub use ironside_widget::ergonomics::{grid, grid_cols};
    pub use ironside_widget::{
        Badge, Button, ButtonVariant, Card, Checkbox, Divider, Interactive, IntoRsxChildren,
        KernelSurface, KernelSurfaceSync, SemanticRenderMetrics, StyledNode, Switch,
        SystemColorScheme, TextInput, ThemeMode, ViewOverrideRegistry, col, current_theme_tokens,
        on_click, on_event, primary_button, row, set_system_color_scheme, set_theme_mode, spacer,
        spacer_px, stack, text,
    };
}
