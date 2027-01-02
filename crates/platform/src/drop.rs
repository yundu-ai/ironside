//! Native external drop payload classification and MIME / pasteboard parsers (Ticket 40).
//!
//! Covers macOS (`NSDraggingDestination`), Windows (`IDropTarget`), and Linux (`XDND`/`wl_data_device`)
//! payload decoding for `DropPayload::{Files, Url, Text}` without adding external dependencies.

use std::path::PathBuf;

use ironside_core::component::{DropPayload, DroppedFile};

/// Native drag-and-drop backend identifier for the current target OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeDropBackend {
    MacOsDraggingDestination,
    WindowsIDropTarget,
    LinuxXdndWayland,
    BrowserDataTransfer,
}

impl NativeDropBackend {
    /// Returns the native drop backend for the compile-time target platform.
    pub const fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::MacOsDraggingDestination
        }
        #[cfg(target_os = "windows")]
        {
            Self::WindowsIDropTarget
        }
        #[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
        {
            Self::LinuxXdndWayland
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self::BrowserDataTransfer
        }
        #[cfg(not(any(
            target_os = "macos",
            target_os = "windows",
            target_os = "linux",
            target_arch = "wasm32"
        )))]
        {
            Self::LinuxXdndWayland
        }
    }

    /// Returns the OS pasteboard / clipboard / MIME type identifiers accepted for URL and text drops.
    pub const fn supported_mime_or_uti_types(self) -> &'static [&'static str] {
        match self {
            Self::MacOsDraggingDestination => {
                &["public.file-url", "public.url", "public.utf8-plain-text"]
            }
            Self::WindowsIDropTarget => &["CF_HDROP", "UniformResourceLocatorW", "CF_UNICODETEXT"],
            Self::LinuxXdndWayland => &[
                "text/uri-list",
                "text/x-moz-url",
                "text/plain;charset=utf-8",
                "text/plain",
            ],
            Self::BrowserDataTransfer => &["Files", "text/uri-list", "text/plain"],
        }
    }
}

/// Decodes an RFC 2483 `text/uri-list` payload (used by Linux XDND/Wayland and browsers) into
/// [`DropPayload`] values (`file://` entries become `Files`, URL schemes become `Url`).
pub fn decode_uri_list(raw: &str, start_handle: u64) -> Option<DropPayload> {
    let mut files = Vec::new();
    let mut first_url: Option<String> = None;
    let mut next_handle = start_handle;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = strip_ascii_prefix_ignore_case(trimmed, "file://") {
            let path_str = match strip_ascii_prefix_ignore_case(rest, "localhost") {
                Some(after) if after.is_empty() || after.starts_with('/') => after,
                _ => rest,
            };
            let decoded = normalize_decoded_file_path(percent_decode_utf8(path_str));
            let path = PathBuf::from(&decoded);
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| decoded.clone());
            files.push(DroppedFile {
                name,
                path: Some(path),
                size: None,
                handle: next_handle,
            });
            next_handle += 1;
        } else if first_url.is_none() && is_url_like(trimmed) {
            first_url = Some(trimmed.to_string());
        }
    }

    if !files.is_empty() {
        Some(DropPayload::Files(files))
    } else {
        first_url.map(DropPayload::Url)
    }
}

/// Classifies a dropped UTF-8 string into [`DropPayload::Url`] or [`DropPayload::Text`].
pub fn classify_dropped_text(raw: &str) -> Option<DropPayload> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_url_like(trimmed) && !trimmed.contains(char::is_whitespace) {
        Some(DropPayload::Url(trimmed.to_string()))
    } else {
        Some(DropPayload::Text(raw.to_string()))
    }
}

/// Outbound drag-source payload initiated by an Ironside desktop application toward external OS
/// windows (ADR-0027 §1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DragSourcePayload {
    Files(Vec<PathBuf>),
    Text(String),
    Url(String),
}

/// Result returned when an outbound native OS drag session concludes or is unsupported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragSourceOutcome {
    Copied,
    Moved,
    Linked,
    Cancelled,
    Unsupported(&'static str),
}

/// Encoded wire/pasteboard representation for outbound drag sessions across macOS, Windows, and
/// Linux (`text/uri-list` or UTF-8 text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedDragSource {
    pub mime_type: &'static str,
    pub bytes: Vec<u8>,
}

/// Encodes local file paths into an RFC 2483 `text/uri-list` (`file://...` with percent-encoding).
pub fn encode_uri_list(paths: &[PathBuf]) -> String {
    let mut out = String::new();
    for path in paths {
        let raw = path.to_string_lossy();
        let bytes = raw.as_bytes();
        let is_win_drive = bytes.len() >= 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes.len() == 2 || matches!(bytes[2], b'\\' | b'/'));
        if is_win_drive {
            out.push_str("file:///");
            out.push(bytes[0] as char);
            out.push(':');
            encode_uri_path_bytes(&mut out, &bytes[2..], true);
        } else {
            out.push_str("file://");
            encode_uri_path_bytes(&mut out, bytes, false);
        }
        out.push_str("\r\n");
    }
    out
}

