//! Modal searchable [`CommandPalette`] and [`CommandItem`] control.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, OverlaySpec, PointerButton,
    PointerEventKind, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, BoxShadow, Color, CursorShape, FlexAlign, FlexDirection, FlexLayout,
    FontWeight, LayoutMode, Style,
};
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;

use crate::controls::text_input::TextInput;
use crate::theme::current_theme_tokens;

type CommandCallback = Rc<dyn Fn(String)>;
type VoidCallback = Rc<dyn Fn()>;

/// Single executable command entry displayed inside [`CommandPalette`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandItem {
    pub id: String,
    pub title: String,
    pub shortcut: Option<String>,
    pub category: Option<String>,
}

impl CommandItem {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            shortcut: None,
            category: None,
        }
    }

    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn category(mut self, category: impl Into<String>) -> Self {
        self.category = Some(category.into());
        self
    }
}

fn filter_commands(items: &[CommandItem], raw_query: &str) -> Vec<CommandItem> {
    let needle = raw_query.trim().to_lowercase();
    if needle.is_empty() {
        return items.to_vec();
    }
    items
        .iter()
        .filter(|item| {
            item.title.to_lowercase().contains(&needle)
                || item.id.to_lowercase().contains(&needle)
                || item
                    .category
                    .as_deref()
                    .is_some_and(|cat| cat.to_lowercase().contains(&needle))
        })
        .cloned()
        .collect()
}

/// Modal command launcher with [`TextInput`] search, live filtering, keyboard ArrowUp/ArrowDown,
/// Enter execution, and Escape/backdrop dismissal.
pub struct CommandPalette {
    open: Signal<bool>,
    items: Vec<CommandItem>,
    query: Signal<TextEditor>,
    highlighted: Signal<usize>,
    placeholder: String,
    width: f32,
    on_select: Option<CommandCallback>,
    on_close: Option<VoidCallback>,
    semantic_key: Option<SemanticKey>,
}

impl CommandPalette {
    pub fn new(open: Signal<bool>, items: Vec<CommandItem>) -> Self {
        Self {
            open,
            items,
            query: Signal::new(TextEditor::new()),
            highlighted: Signal::new(0),
            placeholder: "Type a command...".into(),
            width: 460.0,
            on_select: None,
            on_close: None,
            semantic_key: None,
        }
    }

    pub fn query_signal(mut self, query: Signal<TextEditor>) -> Self {
        self.query = query;
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(240.0);
        self
    }

    pub fn on_select(mut self, f: impl Fn(String) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_close(mut self, f: impl Fn() + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

struct CommandRow {
    item: CommandItem,
    highlighted: bool,
    open: Signal<bool>,
    query: Signal<TextEditor>,
    on_select: Option<CommandCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Component for CommandRow {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let id = self.item.id.clone();
        let open = self.open;
        let query = self.query;
        let on_select = self.on_select.clone();
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                open.set(false);
                query.set(TextEditor::new());
                if let Some(cb) = &on_select {
                    cb(id.clone());
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let mut left = Vec::new();
        if let Some(cat) = &self.item.category {
            left.push(WidgetNode::text(format!("{cat} ›")).with_style(Style {
                color: Some(if self.highlighted {
                    tokens.text_on_accent
                } else {
                    tokens.text_muted
                }),
                font_size: Some(12.0),
                ..Style::empty()
            }));
        }
        left.push(WidgetNode::text(self.item.title.clone()).with_style(Style {
            color: Some(if self.highlighted {
                tokens.text_on_accent
            } else {
                tokens.text_primary
            }),
            font_size: Some(13.0),
            font_weight: self.highlighted.then_some(FontWeight::SemiBold),
            ..Style::empty()
        }));

        let left_group = WidgetNode::container(left).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: 6.0,
            })),
            ..Style::default()
        });

        let mut row_children = vec![left_group];
        if let Some(shortcut) = &self.item.shortcut {
            row_children.push(
                WidgetNode::container(vec![WidgetNode::text(shortcut.clone()).with_style(Style {
                    color: Some(if self.highlighted {
                        tokens.text_on_accent
                    } else {
                        tokens.text_muted
                    }),
                    font_size: Some(11.0),
                    font_family: Some("monospace".into()),
                    ..Style::empty()
                })])
                .with_style(Style {
                    padding: Some(Insets::new(2.0, 6.0, 2.0, 6.0)),
                    background_color: Some(if self.highlighted {
                        tokens.accent_active
                    } else {
                        tokens.surface_control
                    }),
                    corner_radius: Some(4.0),
                    ..Style::default()
                }),
            );
        }

        let mut row = WidgetNode::container(row_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 10.0,
            })),
            padding: Some(Insets::new(6.0, 10.0, 6.0, 10.0)),
            background_color: Some(if self.highlighted {
                tokens.accent_primary
            } else {
                tokens.surface_popup
            }),
            corner_radius: Some(5.0),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            row = row.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::MenuItem)
                    .with_label(self.item.title.clone())
                    .with_state(SemanticState {
                        selected: self.highlighted,
                        ..SemanticState::default()
                    }),
            );
        }
        row
    }
}

