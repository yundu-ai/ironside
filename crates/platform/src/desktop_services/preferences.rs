//! Cross-platform native system accessibility & visual preference probing and change detection
//! (ADR-0027 §1: zero subprocesses).
//!
//! - macOS: native `NSWorkspace` / `NSUserDefaults` via `objc2`
//! - Windows: native `SystemParametersInfoW` (`SPI_GETCLIENTAREAANIMATION`, `SPI_GETHIGHCONTRAST`)
//!   + `RegGetValueW` (`AppsUseLightTheme`)
//! - Linux: native FreeDesktop XDG Desktop Portal (`org.freedesktop.portal.Settings.Read`) over
//!   session D-Bus with deterministic fallback when headless

/// Preferred OS light/dark appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreferredColorScheme {
    #[default]
    NoPreference,
    Light,
    Dark,
}

/// Snapshot of host OS accessibility & visual preferences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SystemVisualPreferences {
    pub color_scheme: PreferredColorScheme,
    pub reduced_motion: bool,
    pub high_contrast: bool,
}

/// Lightweight change detector for live OS visual/accessibility preference updates.
#[derive(Debug, Clone)]
pub struct VisualPreferencesWatcher {
    last: SystemVisualPreferences,
}

impl VisualPreferencesWatcher {
    /// Captures the initial system preferences snapshot.
    pub fn new() -> Self {
        Self {
            last: query_system_visual_preferences(),
        }
    }

    /// Creates a watcher seeded with an explicit snapshot (useful for deterministic testing).
    pub const fn with_initial(initial: SystemVisualPreferences) -> Self {
        Self { last: initial }
    }

    /// Returns the most recently observed snapshot.
    pub const fn current(&self) -> SystemVisualPreferences {
        self.last
    }

    /// Polls the host OS and returns `Some(next)` only when any preference field changed.
    pub fn poll_changed(&mut self) -> Option<SystemVisualPreferences> {
        let next = query_system_visual_preferences();
        self.apply_snapshot(next)
    }

    /// Applies an externally delivered snapshot (e.g. from a window/theme event) and returns
    /// `Some(next)` when it differs from the previously observed state.
    pub fn apply_snapshot(
        &mut self,
        next: SystemVisualPreferences,
    ) -> Option<SystemVisualPreferences> {
        if next != self.last {
            self.last = next;
            Some(next)
        } else {
            None
        }
    }
}

impl Default for VisualPreferencesWatcher {
    fn default() -> Self {
        Self::new()
    }
}

/// Maps FreeDesktop XDG Desktop Portal `org.freedesktop.appearance` values (`color-scheme`,
/// `contrast`, `reduced-motion`) to [`SystemVisualPreferences`].
pub fn map_xdg_portal_appearance(
    color_scheme_code: Option<u32>,
    contrast_code: Option<u32>,
    reduced_motion_code: Option<u32>,
) -> SystemVisualPreferences {
    let color_scheme = match color_scheme_code {
        Some(1) => PreferredColorScheme::Dark,
        Some(2) => PreferredColorScheme::Light,
        _ => PreferredColorScheme::NoPreference,
    };
    let high_contrast = matches!(contrast_code, Some(1));
    let reduced_motion = matches!(reduced_motion_code, Some(1));
    SystemVisualPreferences {
        color_scheme,
        reduced_motion,
        high_contrast,
    }
}

/// Queries the host OS for current color scheme, reduced motion, and high contrast preferences
/// using native OS APIs without spawning external processes.
pub fn query_system_visual_preferences() -> SystemVisualPreferences {
    #[cfg(target_os = "macos")]
    {
        query_macos()
    }
    #[cfg(target_os = "windows")]
    {
        query_windows()
    }
    #[cfg(target_os = "linux")]
    {
        query_linux()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        SystemVisualPreferences::default()
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn query_macos() -> SystemVisualPreferences {
    use objc2::msg_send;
    use objc2::rc::autoreleasepool;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::NSString;

    autoreleasepool(|_| {
        let color_scheme = unsafe {
            let is_dark = AnyClass::get(c"NSUserDefaults").is_some_and(|cls| {
                let defaults: *mut AnyObject = msg_send![cls, standardUserDefaults];
                if defaults.is_null() {
                    return false;
                }
                let key = NSString::from_str("AppleInterfaceStyle");
                let val: *mut NSString = msg_send![defaults, stringForKey: &*key];
                if val.is_null() {
                    return false;
                }
                (*val).to_string().eq_ignore_ascii_case("dark")
            });
            if is_dark {
                PreferredColorScheme::Dark
            } else {
                PreferredColorScheme::Light
            }
        };

        let (reduced_motion, high_contrast) = unsafe {
            if let Some(ws_cls) = AnyClass::get(c"NSWorkspace") {
                let ws: *mut AnyObject = msg_send![ws_cls, sharedWorkspace];
                if !ws.is_null() {
                    let rm: Bool = msg_send![ws, accessibilityDisplayShouldReduceMotion];
                    let hc: Bool = msg_send![ws, accessibilityDisplayShouldIncreaseContrast];
                    (rm.as_bool(), hc.as_bool())
                } else {
                    (false, false)
                }
            } else {
                (false, false)
            }
        };

        SystemVisualPreferences {
            color_scheme,
            reduced_motion,
            high_contrast,
        }
    })
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn query_windows() -> SystemVisualPreferences {
    use std::ffi::c_void;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SystemParametersInfoW,
    };

    #[repr(C)]
    struct HighContrastW {
        cb_size: u32,
        dw_flags: u32,
        lpsz_default_scheme: *mut u16,
    }

    const HCF_HIGHCONTRASTON: u32 = 0x0001;
    const HKEY_CURRENT_USER: isize = -2147483647isize; // 0x80000001
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }

    let mut animations_enabled: i32 = 1;
    let anim_ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut animations_enabled as *mut i32).cast::<c_void>(),
            0,
        )
    };
    let reduced_motion = anim_ok != 0 && animations_enabled == 0;

    let mut hc = HighContrastW {
        cb_size: std::mem::size_of::<HighContrastW>() as u32,
        dw_flags: 0,
        lpsz_default_scheme: std::ptr::null_mut(),
    };
    let hc_ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cb_size,
            (&mut hc as *mut HighContrastW).cast::<c_void>(),
            0,
        )
    };
    let high_contrast = hc_ok != 0 && (hc.dw_flags & HCF_HIGHCONTRASTON) != 0;

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut light_theme: u32 = 1;
    let mut data_size: u32 = std::mem::size_of::<u32>() as u32;
    let reg_status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut light_theme as *mut u32).cast::<c_void>(),
            &mut data_size,
        )
    };
    let color_scheme = if reg_status == 0 {
        if light_theme == 0 {
            PreferredColorScheme::Dark
        } else {
            PreferredColorScheme::Light
        }
    } else {
        PreferredColorScheme::NoPreference
    };

    SystemVisualPreferences {
        color_scheme,
        reduced_motion,
        high_contrast,
    }
}

