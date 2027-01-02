//! Pure-Rust Win32 coordinate conversion, UTF-16 codec, control ID allocator, and backend seam.

use std::collections::HashSet;
use std::fmt::Debug;
use std::hash::Hash;

use ironside_core::geometry::Rect;
use ironside_core::native_control::DatePickerMode;

use super::super::{NativeIslandError, NativeViewKind};

pub(super) fn sanitize_scale(scale_factor: f32) -> f32 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    }
}

fn round_to_i32(value: f32, scale: f32) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let scaled = (f64::from(value) * f64::from(scale)).round();
    scaled.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// Converts a logical rectangle and HiDPI `scale_factor` into Win32 physical child-window coordinates.
pub fn logical_to_win32_rect(rect: Rect<f32>, scale_factor: f32) -> (i32, i32, i32, i32) {
    let scale = sanitize_scale(scale_factor);
    let x = round_to_i32(rect.x, scale);
    let y = round_to_i32(rect.y, scale);
    let width = round_to_i32(rect.width, scale).max(0);
    let height = round_to_i32(rect.height, scale).max(0);
    (x, y, width, height)
}

/// Encodes a Rust string into a NUL-terminated UTF-16 buffer for Win32 APIs.
///
/// Embedded NUL characters are stripped to preserve Win32 C-string semantics while keeping CJK
/// characters and non-BMP UTF-16 surrogate pairs intact.
pub fn encode_utf16_null(text: &str) -> Vec<u16> {
    let mut out = Vec::with_capacity(text.len() + 1);
    let mut unit_buf = [0u16; 2];
    for ch in text.chars() {
        if ch == '\0' {
            continue;
        }
        let encoded = ch.encode_utf16(&mut unit_buf);
        out.extend_from_slice(encoded);
    }
    out.push(0);
    out
}

/// Decodes a Win32 UTF-16 buffer up to the first NUL terminator without panicking on lone surrogates.
pub fn decode_utf16_slice(buf: &[u16]) -> String {
    let end = buf.iter().position(|&unit| unit == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Allocates unique non-zero Win32 child control IDs.
#[derive(Debug, Default)]
pub struct Win32ControlIdAllocator {
    next: u16,
    in_use: HashSet<u16>,
}

impl Win32ControlIdAllocator {
    pub fn new() -> Self {
        Self {
            next: 1001,
            in_use: HashSet::new(),
        }
    }

    pub fn allocate(&mut self) -> Result<u16, NativeIslandError> {
        for _ in 0..u16::MAX {
            let candidate = self.next;
            self.next = self.next.wrapping_add(1);
            if candidate == 0 {
                continue;
            }
            if self.in_use.insert(candidate) {
                return Ok(candidate);
            }
        }
        Err(NativeIslandError::HostCreationFailed {
            detail: "exhausted Win32 child control IDs".into(),
        })
    }

    pub fn release(&mut self, control_id: u16) {
        self.in_use.remove(&control_id);
    }
}

/// Concrete Win32 child control class mapped from the 6 unified `.native()` controls (ADR-0041).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Win32ControlClass {
    /// Win32 `EDIT` single-line control (optionally with `ES_PASSWORD`).
    SingleLineEdit { password: bool },
    /// Win32 `EDIT` multi-line control (`ES_MULTILINE | WS_VSCROLL`).
    MultiLineEdit,
    /// Win32 `SysDateTimePick32` common control.
    DateTimePicker { mode: DatePickerMode },
    /// Win32 `COMBOBOX` (`CBS_DROPDOWNLIST`) control.
    ComboBox,
    /// Win32 `BUTTON` (`BS_AUTOCHECKBOX`) control.
    CheckBox,
}

/// Raw inbound events captured by the parent `HWND` subclass procedure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Win32RawEvent<H> {
    TextChanged {
        handle: H,
    },
    Focused {
        handle: H,
    },
    Blurred {
        handle: H,
    },
    /// Raw `WM_COMMAND` notification (`EN_*`, `CBN_*`, `BN_*`) routed by control class.
    Command {
        handle: H,
        notify_code: u32,
    },
    /// Parsed `WM_NOTIFY` (`DTN_DATETIMECHANGE`) date update from `SysDateTimePick32`.
    DateTimeChanged {
        handle: H,
        year: i32,
        month: u8,
        day: u8,
    },
    /// Parsed `WM_NOTIFY` (`NM_SETFOCUS` / `NM_KILLFOCUS`) focus change.
    NotifyFocus {
        handle: H,
        focused: bool,
    },
    ParentDestroyed,
}

