//! Desktop host integration example demonstrating `tray-icon`, `muda` native menus, `rfd` folder
//! picker, and `arboard` [`Clipboard`] implementation (issue 29).
//!
//! Desktop-only example: skipped on `wasm32` targets.

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use std::sync::{Arc, Mutex};

    use ironside_core::component::{BuildContext, Clipboard, ClipboardText, Component, WidgetNode};
    use ironside_core::style::{Color, FlexDirection, FlexLayout, LayoutMode, Style};
    use ironside_core::text::TextEditor;
    use ironside_platform::{WindowConfig, WindowController};
    use ironside_reactivity::Signal;
    use ironside_ui::desktop_host::{DesktopEventProxy, HostExtensionHooks, WinitHost};
    use ironside_widget::{Button, TextInput, TextInputMode};

    /// `arboard`-backed implementation of Ironside's [`Clipboard`] trait.
    pub struct ArboardClipboard {
        inner: Mutex<Option<arboard::Clipboard>>,
    }

    impl ArboardClipboard {
        pub fn new() -> Self {
            Self {
                inner: Mutex::new(arboard::Clipboard::new().ok()),
            }
        }
    }

    impl Clipboard for ArboardClipboard {
        fn read_text(&self) -> ClipboardText {
            let text = self
                .inner
                .lock()
                .ok()
                .and_then(|mut guard| guard.as_mut().and_then(|cb| cb.get_text().ok()));
            ClipboardText::Ready(text)
        }

        fn write_text(&self, text: &str) {
            if let Ok(mut guard) = self.inner.lock()
                && let Some(cb) = guard.as_mut()
            {
                let _ = cb.set_text(text.to_string());
            }
        }
    }

    #[derive(Debug, Clone)]
    enum AppCommand {
        HideToTray,
        ShowFromTray,
        PickFolder,
        NativeMenuPing(&'static str),
    }

    struct DesktopIntegrationApp {
        folder_editor: Signal<TextEditor>,
        status: Signal<String>,
        proxy_slot: Arc<Mutex<Option<DesktopEventProxy<AppCommand>>>>,
        clipboard: Arc<ArboardClipboard>,
    }

    impl Component for DesktopIntegrationApp {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let proxy_pick = Arc::clone(&self.proxy_slot);
            let proxy_hide = Arc::clone(&self.proxy_slot);
            let proxy_show = Arc::clone(&self.proxy_slot);
            let proxy_menu = Arc::clone(&self.proxy_slot);
            WidgetNode::container(vec![
                WidgetNode::text(format!("Status: {}", self.status.get())).with_style(Style {
                    color: Some(Color::white()),
                    ..Style::empty()
                }),
                WidgetNode::component(
                    TextInput::new(self.folder_editor.clone())
                        .mode(TextInputMode::SingleLine)
                        .clipboard(self.clipboard.clone())
                        .width(340.0),
                ),
                WidgetNode::component(Button::new("Pick Output Folder (rfd)").on_click(
                    move || {
                        if let Ok(guard) = proxy_pick.lock()
                            && let Some(proxy) = guard.as_ref()
                        {
                            let _ = proxy.send_custom(AppCommand::PickFolder);
                        }
                    },
                )),
                WidgetNode::component(Button::new("Hide Window to Tray").on_click(move || {
                    if let Ok(guard) = proxy_hide.lock()
                        && let Some(proxy) = guard.as_ref()
                    {
                        let _ = proxy.send_custom(AppCommand::HideToTray);
                    }
                })),
                WidgetNode::component(Button::new("Show Window").on_click(move || {
                    if let Ok(guard) = proxy_show.lock()
                        && let Some(proxy) = guard.as_ref()
                    {
                        let _ = proxy.send_custom(AppCommand::ShowFromTray);
                    }
                })),
                WidgetNode::component(Button::new("Trigger Menu Action").on_click(move || {
                    if let Ok(guard) = proxy_menu.lock()
                        && let Some(proxy) = guard.as_ref()
                    {
                        let _ = proxy.send_custom(AppCommand::NativeMenuPing("button-triggered"));
                    }
                })),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    gap: 10.0,
                    ..FlexLayout::default()
                })),
                background_color: Some(Color::rgb(15, 23, 42)),
                ..Style::default()
            })
        }
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn init_tray_and_menu(proxy: DesktopEventProxy<AppCommand>) -> Option<tray_icon::TrayIcon> {
        use muda::{Menu, MenuEvent, MenuItem};
        use tray_icon::{Icon, TrayIconBuilder, TrayIconEvent};

        let show_item = MenuItem::new("Show Window", true, None);
        let ping_item = MenuItem::new("Run Menu Action", true, None);
        let show_id = show_item.id().clone();
        let ping_id = ping_item.id().clone();

        let tray_menu = Menu::new();
        let _ = tray_menu.append(&show_item);
        let _ = tray_menu.append(&ping_item);

        let proxy_menu = proxy.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if event.id() == &show_id {
                let _ = proxy_menu.send_custom(AppCommand::ShowFromTray);
            } else if event.id() == &ping_id {
                let _ = proxy_menu.send_custom(AppCommand::NativeMenuPing("menu-triggered"));
            }
        }));

        let proxy_tray = proxy;
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if matches!(event, TrayIconEvent::Click { .. }) {
                let _ = proxy_tray.send_custom(AppCommand::ShowFromTray);
            }
        }));

        let rgba = [59u8, 130, 246, 255].repeat(16 * 16);
        let icon = Icon::from_rgba(rgba, 16, 16).ok()?;
        TrayIconBuilder::new()
            .with_menu(Box::new(tray_menu))
            .with_tooltip("Ironside Desktop Integrations")
            .with_icon(icon)
            .build()
            .ok()
    }

    pub fn run() {
        let folder_editor = Signal::new(TextEditor::with_text("/tmp/downloads"));
        let status = Signal::new("Ready (arboard + rfd + tray-icon + muda)".to_string());
        let proxy_slot: Arc<Mutex<Option<DesktopEventProxy<AppCommand>>>> =
            Arc::new(Mutex::new(None));
        let clipboard = Arc::new(ArboardClipboard::new());

        let proxy_ready = Arc::clone(&proxy_slot);
        let folder_for_cmd = folder_editor.clone();
        let status_for_cmd = status.clone();
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let mut _tray_holder: Option<tray_icon::TrayIcon> = None;

        let hooks = HostExtensionHooks {
            on_window_ready: Some(Box::new(move |_controller, proxy| {
                if let Ok(mut slot) = proxy_ready.lock() {
                    *slot = Some(proxy.clone());
                }
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                {
                    _tray_holder = init_tray_and_menu(proxy);
                }
            })),
            on_custom_event: Some(Box::new(move |cmd, controller, app| match cmd {
                AppCommand::HideToTray => {
                    let _ = controller.hide();
                    status_for_cmd.set("Hidden to system tray".to_string());
                    app.flush_external_updates()
                }
                AppCommand::ShowFromTray => {
                    let _ = controller.show();
                    let _ = controller.focus();
                    status_for_cmd.set("Restored from tray".to_string());
                    app.flush_external_updates()
                }
                AppCommand::PickFolder => {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title("Choose Download Directory")
                        .pick_folder()
                    {
                        let path_str = dir.display().to_string();
                        folder_for_cmd.set(TextEditor::with_text(path_str.clone()));
                        status_for_cmd.set(format!("Selected: {path_str}"));
                    }
                    app.flush_external_updates()
                }
                AppCommand::NativeMenuPing(tag) => {
                    let _ = controller.set_title(&format!("Ironside — {tag}"));
                    status_for_cmd.set(format!("Native menu command: {tag}"));
                    app.flush_external_updates()
                }
            })),
        };

        let root = DesktopIntegrationApp {
            folder_editor,
            status,
            proxy_slot,
            clipboard,
        };
        let config = WindowConfig {
            title: "Ironside Desktop Integrations".to_string(),
            width: 480,
            height: 260,
            resizable: true,
        };
        let _ = WinitHost::run_with_extensions(config, root, None, hooks);
    }
}

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    desktop::run();
}
