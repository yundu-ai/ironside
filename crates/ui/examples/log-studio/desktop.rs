//! Multi-window desktop GPU host for `log-studio`: 1 Hz Live Tail watcher, drag-and-drop file
//! loading, `rfd` open/save dialogs, `arboard` clipboard, and independent incident report window.

#[cfg(not(target_arch = "wasm32"))]
mod inner {
    use std::cell::RefCell;
    use std::fs;
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use ironside_core::component::{Clipboard, ClipboardText};
    use ironside_kernel::KernelHandle;
    use ironside_platform::{WindowConfig, WindowHandle};
    use ironside_ui::desktop_host::{
        CloseAction, DesktopEventProxy, HostExtensionHooks, WinitHost,
    };
    use ironside_widget::ThemeMode;

    use crate::parser::{ParsedEntry, TailCursor};
    use crate::state::{StudioHostCallbacks, StudioState};
    use crate::theme::install_studio_theme;
    use crate::view::{IncidentReportWindow, StudioRoot};

    #[derive(Debug)]
    enum HostEvent {
        PickFile,
        TailTick,
        SaveReport(String),
        OpenReportWindow,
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

    pub fn run(
        path: PathBuf,
        entries: Vec<ParsedEntry>,
        cursor: TailCursor,
        handle: KernelHandle,
    ) -> ExitCode {
        install_studio_theme(ThemeMode::Dark);
        let clipboard: Arc<dyn Clipboard> =
            Arc::new(ArboardClipboard(Mutex::new(arboard::Clipboard::new().ok())));
        let state = StudioState::new(path, entries, cursor, handle, Some(clipboard));

        let report_win: Rc<RefCell<Option<WindowHandle>>> = Rc::default();
        let st_ready = Rc::clone(&state);
        let st_ev = Rc::clone(&state);
        let win_ev = Rc::clone(&report_win);
        let win_closed = Rc::clone(&report_win);

        let hooks = HostExtensionHooks {
            on_window_ready: Some(Box::new(
                move |_ctrl, proxy: DesktopEventProxy<HostEvent>| {
                    let p_pick = proxy.clone();
                    let p_save = proxy.clone();
                    let p_win = proxy.clone();
                    *st_ready.host.borrow_mut() = StudioHostCallbacks {
                        pick_file: Some(Rc::new(move || {
                            let _ = p_pick.send_custom(HostEvent::PickFile);
                        })),
                        save_report: Some(Rc::new(move |md| {
                            let _ = p_save.send_custom(HostEvent::SaveReport(md));
                        })),
                        open_report_window: Some(Rc::new(move || {
                            let _ = p_win.send_custom(HostEvent::OpenReportWindow);
                        })),
                    };

                    let ticker = proxy.clone();
                    std::thread::spawn(move || {
                        while ticker.send_custom(HostEvent::TailTick).is_ok() {
                            std::thread::sleep(Duration::from_secs(1));
                        }
                    });
                },
            )),
            on_multi_window_event: Some(Box::new(move |ev, host| match ev {
                HostEvent::PickFile => {
                    if let Some(p) = rfd::FileDialog::new()
                        .set_title("选择要分析的日志或 Action Log NDJSON 文件")
                        .add_filter("Log / NDJSON", &["log", "txt", "json", "jsonl", "ndjson"])
                        .pick_file()
                    {
                        st_ev.load_file(p);
                    }
                }
                HostEvent::TailTick => {
                    if st_ev.live_tail.get() {
                        let _ = st_ev.poll_tail_delta();
                    }
                }
                HostEvent::SaveReport(md) => {
                    if let Some(p) = rfd::FileDialog::new()
                        .set_title("保存 Log Studio 故障复盘报告")
                        .set_file_name("log-studio-postmortem.md")
                        .save_file()
                    {
                        match fs::write(&p, md) {
                            Ok(()) => st_ev.status.set(format!("已导出报告：{}", p.display())),
                            Err(err) => st_ev.status.set(format!("导出失败：{err}")),
                        }
                    }
                }
                HostEvent::OpenReportWindow => {
                    if let Some(existing) = *win_ev.borrow()
                        && host.focus_window(existing).is_ok()
                    {
                        return;
                    }
                    let cfg = WindowConfig::new("Log Studio · 独立复盘报告", 740, 540)
                        .with_min_size(500, 360);
                    if let Ok(h) = host.open_window(
                        cfg,
                        IncidentReportWindow {
                            state: Rc::clone(&st_ev),
                        },
                    ) {
                        *win_ev.borrow_mut() = Some(h);
                    }
                }
            })),
            on_window_close_requested: Some(Box::new(|_h, _c| CloseAction::Close)),
            on_window_closed: Some(Box::new(move |handle| {
                if *win_closed.borrow() == Some(handle) {
                    *win_closed.borrow_mut() = None;
                }
            })),
            ..HostExtensionHooks::default()
        };

        let root_view = StudioRoot {
            state,
            table_height: 620.0,
        };
        let cfg = WindowConfig::new("Ironside Log Studio", 1360, 820).with_min_size(980, 620);
        match WinitHost::run_with_extensions(cfg, root_view, None, hooks) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("log-studio desktop host error: {err}");
                ExitCode::FAILURE
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use inner::run;

#[cfg(target_arch = "wasm32")]
pub fn run(
    _path: std::path::PathBuf,
    _entries: Vec<crate::parser::ParsedEntry>,
    _cursor: crate::parser::TailCursor,
    _handle: ironside_kernel::KernelHandle,
) -> std::process::ExitCode {
    std::process::ExitCode::SUCCESS
}
