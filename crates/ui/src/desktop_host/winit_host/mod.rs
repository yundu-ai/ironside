//! Multi-window `winit` desktop GPU host (`WinitHost`) and UI-thread window manager context.

mod events;
mod input;
mod render_backend;
mod runner;
mod window_state;

use std::time::Instant;

use ironside_core::component::Component;
use ironside_core::types::{Error, WidgetId};
use ironside_engine::bitmap::BitmapTextureRegistry;
use ironside_engine::runtime::{DropPayload, Modifiers as KeyModifiers};
use ironside_kernel::KernelSubscription;
use ironside_platform::{
    DeepLinkUri, DesktopNativeViewHost, NativeCustomViewState, NativeIslandCapability,
    NativeIslandError, NativeIslandManager, NativeTextInputState, NativeViewHost,
    TaskbarProgressState, VisualPreferencesWatcher, WindowConfig, WindowControlError,
    WindowController, WindowHandle, WinitWindowController, parse_launch_deep_links,
};
use ironside_widget::SystemColorScheme;
use winit::dpi::LogicalSize;
use winit::event::TouchPhase;
#[cfg(feature = "a11y-accesskit")]
use winit::event_loop::EventLoopProxy;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Theme, Window, WindowAttributes, WindowLevel};

use super::DesktopApp;
use super::extensions::{
    DesktopEventProxy, DesktopWakeEvent, HostExtensionHooks, WindowClosedHook,
};
use runner::{NativeIslandSyncHook, WinitRunner};
use window_state::{CreateWindowParams, HostWindow, WindowTable};

pub struct WinitHost;

impl WinitHost {
    pub fn run<C: Component>(config: WindowConfig, root: C) -> std::result::Result<(), Error> {
        Self::run_with_extensions::<C, ()>(config, root, None, HostExtensionHooks::default())
    }

    /// Runs the desktop GPU window with `EventLoopProxy` wakeups bound to external `AgentKernel`
    /// updates and (when compiled with `a11y-accesskit`) native OS accessibility.
    pub fn run_with_kernel_sync<C: Component>(
        config: WindowConfig,
        root: C,
        sync: ironside_widget::semantic_surface::KernelSurfaceSync,
    ) -> std::result::Result<(), Error> {
        Self::run_with_extensions::<C, ()>(config, root, Some(sync), HostExtensionHooks::default())
    }

