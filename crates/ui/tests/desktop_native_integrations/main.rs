//! Integration tests for Workstream 3: Desktop OS Native Integrations
//! (menus, tray configs, desktop notifications, window attention, touch, drop, a11y, native islands).

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, OverlaySpec, WidgetNode,
};
use ironside_core::geometry::{Rect, Size};
use ironside_core::style::Style;
use ironside_core::types::WidgetId;
use ironside_engine::runtime::{
    DropPayload, ExternalDropKind, GestureKind, Modifiers as KeyModifiers, PointerEventKind,
    PointerType,
};
#[cfg(feature = "wasm-debug-host")]
use ironside_platform::WebWindowController;
use ironside_platform::desktop_services::{
    AppMenuSpec, DeepLinkUri, GlobalHotkeyManager, GlobalHotkeySpec, MenuEntrySpec,
    NotificationSpec, TrayConfig, UrlSchemeRegistration, build_linux_notify_send_args,
    build_macos_osascript, build_windows_powershell_script, escape_applescript_string,
    escape_windows_toast_text, map_macos_keycode, map_windows_virtual_key, map_x11_keysym,
    send_desktop_notification,
};
use ironside_platform::native_island::linux::encode_x11_char2b_pairs;
use ironside_platform::window_control::{format_dock_badge_label, map_windows_progress};
use ironside_platform::{
    MockNativeViewHost, Modifiers as PlatformModifiers, NativeCustomViewState, NativeHostCall,
    NativeIslandManager, NativeTextInputState, NativeViewKind, TaskbarProgressState,
    WindowControlError, WindowController,
};
use ironside_reactivity::Signal;
use ironside_ui::DesktopApp;
#[cfg(not(target_arch = "wasm32"))]
use ironside_ui::WinitHost;

mod part_1;
mod part_2;

use std::sync::{Arc, Mutex};
