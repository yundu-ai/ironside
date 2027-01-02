//! Per-target compile-time `src/platform/*` slices, manifest, assets, and README for the
//! `six-platform` starter template (ADR-0043).

pub(super) fn render_platform_slice_files(crate_name: &str) -> Vec<(String, String)> {
    let platform_mod = r#"//! Compile-time Platform Slice boundary (ADR-0043).
//!
//! Only the active target OS slice is compiled into the final binary.

#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "android")]
mod android;
#[cfg(target_env = "ohos")]
mod harmonyos;
#[cfg(any(
    target_os = "macos",
    target_os = "windows",
    all(target_os = "linux", not(target_env = "ohos"))
))]
mod desktop;

use ironside::prelude::Error;

use crate::app::AppView;

/// Compile-time descriptor of the active native Platform Slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformSliceInfo {
    pub name: &'static str,
    pub family: &'static str,
    pub default_viewport: (u32, u32),
    pub desktop_window: bool,
}

/// Returns the compile-time active native Platform Slice identifier.
pub const fn active_slice_name() -> &'static str {
    active_slice().name
}

/// Returns structured compile-time Platform Slice metadata.
pub const fn active_slice() -> PlatformSliceInfo {
    #[cfg(target_os = "ios")]
    {
        ios::SLICE
    }
    #[cfg(target_os = "android")]
    {
        android::SLICE
    }
    #[cfg(target_env = "ohos")]
    {
        harmonyos::SLICE
    }
    #[cfg(any(
        target_os = "macos",
        target_os = "windows",
        all(target_os = "linux", not(target_env = "ohos"))
    ))]
    {
        desktop::SLICE
    }
    #[cfg(not(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        target_os = "macos",
        target_os = "windows",
        target_os = "linux"
    )))]
    {
        PlatformSliceInfo {
            name: "headless",
            family: "headless",
            default_viewport: (640, 360),
            desktop_window: false,
        }
    }
}

/// Mounts and launches `view` through the active target slice entrypoint.
pub fn launch_app(title: &str, view: AppView) -> Result<(), Error> {
    #[cfg(any(
        target_os = "macos",
        target_os = "windows",
        all(target_os = "linux", not(target_env = "ohos"))
    ))]
    {
        desktop::launch_app(title, view)
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "windows",
        all(target_os = "linux", not(target_env = "ohos"))
    )))]
    {
        let (width, height) = active_slice().default_viewport;
        ironside::AppBuilder::new(title)
            .size(width, height)
            .run(view)
    }
}
"#
    .to_string();

    let platform_ios = r#"//! iOS-exclusive native Platform Slice configuration (compiled only for `target_os = "ios"`).

use super::PlatformSliceInfo;

pub const SLICE: PlatformSliceInfo = PlatformSliceInfo {
    name: "ios",
    family: "apple-mobile",
    default_viewport: (393, 852),
    desktop_window: false,
};
"#
    .to_string();

    let platform_android = r#"//! Android-exclusive native Platform Slice configuration (compiled only for `target_os = "android"`).

use super::PlatformSliceInfo;

pub const SLICE: PlatformSliceInfo = PlatformSliceInfo {
    name: "android",
    family: "android-mobile",
    default_viewport: (412, 915),
    desktop_window: false,
};
"#
    .to_string();

    let platform_harmonyos = r#"//! HarmonyOS-exclusive native Platform Slice configuration (compiled only for `target_env = "ohos"`).

use super::PlatformSliceInfo;

pub const SLICE: PlatformSliceInfo = PlatformSliceInfo {
    name: "harmonyos",
    family: "harmonyos-mobile",
    default_viewport: (384, 840),
    desktop_window: false,
};
"#
    .to_string();

    let platform_desktop =
        r#"//! Desktop-exclusive native Platform Slice (macOS / Windows / Linux).

use ironside::prelude::{Error, run_window};

use super::PlatformSliceInfo;
use crate::app::AppView;

#[cfg(target_os = "macos")]
pub const SLICE: PlatformSliceInfo = PlatformSliceInfo {
    name: "macos",
    family: "desktop",
    default_viewport: (560, 260),
    desktop_window: true,
};

