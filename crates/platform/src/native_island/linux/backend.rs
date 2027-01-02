//! X11 raw event and backend protocol seam decoupled from [`super::model::X11HostCore`].

use std::fmt::Debug;
use std::hash::Hash;

use super::super::{NativeIslandError, NativeViewKind};
use super::input::X11KeyInput;

/// Raw inbound X11 events polled from the dedicated X11 connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum X11RawEvent<W> {
    Expose { window: W },
    ButtonPress { window: W },
    FocusIn { window: W },
    FocusOut { window: W },
    KeyPress { window: W, input: X11KeyInput },
    DestroyNotify { window: W },
    ParentDestroyed,
}

/// Low-level X11 protocol seam decoupled from [`super::model::X11HostCore`] for cross-platform offline testing.
pub trait X11Backend {
    type WindowId: Copy + Eq + Hash + Debug;

    fn create_child_window(
        &mut self,
        rect: (i16, i16, u16, u16),
    ) -> Result<Self::WindowId, NativeIslandError>;

    /// Creates a controlled child X11 host container window for custom native views / XEmbed payloads.
    fn create_custom_child_window(
        &mut self,
        _rect: (i16, i16, u16, u16),
        _visible: bool,
        _kind: &NativeViewKind,
    ) -> Result<Self::WindowId, NativeIslandError> {
        Err(NativeIslandError::HostCreationFailed {
            detail: "custom X11 child container windows are unsupported by this backend".into(),
        })
    }

    fn configure_window(&mut self, window: Self::WindowId, rect: (i16, i16, u16, u16));
    fn redraw_text(
        &mut self,
        window: Self::WindowId,
        text: &str,
        placeholder: &str,
        caret: usize,
        focused: bool,
    );
    fn focus_window(&mut self, window: Self::WindowId);
    fn focus_parent(&mut self);
    fn set_window_visible(&mut self, _window: Self::WindowId, _visible: bool) {}
    fn destroy_window(&mut self, window: Self::WindowId);
    fn flush(&mut self);
    fn poll_raw_events(&mut self) -> Vec<X11RawEvent<Self::WindowId>>;
}
