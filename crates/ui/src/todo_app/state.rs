use ironside_core::text::TextEditor;
use ironside_reactivity::{Signal, signal};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoItem {
    pub id: u64,
    pub title: String,
    pub completed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoFilter {
    All,
    Active,
    Done,
}

#[derive(Clone)]
pub struct TodoState {
    pub(super) items: Signal<Vec<TodoItem>>,
    next_id: Signal<u64>,
    pub(super) draft: Signal<String>,
    pub(super) editor: Signal<TextEditor>,
    pub(super) filter: Signal<TodoFilter>,
    pub(super) input_focused: Signal<bool>,
}

impl TodoState {
    pub fn new() -> Self {
        Self {
            items: signal(Vec::new()),
            next_id: signal(1),
            draft: signal(String::new()),
            editor: signal(TextEditor::new()),
            filter: signal(TodoFilter::All),
            input_focused: signal(false),
        }
    }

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

    pub fn push_str(&self, text: &str) {
        self.edit_draft(|ed| ed.insert(text));
    }

    pub fn pop_char(&self) {
        self.edit_draft(|ed| ed.delete_backward());
    }

    pub fn edit_draft(&self, edit: impl FnOnce(&mut TextEditor)) {
        let mut ed = self.editor.get();
        edit(&mut ed);
        let text = ed.text.clone();
        self.editor.set(ed);
        self.draft.set(text);
    }

    pub fn clear_draft(&self) {
        self.editor.set(TextEditor::new());
        self.draft.set(String::new());
    }

    /// Trims the current draft and appends a new todo item, ignoring blank input.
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
        self.clear_draft();
    }

    pub fn toggle(&self, id: u64) {
        let mut items = self.items.get();
        if let Some(item) = items.iter_mut().find(|item| item.id == id) {
            item.completed = !item.completed;
            self.items.set(items);
        }
    }

    pub fn remove(&self, id: u64) {
        let mut items = self.items.get();
        let before = items.len();
        items.retain(|item| item.id != id);
        if items.len() != before {
            self.items.set(items);
        }
    }

    pub fn set_filter(&self, filter: TodoFilter) {
        if self.filter.get() != filter {
            self.filter.set(filter);
        }
    }

    pub fn items(&self) -> Vec<TodoItem> {
        self.items.get()
    }
}

impl Default for TodoState {
    fn default() -> Self {
        Self::new()
    }
}

/// Cross-surface layout metrics (`1.0 = 1 cell` on terminal, logical pixels on GPU).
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
    pub const fn is_terminal(&self) -> bool {
        self.row_height <= 2.0
    }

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
