//! Zero-subprocess desktop system share sheet and native file/media/save picker adapters
//! unified under [`OsCapabilityHost`] (ADR-0035).
//!
//! - macOS: AppKit `NSSharingServicePicker` + `rfd` (`NSOpenPanel` / `NSSavePanel`)
//! - Windows: WinRT `IDataTransferManagerInterop` / Win32 `ShellExecuteW` + `rfd`
//! - Linux: Pure-Rust Session D-Bus `org.freedesktop.portal.OpenURI` (`ask=true`) + `rfd` XDG
//!   FileChooser portal

#[cfg(any(target_os = "linux", test))]
pub(crate) mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod mime;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(test)]
mod tests;

pub use mime::{infer_mime_type, sniff_mime_type};

use std::path::Path;

use ironside_core::os_capabilities::{
    FileFilterSpec, FilePickerRequest, MediaKind, MediaPickerRequest, OsCapabilityError,
    OsCapabilityResult, PickedItem, SaveFileRequest, ShareRequest, ShareResult,
};

use super::deeplink::validate_outbound_url;

/// Invokes a native desktop share sheet or reports structured unavailability when headless.
pub fn share(request: &ShareRequest) -> OsCapabilityResult<ShareResult> {
    if request.is_empty() {
        return Err(OsCapabilityError::InvalidInput);
    }
    if let Some(url) = &request.url {
        let _ = validate_outbound_url(url)?;
    }
    if request
        .file_paths
        .iter()
        .any(|p| p.trim().is_empty() || p.contains('\0'))
    {
        return Err(OsCapabilityError::InvalidInput);
    }

    #[cfg(target_os = "macos")]
    {
        macos::share(request)
    }
    #[cfg(target_os = "windows")]
    {
        windows::share(request)
    }
    #[cfg(target_os = "linux")]
    {
        linux::share(request)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = request;
        Err(OsCapabilityError::Unsupported)
    }
}

/// Opens native file or folder pickers when `desktop-dialogs` is enabled.
pub fn pick_files(request: &FilePickerRequest) -> OsCapabilityResult<Vec<PickedItem>> {
    validate_optional_path_field(request.default_directory.as_deref())?;

    #[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
    {
        ensure_picker_session_available()?;
        let dlg = build_pick_files_dialog_request(request);
        let paths: Vec<std::path::PathBuf> = if request.directory {
            crate::desktop_services::pick_folder(&dlg)
                .into_iter()
                .collect()
        } else if request.multiple {
            crate::desktop_services::pick_files(&dlg).unwrap_or_default()
        } else {
            crate::desktop_services::pick_file(&dlg)
                .into_iter()
                .collect()
        };
        Ok(paths.iter().map(|p| path_to_picked_item(p)).collect())
    }
    #[cfg(not(all(feature = "desktop-dialogs", not(target_arch = "wasm32"))))]
    {
        Err(OsCapabilityError::Unsupported)
    }
}

/// Opens native media pickers with image/video extension filters when `desktop-dialogs` is enabled.
pub fn pick_media(request: &MediaPickerRequest) -> OsCapabilityResult<Vec<PickedItem>> {
    let filter = media_filter_spec(request.kind);
    let file_req = FilePickerRequest {
        title: request.title.clone(),
        multiple: request.multiple,
        directory: false,
        filters: vec![filter],
        default_directory: None,
    };
    let mut items = pick_files(&file_req)?;
    if let Some(max) = request.max_items {
        items.truncate(max as usize);
    }
    Ok(items)
}

/// Opens native save-file dialog when `desktop-dialogs` is enabled.
pub fn save_file(request: &SaveFileRequest) -> OsCapabilityResult<Option<PickedItem>> {
    validate_optional_path_field(request.default_directory.as_deref())?;
    validate_optional_path_field(request.suggested_name.as_deref())?;

    #[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
    {
        ensure_picker_session_available()?;
        let dlg = build_save_file_dialog_request(request);
        Ok(crate::desktop_services::save_file(&dlg).map(|p| path_to_picked_item(&p)))
    }
    #[cfg(not(all(feature = "desktop-dialogs", not(target_arch = "wasm32"))))]
    {
        Err(OsCapabilityError::Unsupported)
    }
}

/// Builds the media extension filter corresponding to [`MediaKind`].
pub fn media_filter_spec(kind: MediaKind) -> FileFilterSpec {
    let (label, exts): (&str, &[&str]) = match kind {
        MediaKind::Image => ("Images", &["png", "jpg", "jpeg", "webp", "gif", "heic"]),
        MediaKind::Video => ("Videos", &["mp4", "mov", "mkv", "webm"]),
        MediaKind::Any => (
            "Media",
            &[
                "png", "jpg", "jpeg", "webp", "gif", "heic", "mp4", "mov", "mkv", "webm",
            ],
        ),
    };
    FileFilterSpec {
        label: label.to_string(),
        extensions: exts.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn validate_optional_path_field(value: Option<&str>) -> OsCapabilityResult<()> {
    if let Some(raw) = value
        && (raw.trim().is_empty() || raw.contains('\0'))
    {
        return Err(OsCapabilityError::InvalidInput);
    }
    Ok(())
}

#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
fn ensure_picker_session_available() -> OsCapabilityResult<()> {
    #[cfg(target_os = "linux")]
    {
        let has_gui = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
            || std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
            || std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty());
        if !has_gui {
            return Err(OsCapabilityError::Unavailable);
        }
    }
    Ok(())
}

#[cfg(any(all(feature = "desktop-dialogs", not(target_arch = "wasm32")), test))]
pub(crate) fn build_pick_files_dialog_request(
    request: &FilePickerRequest,
) -> crate::desktop_services::FileDialogRequest {
    build_dialog_request(
        request.title.as_deref(),
        None,
        request.default_directory.as_deref(),
        &request.filters,
    )
}

#[cfg(any(all(feature = "desktop-dialogs", not(target_arch = "wasm32")), test))]
pub(crate) fn build_save_file_dialog_request(
    request: &SaveFileRequest,
) -> crate::desktop_services::FileDialogRequest {
    build_dialog_request(
        request.title.as_deref(),
        request.suggested_name.as_deref(),
        request.default_directory.as_deref(),
        &request.filters,
    )
}

#[cfg(any(all(feature = "desktop-dialogs", not(target_arch = "wasm32")), test))]
fn build_dialog_request(
    title: Option<&str>,
    default_name: Option<&str>,
    default_directory: Option<&str>,
    filters: &[FileFilterSpec],
) -> crate::desktop_services::FileDialogRequest {
    let mut dlg = crate::desktop_services::FileDialogRequest::new();
    if let Some(t) = title {
        dlg = dlg.title(t);
    }
    if let Some(n) = default_name {
        dlg = dlg.default_file_name(n);
    }
    if let Some(dir) = default_directory {
        dlg = dlg.default_directory(dir);
    }
    for f in filters {
        dlg = dlg.filter(crate::desktop_services::FileDialogFilter::new(
            f.label.clone(),
            f.extensions.clone(),
        ));
    }
    dlg
}

#[cfg_attr(
    not(all(feature = "desktop-dialogs", not(target_arch = "wasm32"), not(test))),
    allow(dead_code)
)]
pub(crate) fn path_to_picked_item(path: &Path) -> PickedItem {
    let display_name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let size_bytes = std::fs::metadata(path).ok().map(|m| m.len());
    let mime_type = mime::sniff_file_mime_type(path).or_else(|| infer_mime_type(path));
    PickedItem {
        path_or_uri: path.to_string_lossy().into_owned(),
        display_name,
        mime_type,
        size_bytes,
    }
}