fn encode_uri_path_bytes(out: &mut String, bytes: &[u8], convert_backslash: bool) {
    use std::fmt::Write as _;
    for &byte in bytes {
        let byte = if convert_backslash && byte == b'\\' {
            b'/'
        } else {
            byte
        };
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(byte as char);
            }
            b => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
}

/// Encodes an outbound [`DragSourcePayload`] for host drag-source pasteboards/XDND offers.
pub fn encode_drag_source_payload(
    payload: &DragSourcePayload,
) -> Result<EncodedDragSource, String> {
    match payload {
        DragSourcePayload::Files(paths) => {
            if paths.is_empty() {
                return Err("drag source file list cannot be empty".to_string());
            }
            Ok(EncodedDragSource {
                mime_type: "text/uri-list",
                bytes: encode_uri_list(paths).into_bytes(),
            })
        }
        DragSourcePayload::Url(url) => {
            let trimmed = url.trim();
            if !is_url_like(trimmed) {
                return Err(format!("invalid drag source URL: `{trimmed}`"));
            }
            Ok(EncodedDragSource {
                mime_type: "text/uri-list",
                bytes: format!("{trimmed}\r\n").into_bytes(),
            })
        }
        DragSourcePayload::Text(text) => {
            if text.is_empty() {
                return Err("drag source text payload cannot be empty".to_string());
            }
            Ok(EncodedDragSource {
                mime_type: "text/plain;charset=utf-8",
                bytes: text.as_bytes().to_vec(),
            })
        }
    }
}

/// Platform abstraction for initiating outbound OS drag sessions from an Ironside window.
pub trait NativeDragSource {
    fn start_drag(&self, payload: &DragSourcePayload) -> DragSourceOutcome;
}

/// Default headless / fallback drag source that validates payloads and reports explicit
/// `Unsupported` when no live OS dragging session is attached.
#[derive(Debug, Default, Clone, Copy)]
pub struct FallbackNativeDragSource;

impl NativeDragSource for FallbackNativeDragSource {
    fn start_drag(&self, payload: &DragSourcePayload) -> DragSourceOutcome {
        if encode_drag_source_payload(payload).is_err() {
            return DragSourceOutcome::Cancelled;
        }
        DragSourceOutcome::Unsupported(
            "outbound OS drag session requires an active native desktop window",
        )
    }
}

fn is_url_like(s: &str) -> bool {
    const SCHEMES: &[&str] = &[
        "https://", "http://", "ftp://", "ftps://", "magnet:", "sftp://",
    ];
    let lower = s.to_ascii_lowercase();
    SCHEMES.iter().any(|scheme| lower.starts_with(scheme))
}

fn strip_ascii_prefix_ignore_case<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    let bytes = input.as_bytes();
    let prefix_bytes = prefix.as_bytes();
    if bytes.len() >= prefix_bytes.len()
        && bytes[..prefix_bytes.len()].eq_ignore_ascii_case(prefix_bytes)
    {
        Some(&input[prefix_bytes.len()..])
    } else {
        None
    }
}

