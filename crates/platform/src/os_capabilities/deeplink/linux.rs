//! Linux zero-subprocess deep-link opening (`org.freedesktop.portal.OpenURI` over Session D-Bus)
//! and pure-Rust XDG `.desktop` / `mimeapps.list` scheme registration.

#[cfg(target_os = "linux")]
use std::path::PathBuf;

#[cfg(target_os = "linux")]
use ironside_core::os_capabilities::{OsCapabilityError, OsCapabilityResult};

#[cfg(target_os = "linux")]
use crate::desktop_services::UrlSchemeRegistration;
use crate::desktop_services::dbus::DbusBodyEncoder;
#[cfg(target_os = "linux")]
use crate::desktop_services::dbus::SessionDbusConnection;

/// Encodes `org.freedesktop.portal.OpenURI.OpenURI(parent_window, uri, options)` (`ssa{sv}`).
///
/// When `ask` is `true`, inserts `{"ask": variant(bool(true))}` so the desktop portal presents
/// an explicit target application chooser (used by system share).
pub fn encode_portal_open_uri_body(parent_window: &str, uri: &str, ask: bool) -> Vec<u8> {
    if !ask {
        let mut enc = DbusBodyEncoder::new();
        enc.push_string(parent_window);
        enc.push_string(uri);
        enc.push_empty_dict_sv();
        return enc.into_bytes();
    }

    let mut buf = Vec::new();
    write_string(&mut buf, parent_window);
    write_string(&mut buf, uri);

    // Dictionary `a{sv}` with single entry `"ask" -> variant(b(1))`.
    align_vec(&mut buf, 4);
    let len_pos = buf.len();
    buf.extend_from_slice(&0u32.to_le_bytes());
    align_vec(&mut buf, 8);
    let start = buf.len();

    write_string(&mut buf, "ask");
    buf.push(1); // signature length
    buf.push(b'b');
    buf.push(0);
    align_vec(&mut buf, 4);
    buf.extend_from_slice(&1u32.to_le_bytes());

    let byte_len = (buf.len() - start) as u32;
    buf[len_pos..len_pos + 4].copy_from_slice(&byte_len.to_le_bytes());
    buf
}

fn align_vec(buf: &mut Vec<u8>, boundary: usize) {
    let rem = buf.len() % boundary;
    if rem != 0 {
        buf.resize(buf.len() + (boundary - rem), 0);
    }
}

fn write_string(buf: &mut Vec<u8>, s: &str) {
    align_vec(buf, 4);
    buf.extend_from_slice(&(s.len() as u32).to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

/// Deterministically upserts `x-scheme-handler/<scheme>=<desktop_id>` inside the
/// `[Default Applications]` section of an XDG `mimeapps.list` file without spawning `xdg-mime`.
pub fn update_mimeapps_list_content(existing: &str, scheme: &str, desktop_id: &str) -> String {
    let key = format!("x-scheme-handler/{}", scheme.to_ascii_lowercase());
    let entry_line = format!("{key}={desktop_id}");
    let mut lines: Vec<String> = existing.lines().map(str::to_string).collect();

    let mut in_default_section = false;
    let mut saw_default_section = false;
    let mut insert_pos = None;
    let mut replaced = false;

    for (idx, line) in lines.iter_mut().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_default_section && insert_pos.is_none() {
                insert_pos = Some(idx);
            }
            in_default_section = trimmed == "[Default Applications]";
            if in_default_section {
                saw_default_section = true;
            }
            continue;
        }
        if in_default_section && trimmed.starts_with(&format!("{key}=")) {
            *line = entry_line.clone();
            replaced = true;
            break;
        }
    }

    if !replaced {
        if saw_default_section {
            let pos = insert_pos.unwrap_or(lines.len());
            lines.insert(pos, entry_line);
        } else {
            if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
                lines.push(String::new());
            }
            lines.push("[Default Applications]".to_string());
            lines.push(entry_line);
        }
    }

    let mut out = lines.join("\n");
    out.push('\n');
    out
}

#[cfg(target_os = "linux")]
pub fn open_url(url: &str) -> OsCapabilityResult<bool> {
    let mut conn = SessionDbusConnection::connect().map_err(|_| OsCapabilityError::Unavailable)?;
    let body = encode_portal_open_uri_body("", url, false);
    conn.call(
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.OpenURI",
        "OpenURI",
        "ssa{sv}",
        &body,
    )
    .map(|_| true)
    .map_err(|_| OsCapabilityError::Unavailable)
}

#[cfg(target_os = "linux")]
pub fn register_scheme(reg: &UrlSchemeRegistration) -> OsCapabilityResult<()> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|home| PathBuf::from(home).join(".local/share"))
        })
        .ok_or(OsCapabilityError::Unavailable)?;

    let apps_dir = data_home.join("applications");
    std::fs::create_dir_all(&apps_dir).map_err(map_io_err)?;

    let desktop_id = format!(
        "ironside-scheme-{}.desktop",
        reg.scheme.to_ascii_lowercase()
    );
    let desktop_path = apps_dir.join(&desktop_id);
    std::fs::write(&desktop_path, reg.to_linux_desktop_entry()).map_err(map_io_err)?;

    let mimeapps_path = apps_dir.join("mimeapps.list");
    let existing = std::fs::read_to_string(&mimeapps_path).unwrap_or_default();
    let updated = update_mimeapps_list_content(&existing, &reg.scheme, &desktop_id);
    std::fs::write(&mimeapps_path, updated).map_err(map_io_err)?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn map_io_err(err: std::io::Error) -> OsCapabilityError {
    if err.kind() == std::io::ErrorKind::PermissionDenied {
        OsCapabilityError::Denied
    } else {
        OsCapabilityError::Internal(err.to_string())
    }
}