    /// Runs the multi-window desktop GPU host with custom event injection, per-window control
    /// hooks, bitmap texture sync, and dynamic child window creation.
    pub fn run_with_extensions<C: Component, E: Send + 'static>(
        config: WindowConfig,
        root: C,
        sync: Option<ironside_widget::semantic_surface::KernelSurfaceSync>,
        hooks: HostExtensionHooks<E>,
    ) -> std::result::Result<(), Error> {
        Self::run_inner(config, root, sync, hooks, None)
    }

    /// Runs the multi-window desktop GPU host with an automatic Native View Island sync callback
    /// backed by [`DesktopNativeViewHost`], invoked after frames, resizes, and native edit wakeups.
    pub fn run_with_native_islands<C, E, F>(
        config: WindowConfig,
        root: C,
        sync: Option<ironside_widget::semantic_surface::KernelSurfaceSync>,
        hooks: HostExtensionHooks<E>,
        on_sync_islands: F,
    ) -> std::result::Result<(), Error>
    where
        C: Component,
        E: Send + 'static,
        F: FnMut(WindowHandle, &mut DesktopApp, &mut NativeIslandManager<DesktopNativeViewHost>)
            + 'static,
    {
        Self::run_inner(config, root, sync, hooks, Some(Box::new(on_sync_islands)))
    }

    fn run_inner<C: Component, E: Send + 'static>(
        config: WindowConfig,
        root: C,
        sync: Option<ironside_widget::semantic_surface::KernelSurfaceSync>,
        hooks: HostExtensionHooks<E>,
        native_island_sync: Option<NativeIslandSyncHook>,
    ) -> std::result::Result<(), Error> {
        #[cfg(feature = "debug")]
        let _debug_guard = ironside_devtools::DebugModeGuard::from_env(&config.title);
        #[cfg(feature = "debug")]
        let preview_ipc = crate::desktop_host::PreviewIpcBridge::from_env()
            .ok()
            .flatten();
        let event_loop = EventLoop::<DesktopWakeEvent<E>>::with_user_event()
            .build()
            .map_err(|err| Error::PlatformError(format!("failed to create event loop: {err}")))?;
        event_loop.set_control_flow(ControlFlow::Wait);

        let raw_proxy = event_loop.create_proxy();
        let proxy = DesktopEventProxy {
            proxy: raw_proxy.clone(),
        };
        #[cfg(feature = "a11y-accesskit")]
        let a11y_proxy = raw_proxy;

        let _kernel_sub: Option<KernelSubscription> = sync.as_ref().map(|handle| {
            let wake = proxy.clone();
            handle.bind_wakeup(move |_change| {
                let _ = wake.wake_kernel();
            })
        });

        let mut runner = WinitRunner {
            primary_config: config,
            pending_root: Some(Box::new(root)),
            sync,
            proxy,
            hooks,
            native_island_sync,
            #[cfg(feature = "debug")]
            preview_ipc,
            #[cfg(feature = "a11y-accesskit")]
            a11y_proxy,
            table: WindowTable::new(),
            modifiers: KeyModifiers::default(),
            visual_prefs_watcher: VisualPreferencesWatcher::new(),
            started_at: Instant::now(),
            startup_error: None,
        };

        event_loop
            .run_app(&mut runner)
            .map_err(|err| Error::PlatformError(format!("event loop error: {err}")))?;

        if let Some(err) = runner.startup_error {
            return Err(err);
        }
        Ok(())
    }

    /// Synchronizes Native View Islands against a [`DesktopApp`], automatically hiding islands
    /// occluded by active modal or intersecting non-modal overlays (ADR-0017 §9).
    pub fn sync_native_islands<H: NativeViewHost>(
        app: &DesktopApp,
        manager: &mut NativeIslandManager<H>,
        desired: &[NativeTextInputState],
    ) {
        app.sync_native_islands(manager, desired);
    }

    /// Synchronizes general custom Native View Islands (WebView, video, map, plugin views) while
    /// hiding views occluded by active modal or intersecting non-modal overlays.
    pub fn sync_custom_native_islands<H: NativeViewHost>(
        app: &DesktopApp,
        manager: &mut NativeIslandManager<H>,
        desired: &[NativeCustomViewState],
    ) -> std::result::Result<(), NativeIslandError> {
        let has_modal = app.has_modal_overlay();
        let non_modal_rects = app.non_modal_overlay_rects();
        manager.sync_custom_views(desired, has_modal, &non_modal_rects)
    }

    /// Dispatches a `winit` touch event into a [`DesktopApp`] as [`PointerType::Touch`].
    pub fn dispatch_touch(
        app: &mut DesktopApp,
        phase: TouchPhase,
        physical_x: f64,
        physical_y: f64,
        modifiers: KeyModifiers,
    ) -> bool {
        input::dispatch_touch_to_app(app, phase, physical_x, physical_y, modifiers)
    }

    /// Dispatches a `winit` trackpad pinch gesture into [`DesktopApp`] at `physical_pos`.
    pub fn dispatch_pinch_gesture(
        app: &mut DesktopApp,
        physical_pos: (f64, f64),
        delta: f64,
        modifiers: KeyModifiers,
    ) -> bool {
        input::dispatch_pinch_gesture_to_app(app, physical_pos, delta, modifiers)
    }

    /// Dispatches a `winit` trackpad rotation gesture (`delta_degrees`) into [`DesktopApp`] at
    /// `physical_pos`.
    pub fn dispatch_rotation_gesture(
        app: &mut DesktopApp,
        physical_pos: (f64, f64),
        delta_degrees: f32,
        modifiers: KeyModifiers,
    ) -> bool {
        input::dispatch_rotation_gesture_to_app(app, physical_pos, delta_degrees, modifiers)
    }

    /// Parses a single RFC 3986 deep-link URI delivered by the host OS.
    pub fn parse_deep_link(raw: &str) -> std::result::Result<DeepLinkUri, String> {
        DeepLinkUri::parse(raw)
    }

    /// Extracts deep-link URIs matching `allowed_schemes` from desktop launch arguments (`argv`).
    pub fn extract_launch_deep_links(
        args: &[String],
        allowed_schemes: &[&str],
    ) -> Vec<DeepLinkUri> {
        parse_launch_deep_links(args, allowed_schemes)
    }

    /// Classifies raw dropped UTF-8 text or `text/uri-list` payloads via `ironside_platform::drop`.
    pub fn classify_drop_text(raw: &str, start_handle: u64) -> Option<DropPayload> {
        input::classify_desktop_drop_text(raw, start_handle)
    }

    /// Classifies and dispatches a raw text or URI-list drop into [`DesktopApp`].
    pub fn dispatch_dropped_text(
        app: &mut DesktopApp,
        physical_pos: (f64, f64),
        raw: &str,
        is_drop: bool,
        start_handle: u64,
    ) -> bool {
        let Some(payload) = input::classify_desktop_drop_text(raw, start_handle) else {
            return false;
        };
        input::dispatch_drop_payload_to_app(app, physical_pos, payload, is_drop)
    }

    /// Decodes and dispatches an AccessKit action request against any [`DesktopApp`] (kernel-backed
    /// or standalone plain `Component` window).
    #[cfg(feature = "a11y-accesskit")]
    pub fn dispatch_accesskit_action(
        app: &mut DesktopApp,
        req: &ironside_platform::a11y::accesskit::ActionRequest,
    ) -> bool {
        input::apply_accesskit_action(app, req)
    }
}

