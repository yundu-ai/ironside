//! Zero-subprocess multimodal desktop clipboard (text, HTML, RGBA8 images, and file lists)
//! unified under [`OsCapabilityHost`] (ADR-0035).
//!
//! Uses `arboard` (`SystemClipboard`) when `desktop-clipboard` is enabled across macOS, Windows,
//! and Linux; falls back directly to native AppKit `NSPasteboard` (macOS) and Win32
//! `OpenClipboard` (`CF_UNICODETEXT` / `HTML Format` / `CF_DIB` / `CF_HDROP`) on Windows when
//! `desktop-clipboard` is disabled, degrading cleanly to `Unavailable`/`Unsupported` when headless.

#[cfg(all(target_os = "linux", not(feature = "desktop-clipboard")))]
mod linux;
#[cfg(all(target_os = "macos", not(feature = "desktop-clipboard")))]
mod macos;
#[cfg(any(all(target_os = "windows", not(feature = "desktop-clipboard")), test))]
pub(crate) mod windows;

#[cfg(test)]
mod tests;

use ironside_core::os_capabilities::{
    ClipboardFormat, ClipboardPayload, OsCapabilityError, OsCapabilityResult,
};

/// Validates a multimodal [`ClipboardPayload`] prior to invoking OS clipboard APIs.
pub fn validate_clipboard_payload(payload: &ClipboardPayload) -> OsCapabilityResult<()> {
    match payload {
        ClipboardPayload::Text { .. } | ClipboardPayload::Html { .. } => Ok(()),
        ClipboardPayload::Image(img) => {
            if img.is_valid() {
                Ok(())
            } else {
                Err(OsCapabilityError::InvalidInput)
            }
        }
        ClipboardPayload::Files { paths } => {
            if paths.is_empty()
                || paths
                    .iter()
                    .any(|p| p.trim().is_empty() || p.contains('\0'))
            {
                return Err(OsCapabilityError::InvalidInput);
            }
            Ok(())
        }
    }
}

/// Reads multimodal desktop clipboard contents without spawning external subprocesses.
pub fn clipboard_read(format: ClipboardFormat) -> OsCapabilityResult<Option<ClipboardPayload>> {
    #[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
    {
        read_via_arboard(format)
    }
    #[cfg(not(all(feature = "desktop-clipboard", not(target_arch = "wasm32"))))]
    {
        #[cfg(target_os = "macos")]
        {
            macos::read(format)
        }
        #[cfg(target_os = "windows")]
        {
            windows::read(format)
        }
        #[cfg(target_os = "linux")]
        {
            linux::read(format)
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            let _ = format;
            Err(OsCapabilityError::Unsupported)
        }
    }
}

/// Writes multimodal desktop clipboard contents without spawning external subprocesses.
pub fn clipboard_write(payload: &ClipboardPayload) -> OsCapabilityResult<()> {
    validate_clipboard_payload(payload)?;

    #[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
    {
        write_via_arboard(payload)
    }
    #[cfg(not(all(feature = "desktop-clipboard", not(target_arch = "wasm32"))))]
    {
        #[cfg(target_os = "macos")]
        {
            macos::write(payload)
        }
        #[cfg(target_os = "windows")]
        {
            windows::write(payload)
        }
        #[cfg(target_os = "linux")]
        {
            linux::write(payload)
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            let _ = payload;
            Err(OsCapabilityError::Unsupported)
        }
    }
}

#[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
fn read_via_arboard(format: ClipboardFormat) -> OsCapabilityResult<Option<ClipboardPayload>> {
    use ironside_core::component::{Clipboard, ClipboardText};
    use ironside_core::os_capabilities::ClipboardImagePayload;

    let clip = crate::desktop_services::SystemClipboard::try_new()
        .ok_or(OsCapabilityError::Unavailable)?;
    match format {
        ClipboardFormat::Text => match clip.read_text() {
            ClipboardText::Ready(text) => Ok(text.map(|text| ClipboardPayload::Text { text })),
            ClipboardText::Deferred => Ok(None),
        },
        ClipboardFormat::Html => Ok(clip.read_html().map(|html| ClipboardPayload::Html {
            html,
            alt_text: None,
        })),
        ClipboardFormat::ImageRgba => Ok(clip.read_image().map(|img| {
            ClipboardPayload::Image(ClipboardImagePayload {
                width: img.width,
                height: img.height,
                rgba: img.rgba,
            })
        })),
        ClipboardFormat::Files => Ok(clip.read_file_list().map(|paths| ClipboardPayload::Files {
            paths: paths
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
        })),
    }
}

#[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
fn write_via_arboard(payload: &ClipboardPayload) -> OsCapabilityResult<()> {
    use ironside_core::component::{Clipboard, ClipboardImage};

    let clip = crate::desktop_services::SystemClipboard::try_new()
        .ok_or(OsCapabilityError::Unavailable)?;
    match payload {
        ClipboardPayload::Text { text } => {
            clip.write_text(text);
            Ok(())
        }
        ClipboardPayload::Html { html, alt_text } => {
            clip.write_html(html, alt_text.as_deref());
            Ok(())
        }
        ClipboardPayload::Image(img) => {
            let image = ClipboardImage::new(img.width, img.height, img.rgba.clone())
                .ok_or(OsCapabilityError::InvalidInput)?;
            clip.write_image(&image);
            Ok(())
        }
        ClipboardPayload::Files { paths } => {
            let list: Vec<std::path::PathBuf> =
                paths.iter().map(std::path::PathBuf::from).collect();
            clip.write_file_list(&list);
            Ok(())
        }
    }
}
