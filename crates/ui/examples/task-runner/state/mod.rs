//! Reactive UI-thread state for `task-runner`, driving the concurrent subprocess coordinator,
//! streaming log ring buffer, and lifecycle updates.

mod actions;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use ironside_core::agent::{ActionLogEntry, ActionRequest, Actor, ApprovalRecord};
use ironside_core::component::Clipboard;
use ironside_core::text::TextEditor;
use ironside_engine::runtime::MemoryClipboard;
use ironside_kernel::KernelHandle;
use ironside_reactivity::Signal;
use ironside_widget::{TableColumn, TableRowData, TableState};
use serde_json::json;

use crate::recipe::{JobSpec, discover_project_jobs};
use crate::runner::{JobCoordinator, JobRunState, JobStatus, LogLine, RunnerEvent};

const MAX_LOG_RING: usize = 3_000;

#[derive(Default)]
pub struct HostBridge {
    pub coordinator: Option<JobCoordinator>,
    pub pick_workspace: Option<Rc<dyn Fn()>>,
    pub import_recipe: Option<Rc<dyn Fn()>>,
    pub export_recipe: Option<Rc<dyn Fn(String)>>,
    pub open_log_window: Option<Rc<dyn Fn(String)>>,
    pub open_hud_window: Option<Rc<dyn Fn()>>,
    pub drag_hud_window: Option<Rc<dyn Fn()>>,
    pub close_hud_window: Option<Rc<dyn Fn()>>,
}

pub struct RunnerState {
    pub workspace: Signal<PathBuf>,
    pub jobs: Signal<Vec<JobSpec>>,
    pub run_states: Signal<HashMap<String, JobRunState>>,
    pub logs: Signal<Vec<LogLine>>,
    pub group_filter: Signal<String>,
    pub max_concurrency: Signal<f64>,
    pub skip_succeeded: Signal<bool>,
    pub table_state: Signal<TableState>,
    pub table_scroll: Signal<f32>,
    pub focused_job_id: Signal<Option<String>>,
    pub log_filter_text: Signal<TextEditor>,
    pub log_only_stderr: Signal<bool>,
    pub inspector_tab: Signal<String>,
    pub add_dialog_open: Signal<bool>,
    pub form_name: Signal<TextEditor>,
    pub form_program: Signal<TextEditor>,
    pub form_args: Signal<TextEditor>,
    pub form_group: Signal<String>,
    pub approvals: Signal<Vec<ApprovalRecord>>,
    pub action_log: Signal<Vec<ActionLogEntry>>,
    pub status: Signal<String>,
    pub clipboard: Arc<dyn Clipboard>,
    pub kernel: KernelHandle,
    pub bridge: RefCell<HostBridge>,
}

impl RunnerState {
    pub fn new(
        workspace: PathBuf,
        jobs: Vec<JobSpec>,
        max_concurrency: usize,
        kernel: KernelHandle,
        clipboard: Option<Arc<dyn Clipboard>>,
    ) -> Rc<Self> {
        let first = jobs.first().map(|j| j.id.clone());
        let columns = vec![
            TableColumn::new("name", "作业名称", 210.0).sortable(true),
            TableColumn::new("group", "分组", 70.0).sortable(true),
            TableColumn::new("cmd", "执行命令", 250.0).sortable(false),
            TableColumn::new("status", "状态", 80.0).sortable(true),
            TableColumn::new("duration", "耗时", 82.0).sortable(true),
            TableColumn::new("exit", "退出码", 68.0).sortable(true),
            TableColumn::new("lines", "日志行", 68.0).sortable(true),
        ];

        let state = Rc::new(Self {
            workspace: Signal::new(workspace),
            jobs: Signal::new(jobs),
            run_states: Signal::new(HashMap::new()),
            logs: Signal::new(Vec::new()),
            group_filter: Signal::new("all".to_string()),
            max_concurrency: Signal::new(max_concurrency.clamp(1, 8) as f64),
            skip_succeeded: Signal::new(true),
            table_state: Signal::new(TableState::new(columns)),
            table_scroll: Signal::new(0.0),
            focused_job_id: Signal::new(first),
            log_filter_text: Signal::new(TextEditor::new()),
            log_only_stderr: Signal::new(false),
            inspector_tab: Signal::new("logs".to_string()),
            add_dialog_open: Signal::new(false),
            form_name: Signal::new(TextEditor::new()),
            form_program: Signal::new(TextEditor::new()),
            form_args: Signal::new(TextEditor::new()),
            form_group: Signal::new("custom".to_string()),
            approvals: Signal::new(Vec::new()),
            action_log: Signal::new(Vec::new()),
            status: Signal::new("就绪 · 已自动发现当前工程可执行作业".to_string()),
            clipboard: clipboard.unwrap_or_else(|| Arc::new(MemoryClipboard::new())),
            kernel,
            bridge: RefCell::new(HostBridge::default()),
        });
        state.refresh_kernel();
        state
    }

