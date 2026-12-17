//! Browser Platform Host utilities (`wasm32-unknown-unknown` only, ADR-0018 §§0, 4, 5).
//!
//! Ironside does not act as a web framework (no routing, SSR, DOM layout, or CSS); the browser
//! `<canvas>` and DOM input events serve strictly as a host pipe for GPU-rendered frames.

use std::time::Duration;

use ironside_core::component::{Clipboard, ClipboardText, DropPayload, DroppedFile};
use ironside_core::types::Error;
use wasm_bindgen::JsCast;

use crate::drop::{classify_dropped_text, decode_uri_list};

/// Desktop-only capabilities that are explicitly unsupported on browser hosts (ADR-0018 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebUnsupportedCapability {
    MultiWindow,
    NativeViewIsland,
    SystemTray,
    NativeMenu,
    WindowHide,
}

/// Returns a structured `Error::PlatformError` for capabilities unavailable in browsers.
pub fn unsupported_error(cap: WebUnsupportedCapability) -> Error {
    let label = match cap {
        WebUnsupportedCapability::MultiWindow => "multi-window",
        WebUnsupportedCapability::NativeViewIsland => "Native View Island",
        WebUnsupportedCapability::SystemTray => "system tray",
        WebUnsupportedCapability::NativeMenu => "native menu",
        WebUnsupportedCapability::WindowHide => "window hide",
    };
    Error::PlatformError(format!(
        "{label} is not supported on browser WebHost (ADR-0018)"
    ))
}

/// Reads monotonic host time from `window.performance.now()`.
pub fn performance_now() -> Duration {
    let ms = web_sys::window()
        .and_then(|w| w.performance())
        .map_or(0.0, |p| p.now());
    if ms.is_finite() && ms >= 0.0 {
        Duration::from_secs_f64(ms / 1000.0)
    } else {
        Duration::ZERO
    }
}

/// Browser [`Clipboard`] implementation: reads return [`ClipboardText::Deferred`] (pasted text is
/// delivered via DOM `paste` -> `ImeEventKind::Commit`); writes invoke `navigator.clipboard`.
#[derive(Debug, Default, Clone, Copy)]
pub struct WebClipboard;

impl Clipboard for WebClipboard {
    fn read_text(&self) -> ClipboardText {
        ClipboardText::Deferred
    }

    fn write_text(&self, text: &str) {
        if let Some(window) = web_sys::window() {
            let clipboard = window.navigator().clipboard();
            let _ = clipboard.write_text(text);
        }
    }
}

/// Extracts pasted plain text from a DOM `ClipboardEvent` for mapping to `ImeEventKind::Commit`.
pub fn extract_paste_text(event: &web_sys::ClipboardEvent) -> Option<String> {
    let data = event.clipboard_data()?;
    let text = data.get_data("text/plain").ok()?;
    (!text.is_empty()).then_some(text)
}

/// Extracts a [`DropPayload`] (files, URL, or plain text) from a DOM `DataTransfer`.
pub fn extract_drop_payload(
    transfer: &web_sys::DataTransfer,
    start_handle: u64,
) -> Option<DropPayload> {
    if let Some(file_list) = transfer.files()
        && file_list.length() > 0
    {
        let mut files = Vec::with_capacity(file_list.length() as usize);
        for idx in 0..file_list.length() {
            if let Some(file) = file_list.get(idx) {
                files.push(DroppedFile {
                    name: file.name(),
                    path: None,
                    size: Some(file.size().max(0.0) as u64),
                    handle: start_handle + u64::from(idx),
                });
            }
        }
        if !files.is_empty() {
            return Some(DropPayload::Files(files));
        }
    }

    if let Ok(uri_list) = transfer.get_data("text/uri-list")
        && let Some(payload) = decode_uri_list(&uri_list, start_handle)
    {
        return Some(payload);
    }

    if let Ok(plain) = transfer.get_data("text/plain") {
        return classify_dropped_text(&plain);
    }

    None
}

/// Resolves an existing `<canvas id="...">` or appends one to `document.body`.
pub fn ensure_canvas(canvas_id: &str) -> Result<web_sys::HtmlCanvasElement, Error> {
    let window =
        web_sys::window().ok_or_else(|| Error::PlatformError("missing browser `window`".into()))?;
    let document = window
        .document()
        .ok_or_else(|| Error::PlatformError("missing browser `document`".into()))?;
    if let Some(el) = document.get_element_by_id(canvas_id) {
        return el.dyn_into::<web_sys::HtmlCanvasElement>().map_err(|_| {
            Error::PlatformError(format!(
                "element `#{canvas_id}` is not an HTMLCanvasElement"
            ))
        });
    }
    let canvas: web_sys::HtmlCanvasElement = document
        .create_element("canvas")
        .map_err(|_| Error::PlatformError("failed to create `<canvas>`".into()))?
        .dyn_into()
        .map_err(|_| Error::PlatformError("created element is not an HTMLCanvasElement".into()))?;
    canvas.set_id(canvas_id);
    if let Some(body) = document.body() {
        let _ = body.append_child(&canvas);
    }
    Ok(canvas)
}
