//! Public facade crate re-exporting the Ironside UI runtime, layout, rendering, and agent kernel APIs.

#[cfg(not(target_arch = "wasm32"))]
pub mod app_controller;
pub mod application;
pub mod desktop_host;
#[cfg(not(target_arch = "wasm32"))]
pub mod mobile_bridge;
pub mod plugin_bridge;
pub mod todo_app;

#[cfg(not(target_arch = "wasm32"))]
pub use app_controller::{AppController, AppLifecycleState, RedrawCallback, TouchPhase};
pub use application::{Application, ApplicationStep};
pub use desktop_host::{CloseAction, DesktopApp, WindowEntry, WindowRegistry, WindowRegistryError};
#[cfg(not(target_arch = "wasm32"))]
pub use desktop_host::{DesktopWakeEvent, WinitHost};
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub use desktop_host::{WebHost, WebWakeEvent};
pub use ironside_render_gpu::{
    CosmicTextMeasurer, GpuRenderer, HeadlessFrame, SurfaceLifecycle, SurfaceState,
};
pub use ironside_widget::semantic_surface::{
    KernelSurface, KernelSurfaceSync, SemanticRenderMetrics, SemanticViewContext,
    ViewOverrideRegistry,
};
pub use ironside_widget::surface_app::{
    WidgetActionCommand, WidgetSurfaceApp, WidgetSurfaceBridge, WidgetSurfaceQueue,
};
pub use plugin_bridge::KernelPluginBridge;

pub use ironside_core::a11y::{AccessibilityTree, AccessibleNode, Role, State};
pub use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionOutcome, ActionRequest, ActionRisk, Actor, ActorKind,
    Revision, TraceContext,
};
pub use ironside_core::component::{
    BuildContext, Component, VoidComponent, WidgetNode, WidgetSemantics,
};
pub use ironside_core::geometry::{Insets, Point, Rect, Size, Transform};
pub use ironside_core::render::Renderer;
pub use ironside_core::scene::{Clip, DrawCall, ImageId, PathOp, RenderScene, TransformOp};
pub use ironside_core::semantic::{
    ActionBinding, NodeId, SemanticKey, SemanticKeyError, SemanticNode, SemanticNodeDraft,
    SemanticRole, SemanticState, SemanticTree, SemanticTreeBuilder, SemanticTreeError,
};
pub use ironside_core::style::{
    Border, BorderSides, BorderStyle, BoxShadow, Color, CornerRadii, CursorShape, FlexAlign,
    FlexDirection, FlexLayout, FontWeight, GridLayout, GridTrack, LayoutMode, LinearGradient,
    Overflow, Position, StackAlign, StackLayout, StateStyle, Style, TextOverflow,
    WidgetInteractionState,
};
pub use ironside_core::text::{TextAlign, TextEditor, TextMetrics, TextStyle};
pub use ironside_core::types::{ComponentId, Error, IdGenerator, WidgetId};
pub use ironside_core::widget::{Widget, WidgetKind, WidgetTree};
pub use ironside_engine::layout::{
    ComputedGeometry, Constraints, LayoutTree, MonospaceTextMeasurer, Placement, PlacementAlign,
    PlacementSide, SceneBuilder, TextMeasurer, place,
};
pub use ironside_engine::memory_renderer::MemoryRenderer;
pub use ironside_engine::runtime::{
    ChangeSubscription, Clipboard, ClipboardText, DoubleClickConfig, DropPayload, DroppedFile,
    EditCommand, Event, EventPropagation, ExternalDropEvent, ExternalDropKind, FocusEvent,
    ImeEvent, ImeEventKind, Key, KeyboardEvent, Keymap, MemoryClipboard, Modifiers as KeyModifiers,
    PointerButton, PointerEvent, PointerEventKind, PointerType, Runtime, ScrollDelta, TimerId,
    WheelEvent, WidgetChanges, WindowEvent,
};
pub use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata};
pub use ironside_platform::{
    Event as PlatformEvent, InputEvent, KeyboardEvent as PlatformKeyboardEvent, LifecycleEvent,
    MockNativeViewHost, Modifiers, NativeHostCall, NativeIslandManager, NativeTextInputState,
    NativeViewHost, PlatformFileDrop, PlatformHost, PlatformImeEvent,
    PointerEvent as PlatformPointerEvent, WindowConfig, WindowEvent as PlatformWindowEvent,
};
pub use ironside_plugins::api::{ExtensionPointId, PluginId, PluginMetadata, PluginVersion};
pub use ironside_protocol as protocol;
pub use ironside_reactivity::{
    ReadSignal, Signal, Subscription, WriteSignal, signal, split_signal, with_observer,
};
pub use ironside_render_terminal::{
    Cell, CellBuffer, CellRect, TerminalApp, TerminalColorMode, TerminalInput, TerminalRenderer,
    TerminalTextMeasurer,
};
#[cfg(not(target_arch = "wasm32"))]
pub use ironside_render_terminal::{TerminalHost, map_crossterm_event};
pub use ironside_widget as widget;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_application_creation() {
        let _app = Application::new();
    }
}
