//! Reactive UI-thread state for `log-studio`: live-tailed entries, multi-axis filters, JSON field
//! tree state, forensic bookmarks & notes, Markdown postmortem export, and AgentKernel approvals.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ironside_core::agent::{
    ActionRequest, Actor, ApprovalDecision, ApprovalId, ApprovalRecord, ApprovalStatus,
    DispatchOutcome,
};
use ironside_core::component::Clipboard;
use ironside_core::text::TextEditor;
use ironside_engine::runtime::MemoryClipboard;
use ironside_kernel::KernelHandle;
use ironside_reactivity::Signal;
use ironside_widget::{TableColumn, TableState, TreeNode, TreeState};
use serde_json::json;

use crate::parser::{
    LogLevel, ParsedEntry, TailCursor, export_incident_markdown, json_to_tree_nodes,
};

#[derive(Default)]
pub struct StudioHostCallbacks {
    pub pick_file: Option<Rc<dyn Fn()>>,
    pub save_report: Option<Rc<dyn Fn(String)>>,
    pub open_report_window: Option<Rc<dyn Fn()>>,
}

pub struct StudioState {
    pub file_path: Signal<PathBuf>,
    pub entries: Signal<Vec<ParsedEntry>>,
    pub tail_cursor: RefCell<TailCursor>,
    pub live_tail: Signal<bool>,
    pub show_error: Signal<bool>,
    pub show_warn: Signal<bool>,
    pub show_info: Signal<bool>,
    pub show_debug: Signal<bool>,
    pub only_bookmarked: Signal<bool>,
    pub source_filter: Signal<String>,
    pub keyword_editor: Signal<TextEditor>,
    pub table_state: Signal<TableState>,
    pub table_scroll: Signal<f32>,
    pub selected_line: Signal<Option<usize>>,
    pub json_tree_nodes: Signal<Vec<TreeNode>>,
    pub json_tree_state: Signal<TreeState>,
    pub json_tree_scroll: Signal<f32>,
    pub inspector_tab: Signal<String>,
    pub bookmarks: Signal<BTreeMap<usize, String>>,
    pub note_editor: Signal<TextEditor>,
    pub report_modal_open: Signal<bool>,
    pub report_markdown: Signal<String>,
    pub approvals: Signal<Vec<ApprovalRecord>>,
    pub status: Signal<String>,
    pub clipboard: Arc<dyn Clipboard>,
    pub kernel: KernelHandle,
    pub host: RefCell<StudioHostCallbacks>,
}

impl StudioState {
    pub fn new(
        path: PathBuf,
        entries: Vec<ParsedEntry>,
        cursor: TailCursor,
        kernel: KernelHandle,
        clipboard: Option<Arc<dyn Clipboard>>,
    ) -> Rc<Self> {
        let first_line = entries.first().map(|e| e.line_no);
        let first_tree = entries
            .first()
            .and_then(|e| e.json_fields.as_ref())
            .map(json_to_tree_nodes)
            .unwrap_or_default();
        let mut tree_state = TreeState::default();
        for n in &first_tree {
            tree_state.expand(&n.id);
        }

        let columns = vec![
            TableColumn::new("line", "行号", 66.0).sortable(true),
            TableColumn::new("mark", "标", 36.0).sortable(false),
            TableColumn::new("ts", "时间 / Tick", 150.0).sortable(true),
            TableColumn::new("level", "级别", 66.0).sortable(true),
            TableColumn::new("source", "来源 / Actor", 145.0).sortable(true),
            TableColumn::new("msg", "消息摘要", 340.0).sortable(false),
        ];

        let state = Rc::new(Self {
            file_path: Signal::new(path),
            entries: Signal::new(entries),
            tail_cursor: RefCell::new(cursor),
            live_tail: Signal::new(true),
            show_error: Signal::new(true),
            show_warn: Signal::new(true),
            show_info: Signal::new(true),
            show_debug: Signal::new(true),
            only_bookmarked: Signal::new(false),
            source_filter: Signal::new("all".to_string()),
            keyword_editor: Signal::new(TextEditor::new()),
            table_state: Signal::new(TableState::new(columns)),
            table_scroll: Signal::new(0.0),
            selected_line: Signal::new(first_line),
            json_tree_nodes: Signal::new(first_tree),
            json_tree_state: Signal::new(tree_state),
            json_tree_scroll: Signal::new(0.0),
            inspector_tab: Signal::new("fields".to_string()),
            bookmarks: Signal::new(BTreeMap::new()),
            note_editor: Signal::new(TextEditor::new()),
            report_modal_open: Signal::new(false),
            report_markdown: Signal::new(String::new()),
            approvals: Signal::new(Vec::new()),
            status: Signal::new("就绪 · 已解析真实日志文件（支持 Live Tail 实时增量跟踪）".into()),
            clipboard: clipboard.unwrap_or_else(|| Arc::new(MemoryClipboard::new())),
            kernel,
            host: RefCell::new(StudioHostCallbacks::default()),
        });
        state.refresh_approvals();
        state
    }

