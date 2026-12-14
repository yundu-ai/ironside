use ironside_reactivity::{Signal, signal};

/// 单条待办数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoItem {
    pub id: u64,
    pub title: String,
    pub completed: bool,
}

/// 待办筛选条件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoFilter {
    All,
    Active,
    Done,
}

/// 响应式 Todo List 状态模型。
#[derive(Clone)]
pub struct TodoState {
    pub(super) items: Signal<Vec<TodoItem>>,
    next_id: Signal<u64>,
    pub(super) draft: Signal<String>,
    pub(super) filter: Signal<TodoFilter>,
    pub(super) input_focused: Signal<bool>,
}

impl TodoState {
    /// 创建空的待办状态。
    pub fn new() -> Self {
        Self {
            items: signal(Vec::new()),
            next_id: signal(1),
            draft: signal(String::new()),
            filter: signal(TodoFilter::All),
            input_focused: signal(false),
        }
    }

    /// 创建包含预设示例待办的状态，便于交互演示。
    pub fn with_sample_items() -> Self {
        let state = Self::new();
        state.items.set(vec![
            TodoItem {
                id: 1,
                title: "体验 Ironside 跨端 Todo List".to_string(),
                completed: false,
            },
            TodoItem {
                id: 2,
                title: "支持中文宽字符与鼠标点击勾选".to_string(),
                completed: true,
            },
        ]);
        state.next_id.set(3);
        state
    }

    /// 向输入框草稿追加文本。
    pub fn push_str(&self, text: &str) {
        let mut next = self.draft.get();
        next.push_str(text);
        self.draft.set(next);
    }

    /// 删除输入框草稿末尾一个 Unicode 字符。
    pub fn pop_char(&self) {
        let mut next = self.draft.get();
        if next.pop().is_some() {
            self.draft.set(next);
        }
    }

    /// 提交当前草稿为新待办（自动去除首尾空白，空字符串忽略）。
    pub fn submit_draft(&self) {
        let raw = self.draft.get();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        let id = self.next_id.get();
        self.next_id.set(id + 1);

        let mut items = self.items.get();
        items.push(TodoItem {
            id,
            title: trimmed.to_string(),
            completed: false,
        });
        self.items.set(items);
        self.draft.set(String::new());
    }

    /// 切换指定待办的完成状态。
    pub fn toggle(&self, id: u64) {
        let mut items = self.items.get();
        if let Some(item) = items.iter_mut().find(|item| item.id == id) {
            item.completed = !item.completed;
            self.items.set(items);
        }
    }

    /// 删除指定待办。
    pub fn remove(&self, id: u64) {
        let mut items = self.items.get();
        let before = items.len();
        items.retain(|item| item.id != id);
        if items.len() != before {
            self.items.set(items);
        }
    }

    /// 切换筛选条件。
    pub fn set_filter(&self, filter: TodoFilter) {
        if self.filter.get() != filter {
            self.filter.set(filter);
        }
    }

    /// 获取当前所有待办条目快照。
    pub fn items(&self) -> Vec<TodoItem> {
        self.items.get()
    }
}

impl Default for TodoState {
    fn default() -> Self {
        Self::new()
    }
}

/// 跨端尺寸度量（终端默认 `1.0` 单元格，桌面/移动 GPU 使用逻辑像素尺度）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TodoMetrics {
    pub padding: f32,
    pub gap: f32,
    pub row_height: f32,
    pub input_height: f32,
    pub add_button_width: f32,
    pub delete_button_width: f32,
    pub font_size: f32,
    pub title_font_size: f32,
    pub corner_radius: f32,
}

impl TodoMetrics {
    /// 终端单元格度量（`1.0 = 1 Cell`）。
    pub const fn terminal() -> Self {
        Self {
            padding: 1.0,
            gap: 1.0,
            row_height: 1.0,
            input_height: 3.0,
            add_button_width: 10.0,
            delete_button_width: 4.0,
            font_size: 14.0,
            title_font_size: 14.0,
            corner_radius: 0.0,
        }
    }

    /// 桌面/移动端逻辑像素度量。
    pub const fn desktop() -> Self {
        Self {
            padding: 12.0,
            gap: 10.0,
            row_height: 32.0,
            input_height: 44.0,
            add_button_width: 96.0,
            delete_button_width: 56.0,
            font_size: 15.0,
            title_font_size: 20.0,
            corner_radius: 6.0,
        }
    }
}
