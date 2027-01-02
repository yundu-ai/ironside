//! Instant search bar with opt-in `.native()` OS text input binding (ADR-0041).

use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::native_control::{KeyboardKind, ReturnKeyKind};
use ironside_core::semantic::SemanticKey;
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;

use crate::controls::{Button, TextInput};

type SearchCallback = Rc<dyn Fn(&str)>;

/// Cross-platform search bar supporting GPU drawing and opt-in `.native()` OS text input.
pub struct SearchBar {
    editor: Signal<TextEditor>,
    placeholder: String,
    clear_label: String,
    width: f32,
    height: f32,
    corner_radius: f32,
    use_native: bool,
    semantic_key: Option<SemanticKey>,
    label: Option<String>,
    on_change: Option<SearchCallback>,
    on_submit: Option<SearchCallback>,
}

impl SearchBar {
    pub fn new(editor: Signal<TextEditor>) -> Self {
        Self {
            editor,
            placeholder: String::from("Search..."),
            clear_label: String::from("Clear"),
            width: 280.0,
            height: 40.0,
            corner_radius: 999.0,
            use_native: false,
            semantic_key: None,
            label: None,
            on_change: None,
            on_submit: None,
        }
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn clear_label(mut self, label: impl Into<String>) -> Self {
        self.clear_label = label.into();
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(120.0);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(32.0);
        self
    }

    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.corner_radius = radius.max(0.0);
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn on_change(mut self, cb: impl Fn(&str) + 'static) -> Self {
        self.on_change = Some(Rc::new(cb));
        self
    }

    pub fn on_submit(mut self, cb: impl Fn(&str) + 'static) -> Self {
        self.on_submit = Some(Rc::new(cb));
        self
    }

    /// Opts into OS-native search input rendering (`UISearchBar`/`UITextField`/`NSSearchField`).
    pub fn native(mut self) -> Self {
        self.use_native = true;
        self
    }

    pub const fn is_native(&self) -> bool {
        self.use_native
    }
}

impl Component for SearchBar {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let has_query = !self.editor.get().text.trim().is_empty();
        let key = self
            .semantic_key
            .clone()
            .unwrap_or_else(|| SemanticKey::new("native/search_bar").expect("valid fallback key"));
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| self.placeholder.clone());

        let input_width = if has_query {
            (self.width - 72.0).max(120.0)
        } else {
            self.width
        };
        let mut input = TextInput::new(self.editor)
            .placeholder(self.placeholder.clone())
            .width(input_width)
            .height(self.height)
            .keyboard_kind(KeyboardKind::Default)
            .return_key(ReturnKeyKind::Search)
            .semantic_key(key)
            .label(label);
        if let Some(cb) = self.on_change.clone() {
            input = input.on_change(move |val| cb(val));
        }
        if let Some(cb) = self.on_submit.clone() {
            input = input.on_submit(move |val| cb(val));
        }
        if self.use_native {
            input = input.native();
        }

        let mut children = vec![WidgetNode::component(input)];
        if has_query {
            let editor = self.editor;
            let on_change = self.on_change.clone();
            children.push(WidgetNode::component(
                Button::new(self.clear_label.clone()).on_click(move || {
                    editor.update(|ed| {
                        ed.text.clear();
                        ed.cursor_position = 0;
                        ed.selection_start = 0;
                        ed.selection_end = 0;
                    });
                    if let Some(cb) = &on_change {
                        cb("");
                    }
                }),
            ));
        }

        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 8.0,
            })),
            width_percent: Some(100.0),
            ..Style::empty()
        })
    }
}