    pub fn load_file(&self, path: PathBuf) {
        let mut cursor = TailCursor::default();
        match cursor.read_initial(&path) {
            Ok(lines) => {
                let first = lines.first().map(|e| e.line_no);
                let count = lines.len();
                *self.tail_cursor.borrow_mut() = cursor;
                self.file_path.set(path.clone());
                self.entries.set(lines);
                self.bookmarks.set(BTreeMap::new());
                self.source_filter.set("all".to_string());
                if let Some(ln) = first {
                    self.inspect_line(ln);
                } else {
                    self.selected_line.set(None);
                    self.json_tree_nodes.set(Vec::new());
                }
                self.status
                    .set(format!("已加载 {}（共 {count} 行）", path.display()));
            }
            Err(err) => self.status.set(format!("加载失败：{err}")),
        }
    }

    pub fn poll_tail_delta(&self) -> usize {
        let path = self.file_path.get();
        let mut cursor = self.tail_cursor.borrow_mut();
        match cursor.read_delta(&path) {
            Ok(delta) if !delta.is_empty() => {
                let added = delta.len();
                let mut all = self.entries.get();
                all.extend(delta);
                let total = all.len();
                self.entries.set(all);
                self.status
                    .set(format!("Live Tail 追加 {added} 行（当前共 {total} 行）"));
                added
            }
            _ => 0,
        }
    }

