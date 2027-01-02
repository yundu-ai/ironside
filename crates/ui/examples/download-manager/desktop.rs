//! Desktop host: tray icon, `rfd` folder picker, `arboard` clipboard, close-to-tray, file drops.

use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ironside_core::component::{Clipboard, ClipboardText};
use ironside_platform::{WindowConfig, WindowController};
use ironside_ui::desktop_host::{CloseAction, DesktopEventProxy, HostExtensionHooks, WinitHost};

use crate::state::AppState;

#[derive(Debug, Clone)]
pub enum Command {
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    ShowFromTray,
    PickFolder,
    Tick,
}

struct ArboardClipboard(Mutex<Option<arboard::Clipboard>>);

impl Clipboard for ArboardClipboard {
    fn read_text(&self) -> ClipboardText {
        let text = self
            .0
            .lock()
            .ok()
            .and_then(|mut g| g.as_mut().and_then(|c| c.get_text().ok()));
        ClipboardText::Ready(text)
    }

    fn write_text(&self, text: &str) {
        if let Ok(mut g) = self.0.lock()
            && let Some(c) = g.as_mut()
        {
            let _ = c.set_text(text.to_string());
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn init_tray(proxy: DesktopEventProxy<Command>) -> Option<tray_icon::TrayIcon> {
    use muda::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, TrayIconBuilder, TrayIconEvent};

    let show = MenuItem::new("显示窗口", true, None);
    let show_id = show.id().clone();
    let menu = Menu::new();
    let _ = menu.append(&show);
    let p = proxy.clone();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        if e.id() == &show_id {
            let _ = p.send_custom(Command::ShowFromTray);
        }
    }));
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if matches!(e, TrayIconEvent::DoubleClick { .. }) {
            let _ = proxy.send_custom(Command::ShowFromTray);
        }
    }));
    let icon = Icon::from_rgba([59u8, 130, 246, 255].repeat(16 * 16), 16, 16).ok()?;
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Ironside Download Manager")
        .with_icon(icon)
        .build()
        .ok()
}

pub fn run() -> ExitCode {
    let clipboard: Arc<dyn Clipboard> =
        Arc::new(ArboardClipboard(Mutex::new(arboard::Clipboard::new().ok())));
    let state = AppState::new(Some(clipboard));
    let root = crate::new_root(&state, 16.0);

    let state_cmd = std::rc::Rc::clone(&state);
    let state_ready = std::rc::Rc::clone(&state);
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    let tray_holder: std::rc::Rc<std::cell::RefCell<Option<tray_icon::TrayIcon>>> =
        Default::default();

    let hooks = HostExtensionHooks {
        on_window_ready: Some(Box::new(
            move |_controller, proxy: DesktopEventProxy<Command>| {
                let picker = proxy.clone();
                *state_ready.pick_folder.borrow_mut() = Some(std::rc::Rc::new(move || {
                    let _ = picker.send_custom(Command::PickFolder);
                }));
                let ticker = proxy.clone();
                std::thread::spawn(move || {
                    while ticker.send_custom(Command::Tick).is_ok() {
                        std::thread::sleep(Duration::from_secs(1));
                    }
                });
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                {
                    *tray_holder.borrow_mut() = init_tray(proxy.clone());
                }
            },
        )),
        on_custom_event: Some(Box::new(move |cmd, controller, app| {
            match cmd {
                Command::Tick => state_cmd.tick(),
                Command::ShowFromTray => {
                    let _ = controller.show();
                    let _ = controller.focus();
                    state_cmd.status.set("已从托盘恢复".to_string());
                }
                Command::PickFolder => {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title("选择保存目录")
                        .pick_folder()
                    {
                        let text = dir.display().to_string();
                        state_cmd
                            .save_dir
                            .set(ironside_core::text::TextEditor::with_text(text));
                    }
                }
            }
            app.flush_external_updates()
        })),
        on_close_requested: Some(Box::new(|_controller| CloseAction::Hide)),
        ..HostExtensionHooks::default()
    };

    let config = WindowConfig::new("Ironside Download Manager", 980, 720);
    match WinitHost::run_with_extensions(config, root, None, hooks) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("desktop host error: {err}");
            ExitCode::FAILURE
        }
    }
}