#[cfg(target_os = "windows")]
pub const SLICE: PlatformSliceInfo = PlatformSliceInfo {
    name: "windows",
    family: "desktop",
    default_viewport: (560, 260),
    desktop_window: true,
};

#[cfg(all(target_os = "linux", not(target_env = "ohos")))]
pub const SLICE: PlatformSliceInfo = PlatformSliceInfo {
    name: "linux",
    family: "desktop",
    default_viewport: (560, 260),
    desktop_window: true,
};

/// Launches the shared `AppView` inside a native desktop window (with default AccessKit).
pub fn launch_app(title: &str, view: AppView) -> Result<(), Error> {
    let (width, height) = SLICE.default_viewport;
    run_window(title, width, height, view)
}
"#
        .to_string();

    let shells_manifest = format!(
        r#"{{
  "app": "{crate_name}",
  "architecture": "platform-slice-v1",
  "targets": ["macos", "windows", "linux", "ios", "android", "harmonyos"],
  "zero_webview_core": true,
  "assets": {{
    "shared": "assets/shared",
    "target_exclusive": {{
      "macos": "assets/macos",
      "windows": "assets/windows",
      "linux": "assets/linux",
      "ios": "assets/ios",
      "android": "assets/android",
      "harmonyos": "assets/harmonyos"
    }}
  }},
  "commands": {{
    "doctor": "is doctor",
    "live_preview": "is dev --qr --package {crate_name} --bin {crate_name}",
    "live_preview_usb": "is dev --qr --usb --package {crate_name} --bin {crate_name}",
    "package_ios": "is package --target ios",
    "package_android": "is package --target android",
    "package_harmonyos": "is package --target harmonyos",
    "harmonyos_stage_har": "bash harmonyos/scripts/stage-shell-har.sh <ironside.har>",
    "harmonyos_build_hap": "bash harmonyos/scripts/build-hap.sh <ironside.har>",
    "package_macos": "is package --target macos",
    "package_linux": "is package --target linux",
    "package_windows": "is package --target windows"
  }}
}}
"#
    );

    let readme = format!(
        r#"# {crate_name}

Six-platform pure-native **Platform Slice** project generated by `is new --template six-platform` (ADR-0043, ADR-0052).

## Architecture: Compile-Time Slices vs Runtime `TargetPlatform`

- `src/app/{{mod,state,view}}.rs`: Pure shared `KernelApp` state machine + declarative `rsx!` UI depending only on `ironside` (`default-features = false, features = ["bitmap"]`). Pure visual/navigation differences read `current_target_platform()` at runtime.
- `src/platform/{{mod,ios,android,harmonyos,desktop}}.rs`: Compile-time native SDK slices strictly isolated by `#[cfg(target_os = "...")]` / `#[cfg(target_env = "ohos")]`. Desktop targets enable `ironside` feature `desktop` (native window + default AccessKit) without leaking `winit` into iOS, Android, or HarmonyOS slices.
- `harmonyos/`: Minimal buildable ArkUI consumer project whose `entry` module depends on `@ironside/shell` through an ohpm local HAR (`file:../vendor/ironside.har`), zero web runtime/DOM. Stage the HAR with `harmonyos/scripts/stage-shell-har.sh` and build with `harmonyos/scripts/build-hap.sh` (requires DevEco/hvigor/ohpm; public ohpm publish pending credentials).

## Commands

```bash
is doctor
cargo test
cargo run
bash harmonyos/scripts/build-hap.sh /path/to/ironside.har
```
"#
    );

    vec![
        ("src/platform/mod.rs".to_string(), platform_mod),
        ("src/platform/ios.rs".to_string(), platform_ios),
        ("src/platform/android.rs".to_string(), platform_android),
        ("src/platform/harmonyos.rs".to_string(), platform_harmonyos),
        ("src/platform/desktop.rs".to_string(), platform_desktop),
        ("ironside.platforms.json".to_string(), shells_manifest),
        (
            "assets/shared/theme.tokens.json".to_string(),
            "{\n  \"base\": \"dark\",\n  \"accent_primary\": \"#3B82F6\",\n  \"surface_canvas\": \"#0F172A\"\n}\n"
                .to_string(),
        ),
        ("README.md".to_string(), readme),
    ]
}