impl Component for CommandPalette {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let filtered = filter_commands(&self.items, &self.query.get().text);

        let open_ev = self.open;
        let query_ev = self.query;
        let highlighted_ev = self.highlighted;
        let on_select_ev = self.on_select.clone();
        let on_close_ev = self.on_close.clone();
        let filtered_ev = filtered.clone();

        ctx.set_focusable(self.open.get());
        ctx.on_event(move |event| match event {
            Event::Dismiss(_) => {
                if open_ev.get() {
                    open_ev.set(false);
                    if let Some(cb) = &on_close_ev {
                        cb();
                    }
                    EventPropagation::Stop
                } else {
                    EventPropagation::Continue
                }
            }
            Event::Keyboard(k) if open_ev.get() => match k.key {
                Key::Escape => {
                    open_ev.set(false);
                    if let Some(cb) = &on_close_ev {
                        cb();
                    }
                    EventPropagation::Stop
                }
                Key::ArrowDown if !filtered_ev.is_empty() => {
                    highlighted_ev.set((highlighted_ev.get() + 1) % filtered_ev.len());
                    EventPropagation::Stop
                }
                Key::ArrowUp if !filtered_ev.is_empty() => {
                    let cur = highlighted_ev.get();
                    highlighted_ev.set(if cur == 0 {
                        filtered_ev.len() - 1
                    } else {
                        cur - 1
                    });
                    EventPropagation::Stop
                }
                Key::Enter if !filtered_ev.is_empty() => {
                    let idx = highlighted_ev.get().min(filtered_ev.len() - 1);
                    let picked = filtered_ev[idx].id.clone();
                    open_ev.set(false);
                    query_ev.set(TextEditor::new());
                    if let Some(cb) = &on_select_ev {
                        cb(picked);
                    }
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            },
            _ => EventPropagation::Continue,
        });

        if !self.open.get() {
            return WidgetNode::empty();
        }

        let tokens = current_theme_tokens();
        let hi_reset = self.highlighted;
        let filtered_submit = filtered.clone();
        let hi_submit = self.highlighted;
        let open_submit = self.open;
        let query_submit = self.query;
        let on_select_submit = self.on_select.clone();

        let mut search = TextInput::new(self.query)
            .placeholder(self.placeholder.clone())
            .width((self.width - 24.0).max(160.0))
            .on_change(move |_| hi_reset.set(0))
            .on_submit(move |_| {
                if open_submit.get() && !filtered_submit.is_empty() {
                    let idx = hi_submit.get().min(filtered_submit.len() - 1);
                    let picked = filtered_submit[idx].id.clone();
                    open_submit.set(false);
                    query_submit.set(TextEditor::new());
                    if let Some(cb) = &on_select_submit {
                        cb(picked);
                    }
                }
            });
        if let Some(base) = &self.semantic_key
            && let Ok(search_key) = SemanticKey::new(format!("{}/search", base.as_str()))
        {
            search = search.semantic_key(search_key).label("Filter commands");
        }

        let mut panel_children = vec![WidgetNode::keyed_component("cmd-search", search)];

        if filtered.is_empty() {
            panel_children.push(WidgetNode::text("No matching commands").with_style(Style {
                color: Some(tokens.text_muted),
                font_size: Some(13.0),
                padding: Some(Insets::all(8.0)),
                ..Style::empty()
            }));
        } else {
            let hi = self.highlighted.get().min(filtered.len() - 1);
            let rows: Vec<WidgetNode> = filtered
                .into_iter()
                .enumerate()
                .map(|(idx, item)| {
                    let row_key = self
                        .semantic_key
                        .as_ref()
                        .and_then(|b| SemanticKey::new(format!("{}/item-{idx}", b.as_str())).ok());
                    WidgetNode::keyed_component(
                        format!("cmd-row-{}", item.id),
                        CommandRow {
                            item,
                            highlighted: idx == hi,
                            open: self.open,
                            query: self.query,
                            on_select: self.on_select.clone(),
                            semantic_key: row_key,
                        },
                    )
                })
                .collect();
            panel_children.push(WidgetNode::container(rows).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Stretch,
                    gap: 2.0,
                })),
                ..Style::default()
            }));
        }

        let mut panel = WidgetNode::container(panel_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            width: Some(self.width),
            padding: Some(Insets::all(12.0)),
            background_color: Some(tokens.surface_popup),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(8.0),
            box_shadow: Some(BoxShadow {
                offset_x: 0.0,
                offset_y: 10.0,
                blur_radius: 28.0,
                spread_radius: 0.0,
                color: Color::rgba(0, 0, 0, 150),
            }),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            panel = panel.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Dialog)
                    .with_label("Command Palette")
                    .with_state(SemanticState {
                        expanded: Some(true),
                        modal: true,
                        ..SemanticState::default()
                    }),
            );
        }

        WidgetNode::container(vec![WidgetNode::overlay(OverlaySpec::modal(), panel)])
    }
}
