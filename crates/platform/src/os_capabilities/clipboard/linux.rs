//! Linux fallback when `desktop-clipboard` (`arboard`) feature is disabled.

#[cfg(not(feature = "desktop-clipboard"))]
use ironside_core::os_capabilities::{
    ClipboardFormat, ClipboardPayload, OsCapabilityError, OsCapabilityResult,
};

#[cfg(not(feature = "desktop-clipboard"))]
fn has_display_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
}

#[cfg(not(feature = "desktop-clipboard"))]
pub fn read(_format: ClipboardFormat) -> OsCapabilityResult<Option<ClipboardPayload>> {
    if has_display_session() {
        Err(OsCapabilityError::Unsupported)
    } else {
        Err(OsCapabilityError::Unavailable)
    }
}

#[cfg(not(feature = "desktop-clipboard"))]
pub fn write(_payload: &ClipboardPayload) -> OsCapabilityResult<()> {
    if has_display_session() {
        Err(OsCapabilityError::Unsupported)
    } else {
        Err(OsCapabilityError::Unavailable)
    }
}
