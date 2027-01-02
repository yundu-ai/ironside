//! Optional first-class desktop OS integrations (multimodal system clipboard, main-thread-safe
//! native file dialogs, native menus, system tray including Linux StatusNotifierItem, zero-subprocess
//! desktop notifications, global hotkeys, visual/accessibility preferences, and deep-link URLs).

#[cfg(any(target_os = "linux", test))]
pub(crate) mod dbus;
pub mod deep_link;
pub mod dialogs;
pub mod hotkey;
pub mod menu_tray;
pub mod notify;
pub mod preferences;

#[cfg(test)]
mod deep_link_tests;
#[cfg(test)]
mod tests;

#[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
use std::borrow::Cow;
#[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
use std::path::PathBuf;
#[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
use std::sync::Mutex;

#[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
use ironside_core::component::{Clipboard, ClipboardImage, ClipboardText};

pub use deep_link::{DeepLinkUri, UrlSchemeRegistration, parse_launch_deep_links, percent_decode};
pub use dialogs::{FileDialogFilter, FileDialogRequest};
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub use dialogs::{
    pick_file, pick_file_async, pick_file_future, pick_files, pick_files_async, pick_files_future,
    pick_folder, pick_folder_async, pick_folder_future, save_file, save_file_async,
    save_file_future,
};
pub use hotkey::{
    GlobalHotkeyEvent, GlobalHotkeyManager, GlobalHotkeySpec, map_macos_keycode,
    map_macos_modifiers, map_windows_modifiers, map_windows_virtual_key, map_x11_keysym,
    map_x11_modifiers,
};
pub use preferences::{
    PreferredColorScheme, SystemVisualPreferences, VisualPreferencesWatcher,
    map_xdg_portal_appearance, query_accessibility_preferences, query_system_visual_preferences,
};

#[cfg(all(
    feature = "desktop-menus",
    any(target_os = "macos", target_os = "windows")
))]
pub use menu_tray::build_muda_menu;
pub use menu_tray::{
    AppMenuSpec, LinuxMenuItem, LinuxMenuModel, LinuxTrayItem, MenuEntrySpec, TrayConfig,
    register_linux_status_notifier_item,
};
#[cfg(all(
    feature = "desktop-tray",
    any(target_os = "macos", target_os = "windows")
))]
pub use menu_tray::{build_tray_icon, build_tray_icon_builder};
#[cfg(all(
    feature = "desktop-menus",
    any(target_os = "macos", target_os = "windows")
))]
pub use muda;
pub use notify::{
    NotificationAction, NotificationActivationEvent, NotificationSpec,
    build_linux_notify_send_args, build_macos_osascript, build_windows_powershell_script,
    build_windows_toast_xml, clear_notification_activation_handler,
    dispatch_notification_activation, escape_applescript_string, escape_windows_toast_text,
    send_desktop_notification, send_desktop_notification_with_id,
    set_notification_activation_handler,
};
#[cfg(all(
    feature = "desktop-tray",
    any(target_os = "macos", target_os = "windows")
))]
pub use tray_icon;

/// Native OS multimodal clipboard implementing [`Clipboard`] via `arboard`.
///
/// Supports plain text, RGBA8 images, HTML with optional alt-text, and OS file lists while
/// degrading gracefully on headless displays without panicking.
#[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
pub struct SystemClipboard {
    inner: Mutex<Option<arboard::Clipboard>>,
}

#[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
impl SystemClipboard {
    /// Connects to the host OS clipboard, returning `None` on headless environments with no display.
    pub fn try_new() -> Option<Self> {
        arboard::Clipboard::new().ok().map(|cb| Self {
            inner: Mutex::new(Some(cb)),
        })
    }

    /// Creates a lazy clipboard adapter that connects on first read/write.
    pub fn new_lazy() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    fn with_clipboard<R>(&self, f: impl FnOnce(&mut arboard::Clipboard) -> R) -> Option<R> {
        let mut guard = self.inner.lock().ok()?;
        if guard.is_none() {
            *guard = arboard::Clipboard::new().ok();
        }
        guard.as_mut().map(f)
    }
}

#[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
impl Clipboard for SystemClipboard {
    fn read_text(&self) -> ClipboardText {
        let text = self.with_clipboard(|cb| cb.get_text().ok()).flatten();
        ClipboardText::Ready(text)
    }

    fn write_text(&self, text: &str) {
        let _ = self.with_clipboard(|cb| cb.set_text(text.to_owned()));
    }

    fn read_image(&self) -> Option<ClipboardImage> {
        let img = self.with_clipboard(|cb| cb.get_image().ok()).flatten()?;
        let width = u32::try_from(img.width).ok()?;
        let height = u32::try_from(img.height).ok()?;
        ClipboardImage::new(width, height, img.bytes.into_owned())
    }

    fn write_image(&self, image: &ClipboardImage) {
        let data = arboard::ImageData {
            width: image.width as usize,
            height: image.height as usize,
            bytes: Cow::Borrowed(image.rgba.as_slice()),
        };
        let _ = self.with_clipboard(|cb| cb.set_image(data));
    }

    fn read_html(&self) -> Option<String> {
        self.with_clipboard(|cb| cb.get().html().ok()).flatten()
    }

    fn write_html(&self, html: &str, alt_text: Option<&str>) {
        let _ = self.with_clipboard(|cb| cb.set_html(html, alt_text));
    }

    fn read_file_list(&self) -> Option<Vec<PathBuf>> {
        self.with_clipboard(|cb| cb.get().file_list().ok())
            .flatten()
    }

    fn write_file_list(&self, paths: &[PathBuf]) {
        let _ = self.with_clipboard(|cb| cb.set().file_list(paths));
    }
}
