//! Multi-window desktop GPU host for `task-runner`: real concurrent subprocess streaming,
//! taskbar progress sync, detached job log windows, frameless always-on-top progress HUD,
//! and native recipe JSON dialogs.

#[cfg(not(target_arch = "wasm32"))]
mod inner {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::fs;
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};

    use ironside_core::component::{Clipboard, ClipboardText};
    use ironside_kernel::KernelHandle;
    use ironside_platform::{TaskbarProgressState, WindowConfig, WindowController, WindowHandle};
    use ironside_ui::desktop_host::{
        CloseAction, DesktopEventProxy, HostExtensionHooks, WinitHost,
    };
    use ironside_widget::ThemeMode;

    use crate::recipe::{JobSpec, PipelineRecipe};
    use crate::runner::{JobCoordinator, RunnerEvent};
    use crate::state::{HostBridge, RunnerState};
    use crate::theme::install_runner_theme;
    use crate::view::{DetachedLogWindow, FloatingHudWindow, RunnerRoot};

    #[derive(Debug)]
    enum HostEvent {
        Runner(RunnerEvent),
        PickWorkspace,
        ImportRecipe,
        ExportRecipe(String),
        OpenLogWindow(String),
        OpenHudWindow,
        DragHudWindow,
        CloseHudWindow,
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
        workspace: PathBuf,
        jobs: Vec<JobSpec>,
        max_concurrency: usize,
        handle: KernelHandle,
    ) -> ExitCode {
        install_runner_theme(ThemeMode::Dark);
        let clipboard: Arc<dyn Clipboard> =
            Arc::new(ArboardClipboard(Mutex::new(arboard::Clipboard::new().ok())));
        let state = RunnerState::new(workspace, jobs, max_concurrency, handle, Some(clipboard));

        let hud_handle: Rc<RefCell<Option<WindowHandle>>> = Rc::default();
        let log_handles: Rc<RefCell<HashMap<String, WindowHandle>>> = Rc::default();

        let st_ready = Rc::clone(&state);
        let st_events = Rc::clone(&state);
        let hud_ev = Rc::clone(&hud_handle);
        let hud_closed = Rc::clone(&hud_handle);
        let logs_ev = Rc::clone(&log_handles);
        let logs_closed = Rc::clone(&log_handles);

        let hooks = HostExtensionHooks {
            on_window_ready: Some(Box::new(
                move |_ctrl, proxy: DesktopEventProxy<HostEvent>| {
                    let p_ev = proxy.clone();
                    let coordinator = JobCoordinator::new(max_concurrency, move |ev| {
                        let _ = p_ev.send_custom(HostEvent::Runner(ev));
                    });

                    let p_pick = proxy.clone();
                    let p_imp = proxy.clone();
                    let p_exp = proxy.clone();
                    let p_log = proxy.clone();
                    let p_hud = proxy.clone();
                    let p_drag = proxy.clone();
                    let p_close = proxy.clone();

                    *st_ready.bridge.borrow_mut() = HostBridge {
                        coordinator: Some(coordinator),
                        pick_workspace: Some(Rc::new(move || {
                            let _ = p_pick.send_custom(HostEvent::PickWorkspace);
                        })),
                        import_recipe: Some(Rc::new(move || {
                            let _ = p_imp.send_custom(HostEvent::ImportRecipe);
                        })),
                        export_recipe: Some(Rc::new(move |json| {
                            let _ = p_exp.send_custom(HostEvent::ExportRecipe(json));
                        })),
                        open_log_window: Some(Rc::new(move |job_id| {
                            let _ = p_log.send_custom(HostEvent::OpenLogWindow(job_id));
                        })),
                        open_hud_window: Some(Rc::new(move || {
                            let _ = p_hud.send_custom(HostEvent::OpenHudWindow);
                        })),
                        drag_hud_window: Some(Rc::new(move || {
                            let _ = p_drag.send_custom(HostEvent::DragHudWindow);
                        })),
                        close_hud_window: Some(Rc::new(move || {
                            let _ = p_close.send_custom(HostEvent::CloseHudWindow);
                        })),
                    };
                },
            )),
            on_multi_window_event: Some(Box::new(move |ev, host| match ev {
                HostEvent::Runner(runner_ev) => {
                    st_events.apply_runner_event(runner_ev);
                    if let Some(primary) = host.primary_handle()
                        && let Some(ctrl) = host.controller(primary)
                    {
                        let (ok, running, queued, failed, idle) = st_events.queue_counts();
                        let total = ok + running + queued + failed + idle;
                        let progress = if running + queued == 0 {
                            TaskbarProgressState::None
                        } else if total > 0 {
                            TaskbarProgressState::Normal((ok + failed) as f32 / total as f32)
                        } else {
                            TaskbarProgressState::Indeterminate
                        };
                        let _ = ctrl.set_taskbar_progress(progress);
                    }
                }
                HostEvent::PickWorkspace => {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title("选择工程目录并自动探测任务")
                        .pick_folder()
                    {
                        st_events.rediscover_jobs(dir);
                    }
                }
                HostEvent::ImportRecipe => {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("导入 Task Runner 配方 JSON")
                        .add_filter("JSON Recipe", &["json"])
                        .pick_file()
                    {
                        match fs::read_to_string(&path)
                            .map_err(|e| e.to_string())
                            .and_then(|raw| PipelineRecipe::from_json(&raw))
                        {
                            Ok(recipe) => st_events.apply_recipe(recipe),
                            Err(err) => st_events.status.set(format!("配方导入失败：{err}")),
                        }
                    }
                }
                HostEvent::ExportRecipe(json) => {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("导出 Task Runner 配方 JSON")
                        .set_file_name("task-runner-recipe.json")
                        .save_file()
                    {
                        match fs::write(&path, json) {
                            Ok(()) => st_events
                                .status
                                .set(format!("已导出配方：{}", path.display())),
                            Err(err) => st_events.status.set(format!("导出失败：{err}")),
                        }
                    }
                }
                HostEvent::OpenLogWindow(job_id) => {
                    if let Some(&existing) = logs_ev.borrow().get(&job_id)
                        && host.focus_window(existing).is_ok()
                    {
                        return;
                    }
                    let cfg = WindowConfig::new(format!("Task Runner 日志 · {job_id}"), 740, 480)
                        .with_min_size(480, 320);
                    if let Ok(h) = host.open_window(
                        cfg,
                        DetachedLogWindow {
                            state: Rc::clone(&st_events),
                            job_id: job_id.clone(),
                        },
                    ) {
                        logs_ev.borrow_mut().insert(job_id, h);
                    }
                }
                HostEvent::OpenHudWindow => {
                    if let Some(existing) = *hud_ev.borrow()
                        && host.focus_window(existing).is_ok()
                    {
                        return;
                    }
                    let cfg = WindowConfig::new("Task Runner HUD", 270, 170)
                        .with_min_size(240, 150)
                        .with_resizable(false)
                        .with_decorations(false)
                        .with_always_on_top(true);
                    if let Ok(h) = host.open_window(
                        cfg,
                        FloatingHudWindow {
                            state: Rc::clone(&st_events),
                        },
                    ) {
                        *hud_ev.borrow_mut() = Some(h);
                    }
                }
                HostEvent::DragHudWindow => {
                    if let Some(h) = *hud_ev.borrow()
                        && let Some(ctrl) = host.controller(h)
                    {
                        let _ = ctrl.drag_window();
                    }
                }
                HostEvent::CloseHudWindow => {
                    if let Some(h) = hud_ev.borrow_mut().take() {
                        host.close_window(h);
                    }
                }
            })),
            on_window_close_requested: Some(Box::new(|_handle, _ctrl| CloseAction::Close)),
            on_window_closed: Some(Box::new(move |handle| {
                if *hud_closed.borrow() == Some(handle) {
                    *hud_closed.borrow_mut() = None;
                }
                logs_closed.borrow_mut().retain(|_, h| *h != handle);
            })),
            ..HostExtensionHooks::default()
        };

        let root_view = RunnerRoot {
            state: Rc::clone(&state),
            table_height: 600.0,
        };
        let cfg = WindowConfig::new("Ironside Task Runner", 1360, 800).with_min_size(1000, 620);
        let result = WinitHost::run_with_extensions(cfg, root_view, None, hooks);
        state.cancel_all();
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("task-runner desktop host error: {err}");
                ExitCode::FAILURE
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use inner::run;

#[cfg(target_arch = "wasm32")]
pub fn run(
    _workspace: std::path::PathBuf,
    _jobs: Vec<crate::recipe::JobSpec>,
    _max_concurrency: usize,
    _handle: ironside_kernel::KernelHandle,
) -> std::process::ExitCode {
    std::process::ExitCode::SUCCESS
}
