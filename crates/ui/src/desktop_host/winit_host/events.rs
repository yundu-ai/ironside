//! Wake-event routing, close-policy resolution, native island sync, and Live Preview IPC pumping
//! for [`super::runner::WinitRunner`].

use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

use ironside_platform::WindowHandle;

use super::MultiWindowContext;
use super::runner::WinitRunner;
use crate::desktop_host::CloseAction;
use crate::desktop_host::extensions::DesktopWakeEvent;

/// Pure close-policy precedence resolver shared by `WinitRunner` and unit tests.
pub(super) fn resolve_close_action_policy<FW, FP>(
    handle: WindowHandle,
    is_primary: bool,
    on_window_close_requested: Option<FW>,
    on_primary_close_requested: Option<FP>,
) -> CloseAction
where
    FW: FnOnce(WindowHandle) -> CloseAction,
    FP: FnOnce() -> CloseAction,
{
    if let Some(hook) = on_window_close_requested {
        hook(handle)
    } else if is_primary {
        on_primary_close_requested.map_or(CloseAction::Close, |hook| hook())
    } else {
        CloseAction::Close
    }
}

impl<E: Send + 'static> WinitRunner<E> {
    #[cfg(feature = "debug")]
    pub(super) fn pump_preview_ipc(&mut self, event_loop: &ActiveEventLoop) {
        let Some(bridge) = self.preview_ipc.as_mut() else {
            return;
        };
        let Some(primary) = self.table.primary_handle() else {
            return;
        };
        let Some(win) = self.table.get_mut_by_handle(primary) else {
            return;
        };
        let kernel_rev = self.sync.as_ref().map_or(0, |s| s.revision().value());
        match bridge.pump(&mut win.app, kernel_rev) {
            Ok(outcome) => {
                if outcome.shutdown_requested {
                    self.preview_ipc = None;
                    self.table.close_all(event_loop);
                    return;
                }
                if outcome.app_mutated || win.app.needs_redraw() {
                    win.window.request_redraw();
                    win.sync_a11y_if_active();
                }
            }
            Err(_) => {
                self.preview_ipc = None;
            }
        }
    }

    pub(super) fn sync_window_native_islands(&mut self, window_id: WindowId) {
        let Some(win) = self.table.get_mut(window_id) else {
            return;
        };
        let dispatched_controls = win.sync_native_controls_auto();
        if let Some(hook) = self.native_island_sync.as_mut() {
            let _ = win.attach_native_islands();
            if let Some(islands) = win.native_islands.as_mut() {
                hook(win.handle, &mut win.app, islands);
            }
        }
        if dispatched_controls || win.app.flush_external_updates() || win.app.needs_redraw() {
            win.window.request_redraw();
            win.sync_a11y_if_active();
        }
    }

    pub(super) fn resolve_close_action(
        &mut self,
        window_id: WindowId,
    ) -> Option<(WindowHandle, CloseAction)> {
        let win = self.table.get(window_id)?;
        let handle = win.handle;
        let is_primary = win.is_primary;
        let controller = &win.controller;
        let action = resolve_close_action_policy(
            handle,
            is_primary,
            self.hooks
                .on_window_close_requested
                .as_mut()
                .map(|hook| move |h| hook(h, controller)),
            self.hooks
                .on_close_requested
                .as_mut()
                .map(|hook| move || hook(controller)),
        );
        Some((handle, action))
    }

    pub(super) fn route_user_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: DesktopWakeEvent<E>,
    ) {
        match event {
            DesktopWakeEvent::KernelChanged => {
                if let Some(sync) = self.sync.as_ref()
                    && sync.sync_if_dirty()
                {
                    self.table.flush_all();
                }
            }
            DesktopWakeEvent::UiTasksPending => {
                for win in self.table.values_mut() {
                    if win.app.drain_ui_tasks() || win.app.has_pending_bitmap_sync() {
                        win.window.request_redraw();
                        win.sync_a11y_if_active();
                    }
                }
                for id in self.table.window_ids() {
                    self.sync_window_native_islands(id);
                }
            }
            DesktopWakeEvent::WindowCommand(cmd) => {
                self.table
                    .apply_command(event_loop, cmd, self.hooks.on_window_closed.as_mut());
            }
            DesktopWakeEvent::MenuItemClicked(item_id) => {
                self.dispatch_primary_hook(|hooks, app| {
                    hooks
                        .on_menu_event
                        .as_mut()
                        .is_some_and(|h| h(item_id, app))
                });
            }
            DesktopWakeEvent::TrayIconClicked => {
                self.dispatch_primary_hook(|hooks, app| {
                    hooks.on_tray_event.as_mut().is_some_and(|h| h(app))
                });
            }
            DesktopWakeEvent::GlobalHotkeyTriggered(hotkey_id) => {
                self.dispatch_primary_hook(|hooks, app| {
                    hooks
                        .on_global_hotkey
                        .as_mut()
                        .is_some_and(|h| h(hotkey_id, app))
                });
            }
            DesktopWakeEvent::VisualPreferencesChanged(prefs) => {
                let _ = self.visual_prefs_watcher.apply_snapshot(prefs);
                self.dispatch_primary_hook(|hooks, app| {
                    let prev = app.reduced_motion();
                    app.set_reduced_motion(prefs.reduced_motion);
                    let hooked = hooks
                        .on_visual_preferences
                        .as_mut()
                        .is_some_and(|h| h(prefs, app));
                    hooked || prev != prefs.reduced_motion
                });
            }
            DesktopWakeEvent::Custom(custom) => {
                if let Some(mut hook) = self.hooks.on_multi_window_event.take() {
                    let mut ctx = MultiWindowContext {
                        event_loop,
                        table: &mut self.table,
                        proxy: &self.proxy,
                        shared_bitmaps: self.hooks.bitmap_registry.as_ref(),
                        on_window_closed: self.hooks.on_window_closed.as_mut(),
                        #[cfg(feature = "a11y-accesskit")]
                        a11y_proxy: &self.a11y_proxy,
                    };
                    hook(custom, &mut ctx);
                    ctx.flush_all();
                    self.hooks.on_multi_window_event = Some(hook);
                } else if let Some(hook) = self.hooks.on_custom_event.as_mut()
                    && let Some(primary) = self.table.primary_handle()
                    && let Some(win) = self.table.get_mut_by_handle(primary)
                    && (hook(custom, &win.controller, &mut win.app)
                        || win.app.has_pending_bitmap_sync())
                {
                    win.window.request_redraw();
                    win.sync_a11y_if_active();
                }
            }
            #[cfg(feature = "a11y-accesskit")]
            DesktopWakeEvent::AccessKit(ak_event) => {
                if let Some(win) = self.table.get_mut(ak_event.window_id) {
                    win.handle_accesskit_event(ak_event);
                }
                self.table.flush_all();
            }
        }
    }
}