/// UI-thread context passed to [`HostExtensionHooks::on_multi_window_event`] for opening,
/// controlling, inspecting, and closing real OS windows while sharing `!Send` reactive `Signal`s.
pub struct MultiWindowContext<'a, E: Send + 'static> {
    event_loop: &'a ActiveEventLoop,
    table: &'a mut WindowTable,
    proxy: &'a DesktopEventProxy<E>,
    shared_bitmaps: Option<&'a BitmapTextureRegistry>,
    on_window_closed: Option<&'a mut WindowClosedHook>,
    #[cfg(feature = "a11y-accesskit")]
    a11y_proxy: &'a EventLoopProxy<DesktopWakeEvent<E>>,
}

impl<'a, E: Send + 'static> MultiWindowContext<'a, E> {
    /// Creates and shows a new OS child window backed by its own `GpuRenderer` and `DesktopApp`.
    pub fn open_window<C: Component>(
        &mut self,
        config: WindowConfig,
        root: C,
    ) -> Result<WindowHandle, Error> {
        let handle = self.table.allocate_handle();
        let host_window = HostWindow::create(
            self.event_loop,
            CreateWindowParams {
                handle,
                is_primary: false,
                config: &config,
                root: Box::new(root),
                sync: None,
                shared_bitmaps: self.shared_bitmaps.cloned(),
                proxy: self.proxy,
                #[cfg(feature = "a11y-accesskit")]
                a11y_proxy: self.a11y_proxy,
            },
        )?;
        self.table.insert(host_window);
        Ok(handle)
    }

    /// Closes a window by [`WindowHandle`], unmounting its component tree and releasing its GPU
    /// surface. Closing the primary window destroys all windows and exits the event loop.
    pub fn close_window(&mut self, handle: WindowHandle) -> bool {
        self.table.close_window(
            self.event_loop,
            handle,
            self.on_window_closed.as_deref_mut(),
        )
    }

    pub fn primary_handle(&self) -> Option<WindowHandle> {
        self.table.primary_handle()
    }

    pub fn window_handles(&self) -> Vec<WindowHandle> {
        self.table.handles()
    }

    pub fn controller(&self, handle: WindowHandle) -> Option<&WinitWindowController> {
        self.table.get_by_handle(handle).map(|w| &w.controller)
    }

    pub fn app_mut(&mut self, handle: WindowHandle) -> Option<&mut DesktopApp> {
        self.table.get_mut_by_handle(handle).map(|w| &mut w.app)
    }

    /// Lazily attaches a [`DesktopNativeViewHost`] to `handle` and returns its capability report.
    pub fn attach_native_islands(
        &mut self,
        handle: WindowHandle,
    ) -> Option<NativeIslandCapability> {
        self.table
            .get_mut_by_handle(handle)
            .map(HostWindow::attach_native_islands)
    }

    /// Synchronizes Native View Islands for `handle`, hiding islands occluded by overlays.
    pub fn sync_native_islands(
        &mut self,
        handle: WindowHandle,
        desired: &[NativeTextInputState],
    ) -> Option<NativeIslandCapability> {
        self.table
            .get_mut_by_handle(handle)
            .map(|w| w.sync_native_islands(desired))
    }

    /// Drains deduplicated native text updates from `handle`'s attached Native View Islands.
    pub fn poll_native_island_events(&mut self, handle: WindowHandle) -> Vec<(WidgetId, String)> {
        self.table
            .get_mut_by_handle(handle)
            .map_or_else(Vec::new, HostWindow::poll_native_island_events)
    }

    pub fn native_islands(
        &self,
        handle: WindowHandle,
    ) -> Option<&NativeIslandManager<DesktopNativeViewHost>> {
        self.table
            .get_by_handle(handle)
            .and_then(|w| w.native_islands.as_ref())
    }

    pub fn native_islands_mut(
        &mut self,
        handle: WindowHandle,
    ) -> Option<&mut NativeIslandManager<DesktopNativeViewHost>> {
        self.table
            .get_mut_by_handle(handle)
            .and_then(|w| w.native_islands.as_mut())
    }

    /// Classifies and dispatches a raw text or `text/uri-list` drop into `handle`.
    pub fn dispatch_dropped_text(
        &mut self,
        handle: WindowHandle,
        raw: &str,
        is_drop: bool,
    ) -> bool {
        let drop_handle = self.table.allocate_drop_handle();
        self.table
            .get_mut_by_handle(handle)
            .is_some_and(|w| w.dispatch_text_drop(raw, is_drop, drop_handle))
    }

    fn require_controller(
        &self,
        handle: WindowHandle,
    ) -> Result<&WinitWindowController, WindowControlError> {
        self.controller(handle).ok_or_else(|| {
            WindowControlError::Platform(format!("unknown window handle {}", handle.0))
        })
    }

    pub fn show_window(&self, handle: WindowHandle) -> Result<(), WindowControlError> {
        let ctrl = self.require_controller(handle)?;
        ctrl.show()?;
        ctrl.window().request_redraw();
        Ok(())
    }

    pub fn hide_window(&self, handle: WindowHandle) -> Result<(), WindowControlError> {
        self.require_controller(handle)?.hide()
    }

    pub fn focus_window(&self, handle: WindowHandle) -> Result<(), WindowControlError> {
        self.require_controller(handle)?.focus()
    }

    pub fn set_window_title(
        &self,
        handle: WindowHandle,
        title: &str,
    ) -> Result<(), WindowControlError> {
        self.require_controller(handle)?.set_title(title)
    }

    pub fn request_user_attention(
        &self,
        handle: WindowHandle,
        critical: bool,
    ) -> Result<(), WindowControlError> {
        self.require_controller(handle)?
            .request_user_attention(critical)
    }

    pub fn set_taskbar_progress(
        &self,
        handle: WindowHandle,
        state: TaskbarProgressState,
    ) -> Result<(), WindowControlError> {
        self.require_controller(handle)?.set_taskbar_progress(state)
    }

    pub fn request_redraw(&self, handle: WindowHandle) {
        if let Some(w) = self.table.get_by_handle(handle) {
            w.window.request_redraw();
        }
    }

    /// Flushes reactive updates and pending bitmap sync across all open windows.
    pub fn flush_all(&mut self) {
        self.table.flush_all();
    }

    /// Destroys all open windows cleanly and exits the desktop event loop.
    pub fn exit(&mut self) {
        self.table.close_all(self.event_loop);
    }
}