#[cfg(target_os = "linux")]
fn query_linux() -> SystemVisualPreferences {
    use super::dbus::{
        SessionDbusConnection, decode_variant_u32, encode_portal_settings_read_body,
    };

    if let Ok(mut conn) = SessionDbusConnection::connect() {
        let read_setting = |conn: &mut SessionDbusConnection, key: &str| -> Option<u32> {
            let body = encode_portal_settings_read_body("org.freedesktop.appearance", key);
            let reply = conn
                .call(
                    "org.freedesktop.portal.Desktop",
                    "/org/freedesktop/portal/desktop",
                    "org.freedesktop.portal.Settings",
                    "Read",
                    "ss",
                    &body,
                )
                .ok()?;
            decode_variant_u32(&reply)
        };
        let cs = read_setting(&mut conn, "color-scheme");
        let hc = read_setting(&mut conn, "contrast");
        let rm = read_setting(&mut conn, "reduced-motion");
        if cs.is_some() || hc.is_some() || rm.is_some() {
            return map_xdg_portal_appearance(cs, hc, rm);
        }
    }

    // Headless / non-portal session fallback.
    let gtk_theme = std::env::var("GTK_THEME")
        .unwrap_or_default()
        .to_lowercase();
    let color_scheme = if gtk_theme.contains("dark") {
        PreferredColorScheme::Dark
    } else if !gtk_theme.is_empty() {
        PreferredColorScheme::Light
    } else {
        PreferredColorScheme::NoPreference
    };
    let high_contrast = gtk_theme.contains("highcontrast") || gtk_theme.contains("high-contrast");
    SystemVisualPreferences {
        color_scheme,
        reduced_motion: false,
        high_contrast,
    }
}

/// Queries the full six-platform [`ironside_core::a11y::AccessibilityPreferences`] snapshot
/// (`font_scale`, `high_contrast`, `reduced_motion`, `reduced_transparency`, `screen_reader_active`)
/// using zero-subprocess host OS APIs (ADR-0040 §2).
pub fn query_accessibility_preferences() -> ironside_core::a11y::AccessibilityPreferences {
    let base = query_system_visual_preferences();
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "windows", target_os = "linux")),
        allow(unused_mut)
    )]
    let mut prefs = ironside_core::a11y::AccessibilityPreferences {
        font_scale: 1.0,
        high_contrast: base.high_contrast,
        forced_colors: None,
        reduced_motion: base.reduced_motion,
        reduced_transparency: base.high_contrast,
        screen_reader_active: false,
    };

    #[cfg(target_os = "macos")]
    #[allow(unsafe_code)]
    {
        use objc2::msg_send;
        use objc2::rc::autoreleasepool;
        use objc2::runtime::{AnyClass, AnyObject, Bool};
        autoreleasepool(|_| unsafe {
            if let Some(ws_cls) = AnyClass::get(c"NSWorkspace") {
                let ws: *mut AnyObject = msg_send![ws_cls, sharedWorkspace];
                if !ws.is_null() {
                    let rt: Bool = msg_send![ws, accessibilityDisplayShouldReduceTransparency];
                    let vo: Bool = msg_send![ws, isVoiceOverEnabled];
                    prefs.reduced_transparency |= rt.as_bool();
                    prefs.screen_reader_active = vo.as_bool();
                }
            }
        });
    }

    #[cfg(target_os = "windows")]
    #[allow(unsafe_code)]
    {
        use std::ffi::c_void;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SPI_GETSCREENREADER, SystemParametersInfoW,
        };
        let mut sr: i32 = 0;
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETSCREENREADER,
                0,
                (&mut sr as *mut i32).cast::<c_void>(),
                0,
            )
        };
        if ok != 0 {
            prefs.screen_reader_active = sr != 0;
        }
        if prefs.high_contrast {
            prefs.forced_colors = Some(match base.color_scheme {
                PreferredColorScheme::Light => {
                    ironside_core::a11y::ForcedColorPalette::high_contrast_white()
                }
                _ => ironside_core::a11y::ForcedColorPalette::high_contrast_black(),
            });
        }
    }

    #[cfg(target_os = "linux")]
    {
        if std::env::var("ACCESSIBILITY_ENABLED").is_ok_and(|v| v == "1") {
            prefs.screen_reader_active = true;
        }
    }

    prefs
}
