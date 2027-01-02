//! Linux zero-subprocess system share via Session D-Bus `org.freedesktop.portal.OpenURI`
//! (`ask=true` application/share target chooser).

use ironside_core::os_capabilities::ShareRequest;
#[cfg(target_os = "linux")]
use ironside_core::os_capabilities::{OsCapabilityError, OsCapabilityResult, ShareResult};

#[cfg(target_os = "linux")]
use super::super::deeplink::linux::encode_portal_open_uri_body;
#[cfg(target_os = "linux")]
use crate::desktop_services::dbus::SessionDbusConnection;

/// Formats a share payload into a portal-dispatchable URI (`url`, `file://`, or `mailto:`).
pub fn build_linux_share_uri(request: &ShareRequest) -> Option<String> {
    if let Some(url) = request.url.as_deref().filter(|s| !s.trim().is_empty()) {
        return Some(url.trim().to_string());
    }
    if let Some(path) = request.file_paths.first().filter(|p| !p.trim().is_empty()) {
        return Some(format_file_uri(path));
    }
    if let Some(text) = request.text.as_deref().filter(|s| !s.is_empty()) {
        return Some(format_mailto_share_uri(request.title.as_deref(), text));
    }
    None
}

fn format_file_uri(path: &str) -> String {
    let mut out = String::from("file://");
    if !path.starts_with('/') {
        out.push('/');
    }
    for byte in path.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            other => {
                out.push_str(&format!("%{other:02X}"));
            }
        }
    }
    out
}

fn format_mailto_share_uri(title: Option<&str>, text: &str) -> String {
    let mut out = String::from("mailto:?");
    if let Some(subject) = title.filter(|s| !s.trim().is_empty()) {
        out.push_str("subject=");
        percent_encode_query(&mut out, subject);
        out.push('&');
    }
    out.push_str("body=");
    percent_encode_query(&mut out, text);
    out
}

fn percent_encode_query(out: &mut String, input: &str) {
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            other => {
                out.push_str(&format!("%{other:02X}"));
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub fn share(request: &ShareRequest) -> OsCapabilityResult<ShareResult> {
    let uri = build_linux_share_uri(request).ok_or(OsCapabilityError::InvalidInput)?;
    let mut conn = SessionDbusConnection::connect().map_err(|_| OsCapabilityError::Unavailable)?;
    let body = encode_portal_open_uri_body("", &uri, true);
    conn.call(
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.OpenURI",
        "OpenURI",
        "ssa{sv}",
        &body,
    )
    .map(|_| ShareResult {
        completed: true,
        target_activity: Some("linux.xdg.OpenURI".to_string()),
    })
    .map_err(|_| OsCapabilityError::Unavailable)
}
