//! Cross-platform native zero-subprocess desktop OS notifications (ADR-0027 §1).
//!
//! - macOS: native `UNUserNotificationCenter` (App Sandbox compliant; no `osascript` subprocess)
//! - Windows: native Win32 `Shell_NotifyIconW` (`NIF_INFO` Action Center / balloon Toast with
//!   deferred async `NIM_DELETE` cleanup so the notification stays visible; no `powershell`)
//! - Linux: pure-Rust D-Bus `org.freedesktop.Notifications.Notify` (no `notify-send` subprocess)

mod codec;
mod native;
#[cfg(test)]
mod tests;

use std::sync::{Arc, OnceLock, RwLock};

pub use codec::{
    build_linux_notify_send_args, build_macos_osascript, build_windows_powershell_script,
    build_windows_toast_xml, encode_linux_notify_body, escape_applescript_string,
    escape_windows_toast_text,
};
#[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
use codec::{combine_subtitle_and_body, sanitize_plain_arg};

/// Interactive action button attached to a desktop notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationAction {
    pub id: String,
    pub label: String,
}

impl NotificationAction {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// Callback event emitted when a user activates a desktop notification or one of its actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationActivationEvent {
    pub notification_id: u32,
    pub action_id: Option<String>,
}

type NotificationActivationHandler = Arc<dyn Fn(NotificationActivationEvent) + Send + Sync>;

fn activation_handler_slot() -> &'static RwLock<Option<NotificationActivationHandler>> {
    static HANDLER: OnceLock<RwLock<Option<NotificationActivationHandler>>> = OnceLock::new();
    HANDLER.get_or_init(|| RwLock::new(None))
}

/// Registers a global activation callback notified when a user clicks a desktop notification.
pub fn set_notification_activation_handler(
    handler: impl Fn(NotificationActivationEvent) + Send + Sync + 'static,
) {
    if let Ok(mut guard) = activation_handler_slot().write() {
        *guard = Some(Arc::new(handler));
    }
}

/// Clears any registered desktop notification activation callback.
pub fn clear_notification_activation_handler() {
    if let Ok(mut guard) = activation_handler_slot().write() {
        *guard = None;
    }
}

/// Dispatches a notification activation event to the registered handler (if any).
pub fn dispatch_notification_activation(event: NotificationActivationEvent) -> bool {
    let handler = activation_handler_slot()
        .read()
        .ok()
        .and_then(|guard| guard.clone());
    if let Some(cb) = handler {
        cb(event);
        true
    } else {
        false
    }
}

/// Reason a desktop notification was closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotificationCloseReason {
    Dismissed,
    Expired,
    Cancelled,
    ActionInvoked,
    Unknown,
}

/// Callback event emitted when a desktop notification is closed or cancelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationCloseEvent {
    pub notification_id: u32,
    pub reason: NotificationCloseReason,
}

type NotificationCloseHandler = Arc<dyn Fn(NotificationCloseEvent) + Send + Sync>;

fn close_handler_slot() -> &'static RwLock<Option<NotificationCloseHandler>> {
    static HANDLER: OnceLock<RwLock<Option<NotificationCloseHandler>>> = OnceLock::new();
    HANDLER.get_or_init(|| RwLock::new(None))
}

/// Registers a global close callback notified when a desktop notification is closed or cancelled.
pub fn set_notification_close_handler(
    handler: impl Fn(NotificationCloseEvent) + Send + Sync + 'static,
) {
    if let Ok(mut guard) = close_handler_slot().write() {
        *guard = Some(Arc::new(handler));
    }
}

/// Clears any registered desktop notification close callback.
pub fn clear_notification_close_handler() {
    if let Ok(mut guard) = close_handler_slot().write() {
        *guard = None;
    }
}

/// Dispatches a notification close event to the registered handler (if any).
pub fn dispatch_notification_close(event: NotificationCloseEvent) -> bool {
    let handler = close_handler_slot()
        .read()
        .ok()
        .and_then(|guard| guard.clone());
    if let Some(cb) = handler {
        cb(event);
        true
    } else {
        false
    }
}

#[cfg(test)]
pub(crate) fn callback_test_lock() -> &'static std::sync::Mutex<()> {
    static LOCK: OnceLock<std::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
}

