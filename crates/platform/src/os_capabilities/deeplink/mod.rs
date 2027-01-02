//! Zero-subprocess desktop deep-link & universal-link intake queue, outbound URL opening, and
//! custom URL scheme registration (ADR-0035).
//!
//! - macOS: `NSWorkspace::openURL:` + `CoreServices` `LSSetDefaultHandlerForURLScheme`
//! - Windows: Win32 `ShellExecuteW` + `HKCU\Software\Classes\<scheme>` via `RegCreateKeyExW`
//! - Linux: Pure-Rust Session D-Bus `org.freedesktop.portal.OpenURI` + XDG `.desktop` /
//!   `mimeapps.list`

#[cfg(any(target_os = "linux", test))]
pub(crate) mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};

use ironside_core::os_capabilities::{
    DeepLinkRecord, OsCapabilityError, OsCapabilityResult, SchemeRegistrationRequest,
};

use crate::desktop_services::{DeepLinkUri, UrlSchemeRegistration, parse_launch_deep_links};

const MAX_INBOUND_QUEUE_LEN: usize = 256;
const FORBIDDEN_SCHEMES: &[&str] = &["javascript", "data", "vbscript"];

/// Thread-safe bounded queue storing inbound deep-link / universal-link activations received
/// while the desktop host is running.
#[derive(Debug, Clone, Default)]
pub struct InboundDeepLinkQueue {
    inner: Arc<Mutex<VecDeque<DeepLinkRecord>>>,
}

impl InboundDeepLinkQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Validates, normalizes, and enqueues an inbound deep link against `allowed_schemes`.
    pub fn push_raw(
        &self,
        raw_url: &str,
        allowed_schemes: &[String],
    ) -> OsCapabilityResult<DeepLinkRecord> {
        let record = parse_inbound_record(raw_url, allowed_schemes)?;
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() >= MAX_INBOUND_QUEUE_LEN {
            guard.pop_front();
        }
        guard.push_back(record.clone());
        Ok(record)
    }

    /// Drains all queued inbound deep links in FIFO order.
    pub fn drain(&self) -> Vec<DeepLinkRecord> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.drain(..).collect()
    }

    /// Returns a non-destructive snapshot of currently queued inbound deep links.
    pub fn snapshot(&self) -> Vec<DeepLinkRecord> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn global_inbound_queue() -> &'static Mutex<VecDeque<DeepLinkRecord>> {
    static QUEUE: OnceLock<Mutex<VecDeque<DeepLinkRecord>>> = OnceLock::new();
    QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// Pushes an OS-delivered inbound URI (e.g. macOS `kAEGetURL`, Windows single-instance activation,
/// or Linux D-Bus activation) into the process-wide deep-link queue.
pub fn push_inbound_deep_link(raw_url: &str) -> OsCapabilityResult<DeepLinkRecord> {
    let record = parse_inbound_record(raw_url, &[])?;
    let mut guard = global_inbound_queue()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if guard.len() >= MAX_INBOUND_QUEUE_LEN {
        guard.pop_front();
    }
    guard.push_back(record.clone());
    Ok(record)
}

/// Drains process-wide queued inbound deep links matching `allowed_schemes`.
pub fn drain_global_inbound_deep_links(allowed_schemes: &[&str]) -> Vec<DeepLinkRecord> {
    let mut guard = global_inbound_queue()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut matched = Vec::new();
    let mut remaining = VecDeque::new();
    while let Some(rec) = guard.pop_front() {
        if allowed_schemes.is_empty()
            || allowed_schemes
                .iter()
                .any(|s| s.eq_ignore_ascii_case(&rec.scheme))
        {
            matched.push(rec);
        } else {
            remaining.push_back(rec);
        }
    }
    *guard = remaining;
    matched
}

fn parse_inbound_record(
    raw_url: &str,
    allowed_schemes: &[String],
) -> OsCapabilityResult<DeepLinkRecord> {
    let uri = validate_outbound_url(raw_url)?;
    if !allowed_schemes.is_empty()
        && !allowed_schemes
            .iter()
            .any(|s| s.eq_ignore_ascii_case(&uri.scheme))
    {
        return Err(OsCapabilityError::Denied);
    }
    Ok(record_from_uri(uri))
}

fn record_from_uri(uri: DeepLinkUri) -> DeepLinkRecord {
    let is_universal = matches!(uri.scheme.as_str(), "https" | "http");
    let url = format_deep_link_uri(&uri);
    DeepLinkRecord {
        url,
        scheme: uri.scheme,
        is_universal,
    }
}