    pub fn concurrency_usize(&self) -> usize {
        self.max_concurrency.get().round().clamp(1.0, 8.0) as usize
    }

    pub fn sync_concurrency(&self) {
        let n = self.concurrency_usize();
        if let Some(coord) = self.bridge.borrow().coordinator.as_ref() {
            coord.set_max_concurrency(n);
        }
        let _ = self
            .kernel
            .dispatch(ActionRequest::new(
                Actor::human("desktop-user"),
                "runner.set_concurrency",
                json!({ "max_concurrency": n, "skip_succeeded": self.skip_succeeded.get() }),
            ))
            .wait();
        self.refresh_kernel();
    }

    pub fn rediscover_jobs(&self, dir: PathBuf) {
        let discovered = discover_project_jobs(&dir);
        self.workspace.set(dir.clone());
        self.focused_job_id
            .set(discovered.first().map(|j| j.id.clone()));
        self.status.set(format!(
            "在 {} 发现 {} 个可执行任务",
            dir.display(),
            discovered.len()
        ));
        self.jobs.set(discovered);
    }

    pub fn filtered_jobs(&self) -> Vec<JobSpec> {
        let filter = self.group_filter.get();
        self.jobs
            .get()
            .into_iter()
            .filter(|j| filter == "all" || j.group.as_str() == filter)
            .collect()
    }

