//! Platform notification payload encoders and formatters (macOS AppleScript, Linux D-Bus,
//! Windows WinRT Toast XML / PowerShell diagnostics).

use super::NotificationSpec;

/// Escapes a string for safe double-quoted literal serialization.
pub fn escape_applescript_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Formats a declarative AppleScript expression for compatibility/diagnostics (never spawned by
/// [`super::send_desktop_notification`], which uses native `UNUserNotificationCenter`).
pub fn build_macos_osascript(spec: &NotificationSpec) -> String {
    let body = escape_applescript_string(&spec.body);
    let title = escape_applescript_string(&spec.title);
    match spec.subtitle.as_deref().filter(|s| !s.is_empty()) {
        Some(sub) => format!(
            "display notification \"{body}\" with title \"{title}\" subtitle \"{}\"",
            escape_applescript_string(sub)
        ),
        None => format!("display notification \"{body}\" with title \"{title}\""),
    }
}

pub(super) fn sanitize_plain_arg(input: &str) -> String {
    input
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect()
}

/// Formats sanitized summary/body fields compatible with freedesktop notification payloads.
pub fn build_linux_notify_send_args(spec: &NotificationSpec) -> Vec<String> {
    let summary = sanitize_plain_arg(&spec.title);
    let body_clean = sanitize_plain_arg(&spec.body);
    let combined_body = combine_subtitle_and_body(spec.subtitle.as_deref(), &body_clean);

    let mut args = vec!["--".to_string(), summary];
    if !combined_body.is_empty() {
        args.push(combined_body);
    }
    args
}

pub(super) fn combine_subtitle_and_body(subtitle: Option<&str>, body: &str) -> String {
    match subtitle.map(sanitize_plain_arg) {
        Some(sub) if !sub.is_empty() && !body.is_empty() => format!("{sub}\n{body}"),
        Some(sub) if !sub.is_empty() => sub,
        _ => body.to_string(),
    }
}

/// Encodes a freedesktop `org.freedesktop.Notifications.Notify` D-Bus body (`susssasa{sv}i`)
/// carrying `replaces_id`, `app_icon`, `expire_timeout` (`0` when `require_interaction` is set,
/// `-1` otherwise), and D-Bus hints (`suppress-sound`, `resident`, `x-canonical-private-synchronous`,
/// `x-ironside-badge`).
pub fn encode_linux_notify_body(spec: &NotificationSpec, replaces_id: u32) -> Vec<u8> {
    fn push_align(buf: &mut Vec<u8>, boundary: usize) {
        let rem = buf.len() % boundary;
        if rem != 0 {
            buf.resize(buf.len() + (boundary - rem), 0);
        }
    }
    fn push_u32(buf: &mut Vec<u8>, v: u32) {
        push_align(buf, 4);
        buf.extend_from_slice(&v.to_le_bytes());
    }
    fn push_i32(buf: &mut Vec<u8>, v: i32) {
        push_align(buf, 4);
        buf.extend_from_slice(&v.to_le_bytes());
    }
    fn push_string(buf: &mut Vec<u8>, s: &str) {
        push_u32(buf, s.len() as u32);
        buf.extend_from_slice(s.as_bytes());
        buf.push(0);
    }
    fn push_signature(buf: &mut Vec<u8>, sig: &str) {
        buf.push(sig.len() as u8);
        buf.extend_from_slice(sig.as_bytes());
        buf.push(0);
    }

    let app_icon = spec
        .icon
        .as_deref()
        .map(sanitize_plain_arg)
        .unwrap_or_default();
    let summary = sanitize_plain_arg(&spec.title);
    let body = combine_subtitle_and_body(spec.subtitle.as_deref(), &sanitize_plain_arg(&spec.body));
    let tag = spec.tag.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let has_hints = !spec.effective_sound()
        || spec.require_interaction
        || tag.is_some()
        || spec.badge.is_some();

    #[cfg(any(target_os = "linux", test))]
    if !has_hints {
        let mut action_pairs: Vec<&str> = Vec::with_capacity(spec.actions.len() * 2);
        for act in &spec.actions {
            action_pairs.push(&act.id);
            action_pairs.push(&act.label);
        }
        return super::super::dbus::encode_freedesktop_notify_body(
            "Ironside",
            replaces_id,
            &app_icon,
            &summary,
            &body,
            &action_pairs,
            -1,
        );
    }
    #[cfg(not(any(target_os = "linux", test)))]
    let _ = has_hints;

    let mut buf = Vec::with_capacity(128);
    push_string(&mut buf, "Ironside");
    push_u32(&mut buf, replaces_id);
    push_string(&mut buf, &app_icon);
    push_string(&mut buf, &summary);
    push_string(&mut buf, &body);

    // Actions array `as`: pairs of (action_key, localized_label).
    push_align(&mut buf, 4);
    let actions_len_pos = buf.len();
    buf.extend_from_slice(&0u32.to_le_bytes());
    let actions_start = buf.len();
    for act in &spec.actions {
        push_string(&mut buf, &act.id);
        push_string(&mut buf, &act.label);
    }
    let actions_byte_len = (buf.len() - actions_start) as u32;
    buf[actions_len_pos..actions_len_pos + 4].copy_from_slice(&actions_byte_len.to_le_bytes());

    // Hints dict `a{sv}`.
    push_align(&mut buf, 4);
    let hints_len_pos = buf.len();
    buf.extend_from_slice(&0u32.to_le_bytes());
    push_align(&mut buf, 8);
    let hints_start = buf.len();

    if !spec.effective_sound() {
        push_align(&mut buf, 8);
        push_string(&mut buf, "suppress-sound");
        push_signature(&mut buf, "b");
        push_u32(&mut buf, 1);
    }
    if spec.require_interaction {
        push_align(&mut buf, 8);
        push_string(&mut buf, "resident");
        push_signature(&mut buf, "b");
        push_u32(&mut buf, 1);
    }
    if let Some(tag_val) = tag {
        push_align(&mut buf, 8);
        push_string(&mut buf, "x-canonical-private-synchronous");
        push_signature(&mut buf, "s");
        push_string(&mut buf, &sanitize_plain_arg(tag_val));
    }
    if let Some(badge) = spec.badge {
        push_align(&mut buf, 8);
        push_string(&mut buf, "x-ironside-badge");
        push_signature(&mut buf, "u");
        push_u32(&mut buf, badge);
    }

    let hints_byte_len = (buf.len() - hints_start) as u32;
    buf[hints_len_pos..hints_len_pos + 4].copy_from_slice(&hints_byte_len.to_le_bytes());

    // Expire timeout: 0 means never auto-expire (require_interaction), -1 means server default.
    let expire_timeout_ms = if spec.require_interaction { 0 } else { -1 };
    push_i32(&mut buf, expire_timeout_ms);
    buf
}

/// Escapes text for WinRT Toast XML payload serialization.
pub fn escape_windows_toast_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' => out.push_str("&#10;"),
            '\t' => out.push_str("&#9;"),
            '\r' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Builds a WinRT Toast Generic XML template string for diagnostics/native Toast binding.
pub fn build_windows_toast_xml(spec: &NotificationSpec) -> String {
    let mut toast_attrs = String::new();
    if spec.require_interaction {
        toast_attrs.push_str(" scenario=\"reminder\"");
    }
    if let Some(launch_key) = spec
        .tag
        .as_deref()
        .or(spec.custom_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        toast_attrs.push_str(&format!(
            " launch=\"{}\"",
            escape_windows_toast_text(launch_key)
        ));
    }

    let mut lines = String::new();
    if let Some(icon) = spec
        .icon
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push_str(&format!(
            "<image placement=\"appLogoOverride\" src=\"{}\"/>",
            escape_windows_toast_text(icon)
        ));
    }
    lines.push_str(&format!(
        "<text>{}</text>",
        escape_windows_toast_text(&spec.title)
    ));
    if let Some(sub) = spec.subtitle.as_deref().filter(|s| !s.is_empty()) {
        lines.push_str(&format!("<text>{}</text>", escape_windows_toast_text(sub)));
    }
    if !spec.body.is_empty() {
        lines.push_str(&format!(
            "<text>{}</text>",
            escape_windows_toast_text(&spec.body)
        ));
    }
    let actions_xml = if spec.actions.is_empty() {
        String::new()
    } else {
        let mut buf = String::from("<actions>");
        for act in &spec.actions {
            buf.push_str(&format!(
                "<action content=\"{}\" arguments=\"{}\" activationType=\"foreground\"/>",
                escape_windows_toast_text(&act.label),
                escape_windows_toast_text(&act.id)
            ));
        }
        buf.push_str("</actions>");
        buf
    };
    let audio_xml = if spec.effective_sound() {
        ""
    } else {
        "<audio silent=\"true\"/>"
    };
    format!(
        "<toast{toast_attrs}><visual><binding template=\"ToastGeneric\">{lines}</binding></visual>{actions_xml}{audio_xml}</toast>"
    )
}

/// Legacy compatibility formatter returning a single-line Toast script representation (never
/// spawned by [`super::send_desktop_notification`], which uses native Win32/Toast APIs directly).
pub fn build_windows_powershell_script(spec: &NotificationSpec) -> String {
    let xml = build_windows_toast_xml(spec);
    format!(
        "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
         [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null; \
         $xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
         $xml.LoadXml('{xml}'); \
         $toast = [Windows.UI.Notifications.ToastNotification]::new($xml); \
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Ironside').Show($toast)"
    )
}