/// Extracts cold-start argv deep links and drains any OS-queued inbound links for allowed schemes.
pub fn deeplink_initial_links(allowed_schemes: &[&str]) -> OsCapabilityResult<Vec<DeepLinkRecord>> {
    let args: Vec<String> = std::env::args().collect();
    let mut links = extract_deep_link_records(&args, allowed_schemes);
    links.extend(drain_global_inbound_deep_links(allowed_schemes));
    Ok(links)
}

/// Pure parser mapping argv strings to [`DeepLinkRecord`] entries for allowed URI schemes.
pub fn extract_deep_link_records(args: &[String], allowed_schemes: &[&str]) -> Vec<DeepLinkRecord> {
    parse_launch_deep_links(args, allowed_schemes)
        .into_iter()
        .map(record_from_uri)
        .collect()
}

pub(crate) fn format_deep_link_uri(uri: &DeepLinkUri) -> String {
    let mut out = format!("{}:", uri.scheme);
    if let Some(host) = &uri.host {
        out.push_str("//");
        if host.starts_with('[') && host.ends_with(']') {
            out.push_str(host);
        } else {
            percent_encode_into(&mut out, host, is_unreserved);
        }
    } else if uri.scheme == "file" {
        out.push_str("//");
    }
    percent_encode_into(&mut out, &uri.path, is_path_safe);
    if !uri.query.is_empty() {
        out.push('?');
        for (i, (k, v)) in uri.query.iter().enumerate() {
            if i > 0 {
                out.push('&');
            }
            percent_encode_into(&mut out, k, is_unreserved);
            out.push('=');
            percent_encode_into(&mut out, v, is_unreserved);
        }
    }
    if let Some(frag) = &uri.fragment {
        out.push('#');
        percent_encode_into(&mut out, frag, is_unreserved);
    }
    out
}

fn is_unreserved(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~')
}

fn is_path_safe(b: u8) -> bool {
    is_unreserved(b) || matches!(b, b'/' | b':' | b'@')
}

fn percent_encode_into(out: &mut String, input: &str, is_safe: fn(u8) -> bool) {
    use std::fmt::Write as _;
    for &byte in input.as_bytes() {
        if is_safe(byte) {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
}

/// Validates an outbound or inbound URL against RFC 3986 syntax and forbidden script schemes.
pub fn validate_outbound_url(url: &str) -> OsCapabilityResult<DeepLinkUri> {
    let parsed = DeepLinkUri::parse(url).map_err(|_| OsCapabilityError::InvalidInput)?;
    if FORBIDDEN_SCHEMES.contains(&parsed.scheme.as_str()) {
        return Err(OsCapabilityError::Denied);
    }
    Ok(parsed)
}

/// Validates and opens an external URL using zero-subprocess native OS APIs.
pub fn deeplink_open_url(url: &str) -> OsCapabilityResult<bool> {
    let _ = validate_outbound_url(url)?;
    #[cfg(target_os = "macos")]
    {
        macos::open_url(url)
    }
    #[cfg(target_os = "windows")]
    {
        windows::open_url(url)
    }
    #[cfg(target_os = "linux")]
    {
        linux::open_url(url)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = url;
        Err(OsCapabilityError::Unsupported)
    }
}

/// Validates and registers a custom URL scheme with the host OS without spawning subprocesses.
pub fn deeplink_register_scheme(request: &SchemeRegistrationRequest) -> OsCapabilityResult<()> {
    let scheme = request.scheme.trim();
    if scheme.is_empty() || request.display_name.trim().is_empty() {
        return Err(OsCapabilityError::InvalidInput);
    }
    let parsed = DeepLinkUri::parse(&format!("{scheme}://check"))
        .map_err(|_| OsCapabilityError::InvalidInput)?;
    if FORBIDDEN_SCHEMES.contains(&parsed.scheme.as_str()) {
        return Err(OsCapabilityError::Denied);
    }

    let exe = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "ironside".to_string());
    let reg = UrlSchemeRegistration::new(
        parsed.scheme,
        request.display_name.trim(),
        request
            .bundle_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("ai.yundu.ironside.{}", scheme.to_ascii_lowercase())),
        exe,
    );

    #[cfg(target_os = "macos")]
    {
        macos::register_scheme(&reg)
    }
    #[cfg(target_os = "windows")]
    {
        windows::register_scheme(&reg)
    }
    #[cfg(target_os = "linux")]
    {
        linux::register_scheme(&reg)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = reg;
        Err(OsCapabilityError::Unsupported)
    }
}
