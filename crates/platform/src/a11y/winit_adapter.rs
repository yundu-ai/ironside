//! `winit` lifecycle adapter wrapping `accesskit_winit::Adapter`.

use ironside_core::a11y::AccessibilityTreeUpdate;
use winit::event::WindowEvent as WinitWindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::Window;

use super::convert::to_accesskit_update;

/// Normalized lifecycle and action events decoded from `accesskit_winit::Event`.
#[derive(Debug, Clone, PartialEq)]
pub enum AccessKitAdapterEvent {
    /// Assistive technology requested the initial full accessibility tree.
    Activated,
    /// Assistive technology detached; incremental pushes can pause and baseline should reset.
    Deactivated,
    /// Assistive technology requested an action on a node in the window tree.
    Action(accesskit::ActionRequest),
}

/// Lifecycle wrapper over [`accesskit_winit::Adapter`].
///
/// Callers must create the `winit::window::Window` with `.with_visible(false)`, construct this
/// adapter via [`Self::new`], and only then call `window.set_visible(true)`.
pub struct WinitAccessKitAdapter {
    inner: accesskit_winit::Adapter,
    active: bool,
}

impl WinitAccessKitAdapter {
    /// Mounts AccessKit onto an initially hidden `winit` window using `proxy` for event delivery.
    pub fn new<T>(event_loop: &ActiveEventLoop, window: &Window, proxy: EventLoopProxy<T>) -> Self
    where
        T: From<accesskit_winit::Event> + Send + 'static,
    {
        let inner = accesskit_winit::Adapter::with_event_loop_proxy(event_loop, window, proxy);
        Self {
            inner,
            active: false,
        }
    }

    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// Forwards a `winit::event::WindowEvent` to AccessKit; must run before application handling.
    pub fn process_window_event(&mut self, window: &Window, event: &WinitWindowEvent) {
        self.inner.process_event(window, event);
    }

    /// Handles an [`accesskit_winit::Event`] delivered through the event-loop proxy.
    pub fn handle_accesskit_event(
        &mut self,
        event: accesskit_winit::Event,
    ) -> AccessKitAdapterEvent {
        match event.window_event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                self.active = true;
                AccessKitAdapterEvent::Activated
            }
            accesskit_winit::WindowEvent::AccessibilityDeactivated => {
                self.active = false;
                AccessKitAdapterEvent::Deactivated
            }
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                AccessKitAdapterEvent::Action(request)
            }
        }
    }

    /// Pushes a precomputed update only while an assistive technology client is active.
    pub fn push_update(&mut self, update: &AccessibilityTreeUpdate) {
        if !self.active || update.is_empty() {
            return;
        }
        let scale = update.scale_factor;
        self.inner
            .update_if_active(|| to_accesskit_update(update, scale));
    }

    /// Lazily computes and pushes an update only when AccessKit is active and changes exist.
    pub fn update_if_active<F>(&mut self, build_update: F)
    where
        F: FnOnce() -> Option<AccessibilityTreeUpdate>,
    {
        if !self.active {
            return;
        }
        if let Some(update) = build_update() {
            if !update.is_empty() {
                let scale = update.scale_factor;
                self.inner
                    .update_if_active(|| to_accesskit_update(&update, scale));
            }
        }
    }
}
