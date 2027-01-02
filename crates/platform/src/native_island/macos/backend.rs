//! Pure-Rust macOS Cocoa coordinate conversion and AppKit backend protocol seam.

use std::fmt::Debug;
use std::hash::Hash;
use std::rc::Rc;

use ironside_core::geometry::Rect;

use super::super::{NativeIslandError, NativeViewKind};

pub(super) fn sanitize_height(content_height: f32) -> f32 {
    if content_height.is_finite() {
        content_height.max(0.0)
    } else {
        0.0
    }
}

/// Converts a top-left logical rectangle into a Cocoa bottom-left (`isFlipped == false`) `NSView` point rectangle.
pub fn logical_to_cocoa_rect(rect: Rect<f32>, content_height: f32) -> (f64, f64, f64, f64) {
    let x = f64::from(rect.x.max(0.0));
    let w = f64::from(rect.width.max(0.0));
    let h = f64::from(rect.height.max(0.0));
    let y = f64::from((content_height - (rect.y + rect.height)).max(0.0));
    (x, y, w, h)
}

/// Converts a top-left logical rectangle into the parent `NSView`'s coordinate space.
///
/// Flipped parents (such as `winit`'s `WinitView`, where `isFlipped == true`) already use a
/// top-left origin and require no Y-axis inversion; non-flipped Cocoa views invert Y against
/// `content_height`.
pub fn logical_to_view_rect(
    rect: Rect<f32>,
    content_height: f32,
    parent_is_flipped: bool,
) -> (f64, f64, f64, f64) {
    if parent_is_flipped {
        (
            f64::from(rect.x.max(0.0)),
            f64::from(rect.y.max(0.0)),
            f64::from(rect.width.max(0.0)),
            f64::from(rect.height.max(0.0)),
        )
    } else {
        logical_to_cocoa_rect(rect, content_height)
    }
}

/// Inbound notifications delivered by AppKit text-editing delegates (`NSControlTextEditingDelegate`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MacOsRawEvent<H> {
    DidBeginEditing {
        handle: H,
    },
    DidChangeText {
        handle: H,
        text: String,
    },
    DidEndEditing {
        handle: H,
        final_text: Option<String>,
    },
    Focused {
        handle: H,
    },
    Blurred {
        handle: H,
    },
}

/// Low-level AppKit seam decoupled from [`super::model::MacOsHostCore`] for cross-platform offline testing.
pub trait MacOsBackend {
    type Handle: Copy + Eq + Hash + Debug;

    fn create_text_field(
        &mut self,
        rect: (f64, f64, f64, f64),
        value: &str,
        placeholder: &str,
    ) -> Result<Self::Handle, NativeIslandError>;

    fn create_custom_view(
        &mut self,
        rect: (f64, f64, f64, f64),
        visible: bool,
        kind: &NativeViewKind,
    ) -> Result<Self::Handle, NativeIslandError>;

    fn set_frame(&mut self, handle: Self::Handle, rect: (f64, f64, f64, f64));
    fn set_text(&mut self, handle: Self::Handle, value: &str);
    fn get_text(&self, handle: Self::Handle) -> Option<String>;
    fn is_focused(&self, handle: Self::Handle) -> bool;
    fn blur(&mut self, handle: Self::Handle);
    fn set_visible(&mut self, handle: Self::Handle, visible: bool);
    fn destroy_view(&mut self, handle: Self::Handle);
    fn drain_delegate_events(&mut self) -> Vec<MacOsRawEvent<Self::Handle>>;

    /// Returns whether the parent `NSView` uses flipped (top-left origin) coordinates.
    fn is_parent_flipped(&self) -> bool {
        false
    }

    /// Toggles echo suppression while Rust programmatically writes `NSTextField::setStringValue`.
    fn set_echo_suppressed(&mut self, _suppressed: bool) {}

    /// Registers a wake callback invoked immediately when an AppKit delegate notification arrives.
    fn set_wake_callback(&mut self, _callback: Rc<dyn Fn()>) {}

    /// Triggers the registered wake callback if fallback reconciliation discovers state drift.
    fn trigger_wake(&self) {}
}

pub(super) struct EchoSuppressionGuard<'a, B: MacOsBackend + ?Sized> {
    backend: &'a mut B,
}

impl<'a, B: MacOsBackend + ?Sized> EchoSuppressionGuard<'a, B> {
    pub(super) fn new(backend: &'a mut B) -> Self {
        backend.set_echo_suppressed(true);
        Self { backend }
    }

    pub(super) fn backend_mut(&mut self) -> &mut B {
        self.backend
    }
}

impl<B: MacOsBackend + ?Sized> Drop for EchoSuppressionGuard<'_, B> {
    fn drop(&mut self) {
        self.backend.set_echo_suppressed(false);
    }
}
