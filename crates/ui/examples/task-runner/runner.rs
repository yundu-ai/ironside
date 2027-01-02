//! Real multi-concurrency subprocess job scheduler with streaming stdout/stderr capture,
//! per-job / full-queue cancellation, and synchronous headless batch execution.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::recipe::JobSpec;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Idle,
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Skipped,
}

impl JobStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "空闲",
            Self::Queued => "排队中",
            Self::Running => "运行中",
            Self::Succeeded => "成功",
            Self::Failed => "失败",
            Self::Cancelled => "已取消",
            Self::Skipped => "已跳过",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogStream {
    Stdout,
    Stderr,
    System,
}

impl LogStream {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Stdout => "OUT",
            Self::Stderr => "ERR",
            Self::System => "SYS",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogLine {
    pub seq: u64,
    pub job_id: String,
    pub stream: LogStream,
    pub elapsed_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JobRunState {
    pub status: Option<JobStatus>,
    pub pid: Option<u32>,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub runs: u32,
    pub log_lines: usize,
    pub last_line: String,
}

impl JobRunState {
    pub fn effective_status(&self) -> JobStatus {
        self.status.unwrap_or(JobStatus::Idle)
    }
}

#[derive(Debug, Clone)]
pub enum RunnerEvent {
    JobQueued {
        job_id: String,
    },
    JobSkipped {
        job_id: String,
        reason: String,
    },
    JobStarted {
        job_id: String,
        pid: u32,
    },
    Log(LogLine),
    JobFinished {
        job_id: String,
        status: JobStatus,
        exit_code: Option<i32>,
        duration_ms: u64,
    },
}

type EventSink = Arc<dyn Fn(RunnerEvent) + Send + Sync>;

struct ActiveProcess {
    child: Arc<Mutex<Child>>,
    cancelled: Arc<AtomicBool>,
}

struct CoordinatorInner {
    max_concurrency: usize,
    pending: VecDeque<JobSpec>,
    active: HashMap<String, ActiveProcess>,
}

/// Thread-safe concurrent subprocess coordinator supporting bounded parallelism and live cancellation.
#[derive(Clone)]
pub struct JobCoordinator {
    inner: Arc<Mutex<CoordinatorInner>>,
    sink: EventSink,
    next_seq: Arc<AtomicU64>,
}

impl JobCoordinator {
    pub fn new(max_concurrency: usize, sink: impl Fn(RunnerEvent) + Send + Sync + 'static) -> Self {
        Self {
            inner: Arc::new(Mutex::new(CoordinatorInner {
                max_concurrency: max_concurrency.clamp(1, 8),
                pending: VecDeque::new(),
                active: HashMap::new(),
            })),
            sink: Arc::new(sink),
            next_seq: Arc::new(AtomicU64::new(1)),
        }
    }

    pub fn set_max_concurrency(&self, n: usize) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.max_concurrency = n.clamp(1, 8);
        }
        self.pump();
    }

    pub fn enqueue(&self, jobs: Vec<JobSpec>) {
        if let Ok(mut guard) = self.inner.lock() {
            for job in jobs {
                if guard.active.contains_key(&job.id)
                    || guard.pending.iter().any(|p| p.id == job.id)
                {
                    continue;
                }
                (self.sink)(RunnerEvent::JobQueued {
                    job_id: job.id.clone(),
                });
                guard.pending.push_back(job);
            }
        }
        self.pump();
    }

    pub fn cancel_job(&self, job_id: &str) {
        let active_proc = if let Ok(mut guard) = self.inner.lock() {
            let before = guard.pending.len();
            guard.pending.retain(|j| j.id != job_id);
            if guard.pending.len() != before {
                (self.sink)(RunnerEvent::JobFinished {
                    job_id: job_id.to_string(),
                    status: JobStatus::Cancelled,
                    exit_code: None,
                    duration_ms: 0,
                });
            }
            guard
                .active
                .get(job_id)
                .map(|p| (Arc::clone(&p.child), Arc::clone(&p.cancelled)))
        } else {
            None
        };

        if let Some((child, cancelled)) = active_proc {
            cancelled.store(true, Ordering::SeqCst);
            if let Ok(mut c) = child.lock() {
                let _ = c.kill();
            }
        }
    }

    pub fn cancel_all(&self) {
        let ids: Vec<String> = if let Ok(mut guard) = self.inner.lock() {
            let pending_ids: Vec<String> = guard.pending.drain(..).map(|j| j.id).collect();
            for id in pending_ids {
                (self.sink)(RunnerEvent::JobFinished {
                    job_id: id,
                    status: JobStatus::Cancelled,
                    exit_code: None,
                    duration_ms: 0,
                });
            }
            guard.active.keys().cloned().collect()
        } else {
            Vec::new()
        };
        for id in ids {
            self.cancel_job(&id);
        }
    }

    fn pump(&self) {
        loop {
            let next_job = if let Ok(mut guard) = self.inner.lock() {
                if guard.active.len() >= guard.max_concurrency {
                    None
                } else {
                    guard.pending.pop_front()
                }
            } else {
                None
            };
            let Some(job) = next_job else {
                break;
            };
            self.spawn_job(job);
        }
    }

