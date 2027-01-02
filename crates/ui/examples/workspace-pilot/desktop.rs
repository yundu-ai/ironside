//! Multi-window desktop GPU host for `workspace-pilot`: background filesystem scans and search,
//! native `rfd` dialogs, `arboard` clipboard, live `KernelHandle` event wakeup, and independent
//! child audit-report window.

#[cfg(not(target_arch = "wasm32"))]
mod inner {
    use std::cell::RefCell;
    use std::fs;
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};

    use ironside_core::component::{Clipboard, ClipboardText};
    use ironside_core::geometry::Size;
    use ironside_core::scene::DrawCall;
    use ironside_kernel::KernelHandle;
    use ironside_platform::{WindowConfig, WindowHandle};
    use ironside_ui::desktop_host::{
        CloseAction, DesktopApp, DesktopEventProxy, HostExtensionHooks, WinitHost,
    };
    use ironside_ui::is_headless_environment;
    use ironside_widget::ThemeMode;

    use crate::scanner::{FileEntry, ScanSnapshot, SearchMatch, scan_workspace, search_workspace};
    use crate::state::{HostCallbacks, PilotState};
    use crate::theme::install_pilot_theme;
    use crate::view::{PilotRoot, ReportChildWindow};

    #[derive(Debug)]
    enum HostEvent {
        PickFolder,
        ScanDone {
            root: PathBuf,
            snapshot: ScanSnapshot,
        },
        SearchDone {
            query: String,
            hits: Vec<SearchMatch>,
        },
        SaveReport(String),
        OpenReportWindow,
        KernelUpdated,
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
        root: PathBuf,
        snapshot: ScanSnapshot,
        max_lines: usize,
        handle: KernelHandle,
    ) -> ExitCode {
        install_pilot_theme(ThemeMode::Dark);
        let clipboard: Arc<dyn Clipboard> =
            Arc::new(ArboardClipboard(Mutex::new(arboard::Clipboard::new().ok())));
        let state = PilotState::new(root, snapshot, max_lines, handle.clone(), Some(clipboard));

        let report_window: Rc<RefCell<Option<WindowHandle>>> = Rc::default();
        let primary_slot: Rc<RefCell<Option<WindowHandle>>> = Rc::default();
        let kernel_sub: Rc<RefCell<Option<ironside_kernel::KernelSubscription>>> = Rc::default();

        let st_ready = Rc::clone(&state);
        let st_events = Rc::clone(&state);
        let win_events = Rc::clone(&report_window);
        let win_closed = Rc::clone(&report_window);
        let primary_events = Rc::clone(&primary_slot);
        let primary_close = Rc::clone(&primary_slot);
        let sub_ready = Rc::clone(&kernel_sub);
        let handle_ready = handle.clone();

        let hooks = HostExtensionHooks {
            on_window_ready: Some(Box::new(
                move |_ctrl, proxy: DesktopEventProxy<HostEvent>| {
                    let p_pick = proxy.clone();
                    let p_scan = proxy.clone();
                    let p_search = proxy.clone();
                    let p_save = proxy.clone();
                    let p_win = proxy.clone();

                    *st_ready.host.borrow_mut() = HostCallbacks {
                        pick_folder: Some(Rc::new(move || {
                            let _ = p_pick.send_custom(HostEvent::PickFolder);
                        })),
                        trigger_rescan: Some(Rc::new(move |dir: PathBuf, include_build: bool| {
                            let p = p_scan.clone();
                            std::thread::spawn(move || {
                                let snap = scan_workspace(&dir, include_build);
                                let _ = p.send_custom(HostEvent::ScanDone {
                                    root: dir,
                                    snapshot: snap,
                                });
                            });
                        })),
                        trigger_search: Some(Rc::new(
                            move |dir: PathBuf,
                                  files: Vec<FileEntry>,
                                  query: String,
                                  case_sensitive: bool,
                                  lang: String| {
                                let p = p_search.clone();
                                std::thread::spawn(move || {
                                    let hits = search_workspace(
                                        &dir,
                                        &files,
                                        &query,
                                        case_sensitive,
                                        Some(&lang),
                                    );
                                    let _ = p.send_custom(HostEvent::SearchDone { query, hits });
                                });
                            },
                        )),
                        save_report: Some(Rc::new(move |md: String| {
                            let _ = p_save.send_custom(HostEvent::SaveReport(md));
                        })),
                        open_report_window: Some(Rc::new(move || {
                            let _ = p_win.send_custom(HostEvent::OpenReportWindow);
                        })),
                    };

                    let p_kernel = proxy.clone();
                    let sub = handle_ready.subscribe(move |_| {
                        let _ = p_kernel.send_custom(HostEvent::KernelUpdated);
                    });
                    *sub_ready.borrow_mut() = Some(sub);
                },
            )),
            on_multi_window_event: Some(Box::new(move |event, host| {
                if primary_events.borrow().is_none() {
                    *primary_events.borrow_mut() = host.primary_handle();
                }
                match event {
                    HostEvent::PickFolder => {
                        if let Some(dir) = rfd::FileDialog::new()
                            .set_title("选择要分析的代码库目录")
                            .pick_folder()
                        {
                            st_events.request_rescan(dir);
                        }
                    }
                    HostEvent::ScanDone { root, snapshot } => {
                        st_events.apply_snapshot(snapshot, root);
                    }
                    HostEvent::SearchDone { query, hits } => {
                        st_events.status.set(format!(
                            "全文检索「{}」完成：命中 {} 处",
                            query.trim(),
                            hits.len()
                        ));
                        st_events.search_results.set(hits);
                    }
                    HostEvent::SaveReport(md) => {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title("导出 Workspace Pilot 审计报告")
                            .set_file_name("workspace-pilot-audit.md")
                            .save_file()
                        {
                            match fs::write(&path, md) {
                                Ok(()) => st_events
                                    .status
                                    .set(format!("已导出报告：{}", path.display())),
                                Err(err) => st_events.status.set(format!("导出失败：{err}")),
                            }
                        }
                    }
                    HostEvent::OpenReportWindow => {
                        if let Some(existing) = *win_events.borrow()
                            && host.focus_window(existing).is_ok()
                        {
                            return;
                        }
                        let cfg = WindowConfig::new("Workspace Pilot · 独立审计报告", 760, 560)
                            .with_min_size(520, 380);
                        if let Ok(h) = host.open_window(
                            cfg,
                            ReportChildWindow {
                                state: Rc::clone(&st_events),
                            },
                        ) {
                            *win_events.borrow_mut() = Some(h);
                        }
                    }
                    HostEvent::KernelUpdated => {
                        st_events.refresh_kernel_views();
                    }
                }
            })),
            on_window_close_requested: Some(Box::new(move |handle, _ctrl| {
                let is_primary = primary_close
                    .borrow()
                    .map_or(handle == WindowHandle(1), |p| p == handle);
                let _ = is_primary;
                CloseAction::Close
            })),
            on_window_closed: Some(Box::new(move |handle| {
                if *win_closed.borrow() == Some(handle) {
                    *win_closed.borrow_mut() = None;
                }
            })),
            ..HostExtensionHooks::default()
        };

        let root_view = PilotRoot {
            state: Rc::clone(&state),
            table_height: 620.0,
        };
        if is_headless_environment() {
            let mut app = DesktopApp::new(root_view, Size::new(1320.0, 820.0), 1.0);
            match app.take_scene_if_needed() {
                Some(scene) => {
                    let rich_count = scene
                        .draw_calls
                        .iter()
                        .filter(|c| matches!(c, DrawCall::RichText { .. }))
                        .count();
                    let rev = handle.snapshot().wait().revision.value();
                    println!(
                        "Ironside Workspace Pilot (headless GPU smoke verified: {} draw calls, {} RichText calls, rev #{rev})",
                        scene.draw_calls.len(),
                        rich_count
                    );
                    return ExitCode::SUCCESS;
                }
                None => {
                    eprintln!("workspace-pilot headless verification error: empty scene");
                    return ExitCode::FAILURE;
                }
            }
        }
        let cfg = WindowConfig::new("Ironside Workspace Pilot", 1320, 820).with_min_size(980, 620);
        let result = WinitHost::run_with_extensions(cfg, root_view, None, hooks);
        drop(kernel_sub);
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("workspace-pilot desktop host error: {err}");
                ExitCode::FAILURE
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use inner::run;

#[cfg(target_arch = "wasm32")]
pub fn run(
    _root: std::path::PathBuf,
    _snapshot: crate::scanner::ScanSnapshot,
    _max_lines: usize,
    _handle: ironside_kernel::KernelHandle,
) -> std::process::ExitCode {
    std::process::ExitCode::SUCCESS
}
