//! Application entry points (`run_window`, `AppBuilder`, `IronsideApp`) and headless detection.

use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_core::types::Error;
use ironside_widget::semantic_surface::KernelSurfaceSync;
use ironside_widget::{ThemeMode, set_theme_mode};

use crate::session::{DesktopSession, HeadlessRunReport};

#[derive(Debug, Clone)]
pub(crate) struct AppConfig {
    pub(crate) title: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) resizable: bool,
    pub(crate) decorations: bool,
    pub(crate) always_on_top: bool,
    pub(crate) min_size: Option<(u32, u32)>,
    pub(crate) theme_mode: Option<ThemeMode>,
}

impl AppConfig {
    fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            width: 800,
            height: 600,
            resizable: true,
            decorations: true,
            always_on_top: false,
            min_size: None,
            theme_mode: None,
        }
    }
}

/// Returns `true` when running under explicit headless verification (`IRONSIDE_HEADLESS=1|true|yes`)
/// or on desktop Linux when neither `DISPLAY` nor `WAYLAND_DISPLAY` is set.
pub fn is_headless_environment() -> bool {
    if let Ok(raw) = std::env::var("IRONSIDE_HEADLESS") {
        let normalized = raw.trim().to_ascii_lowercase();
        if matches!(normalized.as_str(), "1" | "true" | "yes" | "on") {
            return true;
        }
        if matches!(normalized.as_str(), "0" | "false" | "no" | "off") {
            return false;
        }
    }
    #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
    {
        let has_x11 = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
        let has_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        if !has_x11 && !has_wayland {
            return true;
        }
    }
    false
}

/// Fluent builder for launching a native Ironside desktop window (or headless verification session).
#[derive(Clone)]
pub struct AppBuilder {
    config: AppConfig,
    kernel_sync: Option<KernelSurfaceSync>,
}

impl AppBuilder {
    /// Creates a new builder with the given window `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            config: AppConfig::new(title),
            kernel_sync: None,
        }
    }

    /// Sets the initial logical window width and height in logical pixels.
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.config.width = width.max(1);
        self.config.height = height.max(1);
        self
    }

    /// Sets the minimum logical window size.
    pub fn min_size(mut self, min_width: u32, min_height: u32) -> Self {
        self.config.min_size = Some((min_width, min_height));
        self
    }

    /// Controls whether the native window is resizable.
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.config.resizable = resizable;
        self
    }

    /// Controls whether OS title-bar decorations are shown.
    pub fn decorations(mut self, decorations: bool) -> Self {
        self.config.decorations = decorations;
        self
    }

    /// Keeps the native window above regular windows when `true`.
    pub fn always_on_top(mut self, always_on_top: bool) -> Self {
        self.config.always_on_top = always_on_top;
        self
    }

    /// Applies an initial [`ThemeMode`] (`System`, `Light`, or `Dark`) before mounting `root`.
    pub fn theme_mode(mut self, mode: ThemeMode) -> Self {
        self.config.theme_mode = Some(mode);
        self
    }

    /// Binds an `AgentKernel` [`KernelSurfaceSync`] for live wakeup redraws and semantic A11y routing.
    pub fn with_kernel_sync(mut self, sync: KernelSurfaceSync) -> Self {
        self.kernel_sync = Some(sync);
        self
    }

    /// Builds a programmable [`DesktopSession`] matching this builder's size, theme, and kernel sync.
    pub fn build_session<C: Component>(&self, root: C) -> DesktopSession {
        if let Some(mode) = self.config.theme_mode {
            set_theme_mode(mode);
        }
        let logical = Size::new(self.config.width as f32, self.config.height as f32);
        match self.kernel_sync.clone() {
            Some(sync) => DesktopSession::with_kernel_sync(root, sync, logical, 1.0),
            None => DesktopSession::with_scale(root, logical, 1.0),
        }
    }

    /// Runs a real first-frame headless mount, layout, AccessKit export, and scene build without
    /// entering a blocking GUI event loop.
    pub fn run_headless<C: Component>(self, root: C) -> Result<HeadlessRunReport, Error> {
        let mut session = self.build_session(root);
        let report = session.verify_first_frame(&self.config.title)?;
        println!(
            "Ironside headless session verified: title=\"{}\", size={}x{}, draw_calls={}, accesskit_nodes={}",
            report.title, report.width, report.height, report.draw_calls, report.accesskit_nodes
        );
        Ok(report)
    }

    /// Launches a native interactive desktop window (with default AccessKit accessibility).
    ///
    /// When [`is_headless_environment()`] is `true` (or when compiled without the `desktop`
    /// feature), runs [`Self::run_headless`] to mount, lay out, build the initial scene, and
    /// verify the accessibility tree cleanly.
    pub fn run<C: Component>(self, root: C) -> Result<(), Error> {
        if let Some(mode) = self.config.theme_mode {
            set_theme_mode(mode);
        }
        if is_headless_environment() {
            let _ = self.run_headless(root)?;
            return Ok(());
        }
        #[cfg(all(feature = "desktop", not(target_arch = "wasm32")))]
        {
            crate::window::run_native_window(self.config, root, self.kernel_sync)
        }
        #[cfg(not(all(feature = "desktop", not(target_arch = "wasm32"))))]
        {
            let _ = self.run_headless(root)?;
            Ok(())
        }
    }
}

/// Self-contained application descriptor pairing a root [`Component`] with window settings.
pub struct IronsideApp<C: Component> {
    builder: AppBuilder,
    root: C,
}

impl<C: Component> IronsideApp<C> {
    /// Creates an [`IronsideApp`] with `title` and root component `root`.
    pub fn new(title: impl Into<String>, root: C) -> Self {
        Self {
            builder: AppBuilder::new(title),
            root,
        }
    }

    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.builder = self.builder.size(width, height);
        self
    }

    pub fn theme_mode(mut self, mode: ThemeMode) -> Self {
        self.builder = self.builder.theme_mode(mode);
        self
    }

    pub fn with_kernel_sync(mut self, sync: KernelSurfaceSync) -> Self {
        self.builder = self.builder.with_kernel_sync(sync);
        self
    }

    pub fn into_session(self) -> DesktopSession {
        self.builder.build_session(self.root)
    }

    pub fn run(self) -> Result<(), Error> {
        self.builder.run(self.root)
    }
}

/// Opens a native interactive desktop window (with default AccessKit accessibility) for `root`.
///
/// Under `IRONSIDE_HEADLESS=1` (or Linux without a display server), executes a real first-frame
/// [`DesktopSession`] mount, layout, AccessKit tree export, and scene build with diagnostic output.
pub fn run_window<C: Component>(
    title: impl Into<String>,
    width: u32,
    height: u32,
    root: C,
) -> Result<(), Error> {
    AppBuilder::new(title).size(width, height).run(root)
}