    pub fn table_rows(&self) -> Vec<TableRowData> {
        let states = self.run_states.get();
        self.filtered_jobs()
            .iter()
            .map(|job| {
                let rs = states.get(&job.id).cloned().unwrap_or_default();
                let dur = if rs.duration_ms == 0 {
                    "-".to_string()
                } else {
                    format!("{:.2}s", rs.duration_ms as f64 / 1000.0)
                };
                let exit = rs
                    .exit_code
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "-".to_string());
                TableRowData::new(
                    job.id.clone(),
                    vec![
                        job.name.clone(),
                        job.group.label().to_string(),
                        job.command_line(),
                        rs.effective_status().label().to_string(),
                        dur,
                        exit,
                        rs.log_lines.to_string(),
                    ],
                )
            })
            .collect()
    }

    pub fn run_jobs(&self, ids: &[String], respect_skip: bool) {
        let skip = respect_skip && self.skip_succeeded.get();
        let states = self.run_states.get();
        let all_jobs = self.jobs.get();
        let mut to_enqueue = Vec::new();
        let mut skipped_count = 0usize;

        for id in ids {
            let Some(spec) = all_jobs.iter().find(|j| &j.id == id).cloned() else {
                continue;
            };
            if skip
                && states
                    .get(id)
                    .is_some_and(|s| s.effective_status() == JobStatus::Succeeded)
            {
                self.apply_runner_event(RunnerEvent::JobSkipped {
                    job_id: spec.id,
                    reason: "已完成（已跳过）".to_string(),
                });
                skipped_count += 1;
                continue;
            }
            to_enqueue.push(spec);
        }

        if let Some(first) = to_enqueue.first() {
            self.focused_job_id.set(Some(first.id.clone()));
        }
        let queued = to_enqueue.len();
        if let Some(coord) = self.bridge.borrow().coordinator.clone() {
            coord.set_max_concurrency(self.concurrency_usize());
            coord.enqueue(to_enqueue);
        } else {
            for spec in to_enqueue {
                self.apply_runner_event(RunnerEvent::JobQueued { job_id: spec.id });
            }
        }
        self.status.set(format!(
            "已入队 {queued} 个作业（并发上限 {}，跳过 {skipped_count} 个已完成项）",
            self.concurrency_usize()
        ));
    }

    pub fn run_all_visible(&self, only_pending_or_failed: bool) {
        let states = self.run_states.get();
        let ids: Vec<String> = self
            .filtered_jobs()
            .into_iter()
            .filter(|j| {
                if !only_pending_or_failed {
                    return true;
                }
                !matches!(
                    states.get(&j.id).map(JobRunState::effective_status),
                    Some(JobStatus::Succeeded)
                )
            })
            .map(|j| j.id)
            .collect();
        self.run_jobs(&ids, only_pending_or_failed);
    }

    pub fn cancel_job(&self, job_id: &str) {
        if let Some(coord) = self.bridge.borrow().coordinator.as_ref() {
            coord.cancel_job(job_id);
        }
        self.status.set(format!("已发送终止信号至作业：{job_id}"));
    }

    pub fn cancel_all(&self) {
        if let Some(coord) = self.bridge.borrow().coordinator.as_ref() {
            coord.cancel_all();
        }
        self.status
            .set("已终止所有运行中及排队中的作业".to_string());
    }

    pub fn apply_runner_event(&self, event: RunnerEvent) {
        match event {
            RunnerEvent::JobQueued { job_id } => {
                self.mutate_run_state(&job_id, |s| s.status = Some(JobStatus::Queued));
                self.record_kernel_status(&job_id, "queued");
            }
            RunnerEvent::JobSkipped { job_id, reason } => {
                self.mutate_run_state(&job_id, |s| {
                    s.status = Some(JobStatus::Skipped);
                    s.last_line = reason;
                });
                self.record_kernel_status(&job_id, "skipped");
            }
            RunnerEvent::JobStarted { job_id, pid } => {
                self.mutate_run_state(&job_id, |s| {
                    s.status = Some(JobStatus::Running);
                    s.pid = Some(pid);
                    s.runs += 1;
                });
                self.record_kernel_status(&job_id, "running");
            }
            RunnerEvent::Log(line) => {
                let job_id = line.job_id.clone();
                let preview = line.text.clone();
                self.mutate_run_state(&job_id, |s| {
                    s.log_lines += 1;
                    s.last_line = preview;
                });
                let mut logs = self.logs.get();
                logs.push(line);
                if logs.len() > MAX_LOG_RING {
                    let drop_n = logs.len() - MAX_LOG_RING;
                    logs.drain(0..drop_n);
                }
                self.logs.set(logs);
            }
            RunnerEvent::JobFinished {
                job_id,
                status,
                exit_code,
                duration_ms,
            } => {
                let code_str = match status {
                    JobStatus::Succeeded => "succeeded",
                    JobStatus::Failed => "failed",
                    JobStatus::Cancelled => "cancelled",
                    JobStatus::Skipped => "skipped",
                    _ => "idle",
                };
                self.mutate_run_state(&job_id, |s| {
                    s.status = Some(status);
                    s.pid = None;
                    s.exit_code = exit_code;
                    s.duration_ms = duration_ms;
                });
                self.record_kernel_status(&job_id, code_str);
            }
        }
    }

    pub fn refresh_kernel(&self) {
        self.approvals.set(self.kernel.approvals().wait());
        if let Ok(log) = self.kernel.action_log().wait() {
            self.action_log.set(log);
        }
    }

    fn mutate_run_state(&self, job_id: &str, f: impl FnOnce(&mut JobRunState)) {
        let mut map = self.run_states.get();
        let entry = map.entry(job_id.to_string()).or_default();
        f(entry);
        self.run_states.set(map);
    }

    fn record_kernel_status(&self, job_id: &str, status: &str) {
        let _ = self
            .kernel
            .dispatch(ActionRequest::new(
                Actor::system("task-runner-engine"),
                "runner.record_status",
                json!({ "job_id": job_id, "status": status }),
            ))
            .wait();
    }
}