/// Low-level Win32 FFI seam decoupled from [`super::model::Win32HostCore`] for cross-platform offline testing.
pub trait Win32Backend {
    type Handle: Copy + Eq + Hash + Debug;

    fn ensure_parent_clip_children(&mut self) -> Result<(), NativeIslandError>;
    fn install_subclass(&mut self) -> Result<(), NativeIslandError>;
    fn remove_subclass(&mut self);
    fn create_edit(
        &mut self,
        control_id: u16,
        rect: (i32, i32, i32, i32),
        value_utf16: &[u16],
        placeholder_utf16: &[u16],
    ) -> Result<Self::Handle, NativeIslandError>;

    /// Creates a controlled Win32 child host container (`STATIC` child `HWND`) for custom native views.
    fn create_custom_container(
        &mut self,
        _control_id: u16,
        _rect: (i32, i32, i32, i32),
        _visible: bool,
        _kind: &NativeViewKind,
    ) -> Result<Self::Handle, NativeIslandError> {
        Err(NativeIslandError::HostCreationFailed {
            detail: "custom Win32 child container views are unsupported by this backend".into(),
        })
    }

    /// Creates one of the 6 standard Win32 native controls (`EDIT`, `SysDateTimePick32`,
    /// `COMBOBOX`, `BUTTON` checkbox).
    fn create_control(
        &mut self,
        _control_id: u16,
        _rect: (i32, i32, i32, i32),
        _visible: bool,
        _class: Win32ControlClass,
    ) -> Result<Self::Handle, NativeIslandError> {
        Err(NativeIslandError::HostCreationFailed {
            detail: "unified Win32 native controls are unsupported by this backend".into(),
        })
    }

    fn set_control_enabled(&mut self, _handle: Self::Handle, _enabled: bool) {}
    fn set_control_placeholder(&mut self, _handle: Self::Handle, _placeholder_utf16: &[u16]) {}
    fn set_combo_items(
        &mut self,
        _handle: Self::Handle,
        _items_utf16: &[Vec<u16>],
        _selected_index: Option<usize>,
    ) {
    }
    fn get_combo_selection(&self, _handle: Self::Handle) -> Option<usize> {
        None
    }
    fn set_checkbox_checked(&mut self, _handle: Self::Handle, _checked: bool) {}
    fn get_checkbox_checked(&self, _handle: Self::Handle) -> bool {
        false
    }
    fn set_date_time(&mut self, _handle: Self::Handle, _year: i32, _month: u8, _day: u8) {}
    fn get_date_time(&self, _handle: Self::Handle) -> Option<(i32, u8, u8)> {
        None
    }

    fn move_edit(&mut self, handle: Self::Handle, rect: (i32, i32, i32, i32));
    fn set_edit_text(&mut self, handle: Self::Handle, value_utf16: &[u16]);
    fn get_edit_text(&self, handle: Self::Handle) -> Vec<u16>;
    fn is_focused(&self, handle: Self::Handle) -> bool;
    fn focus_parent(&mut self);
    fn set_edit_visible(&mut self, _handle: Self::Handle, _visible: bool) {}
    fn destroy_edit(&mut self, handle: Self::Handle);
    fn drain_raw_events(&mut self) -> Vec<Win32RawEvent<Self::Handle>>;

    /// Toggles synchronous `WM_COMMAND`/`WM_NOTIFY` echo suppression while writing state from Rust.
    fn set_echo_suppressed(&mut self, _suppressed: bool) {}

    /// Reports whether the parent `HWND` is still alive (false after `WM_NCDESTROY`).
    fn is_parent_alive(&self) -> bool {
        true
    }
}

pub(super) struct EchoSuppressionGuard<'a, B: Win32Backend + ?Sized> {
    backend: &'a mut B,
}

impl<'a, B: Win32Backend + ?Sized> EchoSuppressionGuard<'a, B> {
    pub(super) fn new(backend: &'a mut B) -> Self {
        backend.set_echo_suppressed(true);
        Self { backend }
    }

    pub(super) fn backend_mut(&mut self) -> &mut B {
        self.backend
    }
}

impl<B: Win32Backend + ?Sized> Drop for EchoSuppressionGuard<'_, B> {
    fn drop(&mut self) {
        self.backend.set_echo_suppressed(false);
    }
}
