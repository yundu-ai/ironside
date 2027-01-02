//! Shared reactive application state (UI-thread only) and named commands.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use ironside_core::component::Clipboard;
use ironside_core::text::TextEditor;
use ironside_engine::runtime::MemoryClipboard;
use ironside_reactivity::Signal;
use ironside_widget::{TableColumn, TableState, ThemeMode, set_theme_mode};

use crate::model::{Download, Status, category_label};

pub const TASK_COUNT: u32 = 1000;

pub struct AppState {
    pub downloads: Signal<Vec<Download>>,
    pub table: Signal<TableState>,
    pub scroll_y: Signal<f32>,
    pub page: Signal<String>,
    pub dialog_open: Signal<bool>,
    pub url: Signal<TextEditor>,
    pub save_dir: Signal<TextEditor>,
    pub category: Signal<String>,
    pub notifications: Signal<bool>,
    pub autostart: Signal<bool>,
    pub speed_limit: Signal<f32>,
    pub max_concurrent: Signal<f64>,
    pub status: Signal<String>,
    pub clipboard: Arc<dyn Clipboard>,
    /// Desktop hosts install a native folder picker (`rfd`); terminal/headless leave it empty.
    pub pick_folder: RefCell<Option<Rc<dyn Fn()>>>,
    tick: Cell<u64>,
    next_id: Cell<u32>,
}

pub fn default_dir() -> String {
    std::env::temp_dir()
        .join("ironside-download-manager")
        .display()
        .to_string()
}

impl AppState {
    pub fn new(clipboard: Option<Arc<dyn Clipboard>>) -> Rc<Self> {
        let dir = default_dir();
        let rows = (1..=TASK_COUNT)
            .map(|id| Download::sample(id, &dir))
            .collect();
        let columns = vec![
            TableColumn::new("name", "名称", 260.0).sortable(true),
            TableColumn::new("category", "分类", 80.0).sortable(true),
            TableColumn::new("status", "状态", 90.0).sortable(true),
            TableColumn::new("progress", "进度", 90.0).sortable(true),
            TableColumn::new("speed", "速度", 120.0).sortable(true),
            TableColumn::new("size", "大小", 110.0).sortable(true),
        ];
        Rc::new(Self {
            downloads: Signal::new(rows),
            table: Signal::new(TableState::new(columns)),
            scroll_y: Signal::new(0.0),
            page: Signal::new("downloads".to_string()),
            dialog_open: Signal::new(false),
            url: Signal::new(TextEditor::new()),
            save_dir: Signal::new(TextEditor::with_text(dir)),
            category: Signal::new("software".to_string()),
            notifications: Signal::new(true),
            autostart: Signal::new(false),
            speed_limit: Signal::new(0.0),
            max_concurrent: Signal::new(4.0),
            status: Signal::new("就绪".to_string()),
            clipboard: clipboard.unwrap_or_else(|| Arc::new(MemoryClipboard::new())),
            pick_folder: RefCell::new(None),
            tick: Cell::new(0),
            next_id: Cell::new(TASK_COUNT + 1),
        })
    }

    /// Advances the simulation by one second (called on the UI thread).
    pub fn tick(&self) {
        let n = self.tick.get() + 1;
        self.tick.set(n);
        let limit = f64::from(self.speed_limit.get());
        let mut list = self.downloads.get();
        for d in &mut list {
            d.tick(n, limit);
        }
        self.downloads.set(list);
    }

    pub fn add_task(&self, name: String, category: &'static str, dir: String) {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        let mut list = self.downloads.get();
        list.push(Download {
            id,
            name,
            category,
            dir,
            total_mb: 120.0 + f64::from(id % 400),
            done_mb: 0.0,
            speed_mbps: 0.0,
            status: Status::Downloading,
        });
        self.downloads.set(list);
    }

    /// Creates a task from the dialog fields; returns `false` when the URL is empty.
    pub fn submit_dialog(&self) -> bool {
        let url = self.url.get().text.trim().to_string();
        if url.is_empty() {
            self.status.set("请输入下载地址".to_string());
            return false;
        }
        let name = url
            .rsplit(['/', '\\'])
            .find(|s| !s.is_empty())
            .unwrap_or("download.bin")
            .to_string();
        let dir = self.save_dir.get().text;
        self.add_task(name.clone(), category_label(&self.category.get()), dir);
        self.url.set(TextEditor::new());
        self.dialog_open.set(false);
        self.status.set(format!("已新建任务：{name}"));
        true
    }

    /// Handles a dropped file path or URL/text by creating tasks.
    pub fn add_dropped(&self, label: &str) {
        let name = Path::new(label)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(label)
            .to_string();
        self.add_task(
            name.clone(),
            category_label("other"),
            self.save_dir.get().text,
        );
        self.status.set(format!("拖入新建任务：{name}"));
    }

    pub fn selected_ids(&self) -> Vec<u32> {
        self.table
            .get()
            .selected_rows
            .iter()
            .filter_map(|s| s.parse().ok())
            .collect()
    }

    pub fn toggle_pause(&self, ids: &[u32]) {
        let mut list = self.downloads.get();
        for d in list.iter_mut().filter(|d| ids.contains(&d.id)) {
            d.status = match d.status {
                Status::Downloading | Status::Queued => Status::Paused,
                Status::Paused => Status::Downloading,
                Status::Done => Status::Done,
            };
        }
        self.downloads.set(list);
        self.status
            .set(format!("已切换 {} 个任务的暂停状态", ids.len()));
    }

    pub fn delete(&self, ids: &[u32]) {
        let mut list = self.downloads.get();
        list.retain(|d| !ids.contains(&d.id));
        self.downloads.set(list);
        let mut table = self.table.get();
        table.selected_rows.clear();
        table.close_context_menu();
        self.table.set(table);
        self.status.set(format!("已删除 {} 个任务", ids.len()));
    }

    pub fn open_dir(&self, ids: &[u32]) {
        let dir = self
            .downloads
            .get()
            .iter()
            .find(|d| ids.contains(&d.id))
            .map(|d| d.dir.clone());
        let Some(dir) = dir else { return };
        let _ = std::fs::create_dir_all(&dir);
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg(&dir).spawn();
        #[cfg(target_os = "windows")]
        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
        #[cfg(all(unix, not(target_os = "macos")))]
        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
        self.status.set(format!("打开目录：{dir}"));
    }

    pub fn browse_folder(&self) {
        let picker = self.pick_folder.borrow().clone();
        match picker {
            Some(f) => f(),
            None => self.status.set("当前宿主不支持目录选择".to_string()),
        }
    }

    /// Named commands shared by buttons and Agent/terminal `widget.press` actions.
    pub fn press(&self, key: &str) {
        let ids = self.selected_ids();
        match key {
            "dm/new" => self.dialog_open.set(true),
            "dm/dialog/create" => {
                self.submit_dialog();
            }
            "dm/dialog/cancel" => self.dialog_open.set(false),
            "dm/dialog/browse" => self.browse_folder(),
            "dm/pause" => self.toggle_pause(&ids),
            "dm/delete" => self.delete(&ids),
            "dm/open-dir" => self.open_dir(&ids),
            "dm/theme/light" => set_theme_mode(ThemeMode::Light),
            "dm/theme/dark" => set_theme_mode(ThemeMode::Dark),
            "dm/theme/system" => set_theme_mode(ThemeMode::System),
            _ => {}
        }
    }
}