    fn spawn_job(&self, job: JobSpec) {
        let started = Instant::now();
        let mut cmd = Command::new(&job.program);
        cmd.args(&job.args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if !job.working_dir.trim().is_empty() {
            cmd.current_dir(&job.working_dir);
        }

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                self.emit_log(&job.id, LogStream::System, 0, format!("启动失败：{err}"));
                (self.sink)(RunnerEvent::JobFinished {
                    job_id: job.id,
                    status: JobStatus::Failed,
                    exit_code: None,
                    duration_ms: 0,
                });
                self.pump();
                return;
            }
        };

        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let child_arc = Arc::new(Mutex::new(child));
        let cancelled = Arc::new(AtomicBool::new(false));

        if let Ok(mut guard) = self.inner.lock() {
            guard.active.insert(
                job.id.clone(),
                ActiveProcess {
                    child: Arc::clone(&child_arc),
                    cancelled: Arc::clone(&cancelled),
                },
            );
        }

        (self.sink)(RunnerEvent::JobStarted {
            job_id: job.id.clone(),
            pid,
        });
        self.emit_log(
            &job.id,
            LogStream::System,
            0,
            format!("$ {} (pid {pid})", job.command_line()),
        );

        let coord = self.clone();
        thread::spawn(move || {
            let out_handle = stdout.map(|pipe| {
                let c = coord.clone();
                let jid = job.id.clone();
                thread::spawn(move || {
                    for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                        c.emit_log(
                            &jid,
                            LogStream::Stdout,
                            started.elapsed().as_millis() as u64,
                            line,
                        );
                    }
                })
            });
            let err_handle = stderr.map(|pipe| {
                let c = coord.clone();
                let jid = job.id.clone();
                thread::spawn(move || {
                    for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                        c.emit_log(
                            &jid,
                            LogStream::Stderr,
                            started.elapsed().as_millis() as u64,
                            line,
                        );
                    }
                })
            });

            if let Some(h) = out_handle {
                let _ = h.join();
            }
            if let Some(h) = err_handle {
                let _ = h.join();
            }

            let wait_result = child_arc.lock().ok().and_then(|mut c| c.wait().ok());
            let elapsed = started.elapsed().as_millis() as u64;
            let was_cancelled = cancelled.load(Ordering::SeqCst);
            let exit_code = wait_result.and_then(|s| s.code());
            let status = if was_cancelled {
                JobStatus::Cancelled
            } else if wait_result.is_some_and(|s| s.success()) {
                JobStatus::Succeeded
            } else {
                JobStatus::Failed
            };

            if let Ok(mut guard) = coord.inner.lock() {
                guard.active.remove(&job.id);
            }
            coord.emit_log(
                &job.id,
                LogStream::System,
                elapsed,
                format!(
                    "结束：{} (exit={:?}, {} ms)",
                    status.label(),
                    exit_code,
                    elapsed
                ),
            );
            (coord.sink)(RunnerEvent::JobFinished {
                job_id: job.id,
                status,
                exit_code,
                duration_ms: elapsed,
            });
            coord.pump();
        });
    }

    fn emit_log(&self, job_id: &str, stream: LogStream, elapsed_ms: u64, text: String) {
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        (self.sink)(RunnerEvent::Log(LogLine {
            seq,
            job_id: job_id.to_string(),
            stream,
            elapsed_ms,
            text,
        }));
    }
}

/// Summary produced by headless batch execution (`--run-batch`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchJobSummary {
    pub id: String,
    pub name: String,
    pub status: JobStatus,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub log_lines: usize,
}

/// Executes a batch of jobs headlessly with bounded concurrency and waits until all finish.
pub fn run_batch_blocking(jobs: Vec<JobSpec>, max_concurrency: usize) -> Vec<BatchJobSummary> {
    let total = jobs.len();
    if total == 0 {
        return Vec::new();
    }
    let names: HashMap<String, String> = jobs
        .iter()
        .map(|j| (j.id.clone(), j.name.clone()))
        .collect();
    let results: Arc<Mutex<HashMap<String, BatchJobSummary>>> =
        Arc::new(Mutex::new(HashMap::new()));
    let line_counts: Arc<Mutex<HashMap<String, usize>>> = Arc::new(Mutex::new(HashMap::new()));
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();

    let res_cb = Arc::clone(&results);
    let cnt_cb = Arc::clone(&line_counts);
    let names_cb = names;
    let coord = JobCoordinator::new(max_concurrency, move |ev| match ev {
        RunnerEvent::Log(line) => {
            if let Ok(mut m) = cnt_cb.lock() {
                *m.entry(line.job_id).or_insert(0) += 1;
            }
        }
        RunnerEvent::JobFinished {
            job_id,
            status,
            exit_code,
            duration_ms,
        } => {
            let log_lines = cnt_cb
                .lock()
                .ok()
                .and_then(|m| m.get(&job_id).copied())
                .unwrap_or(0);
            let name = names_cb
                .get(&job_id)
                .cloned()
                .unwrap_or_else(|| job_id.clone());
            if let Ok(mut r) = res_cb.lock() {
                r.insert(
                    job_id.clone(),
                    BatchJobSummary {
                        id: job_id,
                        name,
                        status,
                        exit_code,
                        duration_ms,
                        log_lines,
                    },
                );
                if r.len() >= total {
                    let _ = done_tx.send(());
                }
            }
        }
        _ => {}
    });

    let order: Vec<String> = jobs.iter().map(|j| j.id.clone()).collect();
    coord.enqueue(jobs);
    let _ = done_rx.recv();

    let map = results.lock().expect("batch results");
    order
        .into_iter()
        .filter_map(|id| map.get(&id).cloned())
        .collect()
}