fn normalize_decoded_file_path(decoded: String) -> String {
    let bytes = decoded.as_bytes();
    if bytes.len() >= 3
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && bytes[2] == b':'
        && (bytes.len() == 3 || matches!(bytes[3], b'/' | b'\\'))
    {
        decoded[1..].to_string()
    } else {
        decoded
    }
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out)
        .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_uri_list_parses_file_uris_with_percent_encoding_and_urls() {
        let files = decode_uri_list("# comment\nfile:///tmp/my%20file.zip\n", 10).unwrap();
        assert_eq!(
            files,
            DropPayload::Files(vec![DroppedFile {
                name: "my file.zip".into(),
                path: Some(PathBuf::from("/tmp/my file.zip")),
                size: None,
                handle: 10,
            }])
        );

        let url = decode_uri_list("https://example.com/archive.tar.zst\r\n", 1).unwrap();
        assert_eq!(
            url,
            DropPayload::Url("https://example.com/archive.tar.zst".into())
        );

        let magnet = decode_uri_list("magnet:?xt=urn:btih:abcdef", 1).unwrap();
        assert_eq!(
            magnet,
            DropPayload::Url("magnet:?xt=urn:btih:abcdef".into())
        );
    }

    #[test]
    fn classify_dropped_text_distinguishes_urls_from_plain_text() {
        assert_eq!(
            classify_dropped_text("  https://ironside.rs/dl.bin  "),
            Some(DropPayload::Url("https://ironside.rs/dl.bin".into()))
        );
        assert_eq!(
            classify_dropped_text("plain dropped note"),
            Some(DropPayload::Text("plain dropped note".into()))
        );
        assert_eq!(classify_dropped_text("   "), None);
        assert!(
            !NativeDropBackend::current()
                .supported_mime_or_uti_types()
                .is_empty()
        );
    }

    #[test]
    fn outbound_drag_source_encodes_files_urls_text_and_roundtrips_uri_list() {
        let paths = vec![PathBuf::from("/tmp/ironside demo.txt")];
        let encoded = encode_drag_source_payload(&DragSourcePayload::Files(paths)).unwrap();
        assert_eq!(encoded.mime_type, "text/uri-list");
        let uri_str = std::str::from_utf8(&encoded.bytes).unwrap();
        let decoded = decode_uri_list(uri_str, 1).unwrap();
        assert_eq!(
            decoded,
            DropPayload::Files(vec![DroppedFile {
                name: "ironside demo.txt".into(),
                path: Some(PathBuf::from("/tmp/ironside demo.txt")),
                size: None,
                handle: 1,
            }])
        );

        let url_enc = encode_drag_source_payload(&DragSourcePayload::Url(
            "https://ironside.rs/download".into(),
        ))
        .unwrap();
        assert_eq!(url_enc.mime_type, "text/uri-list");
        assert!(encode_drag_source_payload(&DragSourcePayload::Url("not-a-url".into())).is_err());

        let text_enc =
            encode_drag_source_payload(&DragSourcePayload::Text("hello drag".into())).unwrap();
        assert_eq!(text_enc.mime_type, "text/plain;charset=utf-8");

        let fallback = FallbackNativeDragSource;
        assert_eq!(
            fallback.start_drag(&DragSourcePayload::Text(String::new())),
            DragSourceOutcome::Cancelled
        );
        assert!(matches!(
            fallback.start_drag(&DragSourcePayload::Text("ok".into())),
            DragSourceOutcome::Unsupported(_)
        ));
    }

    #[test]
    fn decode_uri_list_handles_case_insensitive_file_localhost_windows_drives_and_lossy_utf8() {
        let upper = decode_uri_list("FILE://LOCALHOST/tmp/my%20doc.txt\r\n", 1).unwrap();
        assert_eq!(
            upper,
            DropPayload::Files(vec![DroppedFile {
                name: "my doc.txt".into(),
                path: Some(PathBuf::from("/tmp/my doc.txt")),
                size: None,
                handle: 1,
            }])
        );

        let win = decode_uri_list(
            "File://LocalHost/C:/Users/Alice/report%201.txt\nfile:///D%3A/work/a.txt\n",
            5,
        )
        .unwrap();
        assert_eq!(
            win,
            DropPayload::Files(vec![
                DroppedFile {
                    name: "report 1.txt".into(),
                    path: Some(PathBuf::from("C:/Users/Alice/report 1.txt")),
                    size: None,
                    handle: 5,
                },
                DroppedFile {
                    name: "a.txt".into(),
                    path: Some(PathBuf::from("D:/work/a.txt")),
                    size: None,
                    handle: 6,
                },
            ])
        );

        // Non-UTF-8 percent-encoded bytes must use U+FFFD replacement rather than raw input.
        let lossy = decode_uri_list("file:///tmp/bad%20%FF%FE.txt\n", 9).unwrap();
        assert_eq!(
            lossy,
            DropPayload::Files(vec![DroppedFile {
                name: "bad \u{FFFD}\u{FFFD}.txt".into(),
                path: Some(PathBuf::from("/tmp/bad \u{FFFD}\u{FFFD}.txt")),
                size: None,
                handle: 9,
            }])
        );
    }

    #[test]
    fn encode_uri_list_encodes_windows_drive_paths_and_roundtrips() {
        let win_paths = vec![
            PathBuf::from(r"C:\foo bar\a.txt"),
            PathBuf::from("D:/work/report #1.pdf"),
        ];
        let encoded = encode_uri_list(&win_paths);
        assert_eq!(
            encoded,
            "file:///C:/foo%20bar/a.txt\r\nfile:///D:/work/report%20%231.pdf\r\n"
        );

        let decoded = decode_uri_list(&encoded, 1).unwrap();
        assert_eq!(
            decoded,
            DropPayload::Files(vec![
                DroppedFile {
                    name: "a.txt".into(),
                    path: Some(PathBuf::from("C:/foo bar/a.txt")),
                    size: None,
                    handle: 1,
                },
                DroppedFile {
                    name: "report #1.pdf".into(),
                    path: Some(PathBuf::from("D:/work/report #1.pdf")),
                    size: None,
                    handle: 2,
                },
            ])
        );
    }
}