/// Declarative cross-platform desktop notification payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationSpec {
    pub title: String,
    pub body: String,
    pub subtitle: Option<String>,
    pub badge: Option<u32>,
    pub sound: bool,
    pub silent: bool,
    pub tag: Option<String>,
    pub icon: Option<String>,
    pub require_interaction: bool,
    pub custom_id: Option<String>,
    pub actions: Vec<NotificationAction>,
}

impl Default for NotificationSpec {
    fn default() -> Self {
        Self {
            title: String::new(),
            body: String::new(),
            subtitle: None,
            badge: None,
            sound: true,
            silent: false,
            tag: None,
            icon: None,
            require_interaction: false,
            custom_id: None,
            actions: Vec::new(),
        }
    }
}

impl NotificationSpec {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            ..Self::default()
        }
    }

    pub fn with_subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn with_badge(mut self, badge: u32) -> Self {
        self.badge = Some(badge);
        self
    }

    pub fn with_sound(mut self, sound: bool) -> Self {
        self.sound = sound;
        self
    }

    pub fn with_silent(mut self, silent: bool) -> Self {
        self.silent = silent;
        self
    }

    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tag = Some(tag.into());
        self
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_require_interaction(mut self, require_interaction: bool) -> Self {
        self.require_interaction = require_interaction;
        self
    }

    pub fn with_custom_id(mut self, custom_id: impl Into<String>) -> Self {
        self.custom_id = Some(custom_id.into());
        self
    }

    pub fn with_action(mut self, id: impl Into<String>, label: impl Into<String>) -> Self {
        self.actions.push(NotificationAction::new(id, label));
        self
    }

    /// Returns `true` when notification sound should be played (`sound && !silent`).
    pub const fn effective_sound(&self) -> bool {
        self.sound && !self.silent
    }
}

/// Resolves the macOS `UNNotificationRequest` identifier, preferring `tag` for WHATWG
/// notification replacement, then `custom_id`, then `ironside-notify-{fallback_id}`.
pub fn resolve_macos_notification_identifier(spec: &NotificationSpec, fallback_id: u32) -> String {
    if let Some(tag) = spec.tag.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return tag.to_string();
    }
    if let Some(cid) = spec
        .custom_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return cid.to_string();
    }
    format!("ironside-notify-{fallback_id}")
}

/// Dispatches a native OS desktop notification without spawning any external shell subprocess,
/// optionally replacing an existing OS notification when `replaces_id > 0`.
pub fn send_desktop_notification_with_replaces_id(
    spec: &NotificationSpec,
    replaces_id: u32,
) -> Result<u32, String> {
    if spec.title.trim().is_empty() && spec.body.trim().is_empty() {
        return Err("notification title and body cannot both be empty".to_string());
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = replaces_id;
        Err("desktop notifications are unsupported on wasm".to_string())
    }

    #[cfg(all(not(target_arch = "wasm32"), target_os = "macos"))]
    {
        let _ = replaces_id;
        native::send_macos_native(spec)
    }

    #[cfg(all(not(target_arch = "wasm32"), target_os = "linux"))]
    {
        native::send_linux_dbus(spec, replaces_id)
    }

    #[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
    {
        native::send_windows_native(spec, replaces_id)
    }

    #[cfg(not(any(
        target_arch = "wasm32",
        target_os = "macos",
        target_os = "linux",
        target_os = "windows"
    )))]
    {
        let _ = replaces_id;
        Err("desktop notifications are unsupported on this platform".to_string())
    }
}

/// Dispatches a native OS desktop notification without spawning any external shell subprocess.
///
/// Returns the assigned notification identifier on success or a structured platform error when
/// running in a headless/unbundled environment.
pub fn send_desktop_notification_with_id(spec: &NotificationSpec) -> Result<u32, String> {
    send_desktop_notification_with_replaces_id(spec, 0)
}

/// Dispatches a native OS desktop notification via platform-native APIs (zero subprocesses).
pub fn send_desktop_notification(spec: &NotificationSpec) -> Result<(), String> {
    send_desktop_notification_with_id(spec).map(|_| ())
}