    /// Appends a real structured NDJSON event into the currently watched file so users can see
    /// Live Tail incremental parsing react on the spot.
    pub fn append_live_probe_line(&self) {
        let path = self.file_path.get();
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let level = if secs % 3 == 0 {
            "ERROR"
        } else if secs % 2 == 0 {
            "WARN"
        } else {
            "INFO"
        };
        let line = json!({
            "timestamp": format!("unix:{secs}"),
            "level": level,
            "target": "live.probe",
            "message": format!("Real appended log probe event at unix {secs}"),
            "latency_ms": (secs % 47) + 3
        });
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path)
            && writeln!(file, "{line}").is_ok()
        {
            self.poll_tail_delta();
        }
    }

    pub fn distinct_sources(&self) -> Vec<String> {
        let set: BTreeSet<String> = self.entries.get().into_iter().map(|e| e.source).collect();
        set.into_iter().collect()
    }

    pub fn filtered_entries(&self) -> Vec<ParsedEntry> {
        let show_err = self.show_error.get();
        let show_warn = self.show_warn.get();
        let show_info = self.show_info.get();
        let show_dbg = self.show_debug.get();
        let only_bm = self.only_bookmarked.get();
        let src = self.source_filter.get();
        let kw = self.keyword_editor.get().text.trim().to_lowercase();
        let bms = self.bookmarks.get();

        self.entries
            .get()
            .into_iter()
            .filter(|e| {
                let lvl_ok = match e.level {
                    LogLevel::Error => show_err,
                    LogLevel::Warn => show_warn,
                    LogLevel::Info => show_info,
                    LogLevel::Debug | LogLevel::Trace => show_dbg,
                };
                if !lvl_ok {
                    return false;
                }
                if only_bm && !bms.contains_key(&e.line_no) {
                    return false;
                }
                if src != "all" && e.source != src {
                    return false;
                }
                kw.is_empty()
                    || e.message.to_lowercase().contains(&kw)
                    || e.source.to_lowercase().contains(&kw)
                    || e.raw.to_lowercase().contains(&kw)
            })
            .collect()
    }

    pub fn inspect_line(&self, line_no: usize) {
        self.selected_line.set(Some(line_no));
        let entry = self
            .entries
            .get()
            .into_iter()
            .find(|e| e.line_no == line_no);
        if let Some(e) = entry {
            let nodes = e
                .json_fields
                .as_ref()
                .map(json_to_tree_nodes)
                .unwrap_or_else(|| {
                    vec![
                        TreeNode::leaf("timestamp", format!("timestamp: {}", e.timestamp)),
                        TreeNode::leaf("level", format!("level: {}", e.level.as_str())),
                        TreeNode::leaf("source", format!("source: {}", e.source)),
                        TreeNode::leaf("message", format!("message: {}", e.message)),
                    ]
                });
            let mut ts = TreeState::default();
            for n in &nodes {
                ts.expand(&n.id);
            }
            self.json_tree_nodes.set(nodes);
            self.json_tree_state.set(ts);
        }
        let existing_note = self
            .bookmarks
            .get()
            .get(&line_no)
            .cloned()
            .unwrap_or_default();
        self.note_editor.set(TextEditor::with_text(existing_note));
        let _ = self
            .kernel
            .dispatch(ActionRequest::new(
                Actor::human("analyst"),
                "log.inspect_line",
                json!({ "line_no": line_no }),
            ))
            .wait();
    }

    pub fn toggle_bookmark(&self, line_no: usize) {
        let mut map = self.bookmarks.get();
        if map.remove(&line_no).is_some() {
            self.bookmarks.set(map);
            self.status.set(format!("已取消第 {line_no} 行书签"));
        } else {
            map.insert(line_no, String::new());
            self.bookmarks.set(map);
            self.status.set(format!("已将第 {line_no} 行加入取证书签"));
            let _ = self
                .kernel
                .dispatch(ActionRequest::new(
                    Actor::human("analyst"),
                    "log.bookmark_line",
                    json!({ "line_no": line_no, "note": "" }),
                ))
                .wait();
        }
    }

    pub fn save_bookmark_note(&self) {
        let Some(line_no) = self.selected_line.get() else {
            return;
        };
        let note = self.note_editor.get().text.trim().to_string();
        let mut map = self.bookmarks.get();
        map.insert(line_no, note.clone());
        self.bookmarks.set(map);
        let _ = self
            .kernel
            .dispatch(ActionRequest::new(
                Actor::human("analyst"),
                "log.bookmark_line",
                json!({ "line_no": line_no, "note": note }),
            ))
            .wait();
        self.status.set(format!("已保存第 {line_no} 行取证批注"));
    }

    pub fn context_window_text(&self, radius: usize) -> String {
        let Some(center) = self.selected_line.get() else {
            return "选择任意日志行以查看前后上下文。".to_string();
        };
        let lo = center.saturating_sub(radius).max(1);
        let hi = center.saturating_add(radius);
        self.entries
            .get()
            .into_iter()
            .filter(|e| e.line_no >= lo && e.line_no <= hi)
            .map(|e| {
                let marker = if e.line_no == center { ">>" } else { "  " };
                format!("{marker} {:>5} | {}", e.line_no, e.raw)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn generate_incident_report(&self) -> String {
        let label = self.file_path.get().display().to_string();
        let md = export_incident_markdown(&label, &self.entries.get(), &self.bookmarks.get());
        self.report_markdown.set(md.clone());
        md
    }

    pub fn simulate_agent_clear_bookmarks(&self) {
        let req = ActionRequest::new(
            Actor::agent("triage-assistant").with_session("log-studio"),
            "log.clear_bookmarks",
            json!({}),
        );
        match self.kernel.dispatch(req).wait() {
            Ok(DispatchOutcome::PendingApproval(rec)) => {
                self.inspector_tab.set("bookmarks".to_string());
                self.status.set(format!(
                    "已拦截 AI Agent 清空书签请求（审批单 #{}），等待人工批准",
                    rec.id
                ));
            }
            Ok(DispatchOutcome::Applied(_)) => {
                self.bookmarks.set(BTreeMap::new());
            }
            Err(err) => self.status.set(format!("请求失败：{err:?}")),
        }
        self.refresh_approvals();
    }

    pub fn decide_approval(&self, id: ApprovalId, approve: bool) {
        let decision = if approve {
            ApprovalDecision::Approve {
                reason: Some("取证人员批准重置书签".into()),
            }
        } else {
            ApprovalDecision::Reject {
                reason: "保留当前取证书签".into(),
            }
        };
        if self
            .kernel
            .decide_approval(id, Actor::human("analyst"), decision)
            .wait()
            .is_ok()
        {
            if approve {
                self.bookmarks.set(BTreeMap::new());
                self.status.set(format!("已批准审批单 #{id} 并清空书签"));
            } else {
                self.status.set(format!("已拒绝审批单 #{id}"));
            }
        }
        self.refresh_approvals();
    }

    pub fn refresh_approvals(&self) {
        self.approvals.set(self.kernel.approvals().wait());
    }

    pub fn pending_approvals(&self) -> usize {
        self.approvals
            .get()
            .iter()
            .filter(|a| a.status == ApprovalStatus::Pending)
            .count()
    }
}