struct BoxedRoot(Box<dyn Component>);

impl Component for BoxedRoot {
    fn build(
        &self,
        ctx: &mut ironside_core::component::BuildContext,
    ) -> ironside_core::component::WidgetNode {
        self.0.build(ctx)
    }

    fn on_mount(&mut self) {
        self.0.on_mount();
    }

    fn on_unmount(&mut self) {
        self.0.on_unmount();
    }
}

pub(crate) fn build_window_attributes(config: &WindowConfig) -> WindowAttributes {
    let mut attrs = Window::default_attributes()
        .with_title(config.title.clone())
        .with_inner_size(LogicalSize::new(
            f64::from(config.width),
            f64::from(config.height),
        ))
        .with_resizable(config.resizable)
        .with_decorations(config.decorations);

    if config.always_on_top {
        attrs = attrs.with_window_level(WindowLevel::AlwaysOnTop);
    }
    if config.min_width.is_some() || config.min_height.is_some() {
        attrs = attrs.with_min_inner_size(LogicalSize::new(
            f64::from(config.min_width.unwrap_or(0)),
            f64::from(config.min_height.unwrap_or(0)),
        ));
    }
    if config.start_minimized || cfg!(feature = "a11y-accesskit") {
        attrs = attrs.with_visible(false);
    }
    attrs
}

pub(crate) fn map_winit_theme(theme: Theme) -> SystemColorScheme {
    match theme {
        Theme::Light => SystemColorScheme::Light,
        Theme::Dark => SystemColorScheme::Dark,
    }
}

#[cfg(test)]
mod tests;
