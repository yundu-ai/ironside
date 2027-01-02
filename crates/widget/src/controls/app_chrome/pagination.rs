//! Page-number [`Pagination`] control with Prev/Next boundary disabling and keyboard support.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, FontWeight, LayoutMode,
    Style,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

type PageCallback = Rc<dyn Fn(usize)>;

fn is_activate_key(key: &Key) -> bool {
    matches!(key, Key::Enter | Key::Space) || matches!(key, Key::Character(c) if c == " ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageSlot {
    Page(usize),
    Ellipsis,
}

fn build_page_slots(current: usize, total: usize) -> Vec<PageSlot> {
    if total <= 7 {
        return (1..=total).map(PageSlot::Page).collect();
    }
    let mut slots = vec![PageSlot::Page(1)];
    let start = current.saturating_sub(1).max(2);
    let end = (current + 1).min(total - 1);
    if start > 2 {
        slots.push(PageSlot::Ellipsis);
    }
    for p in start..=end {
        slots.push(PageSlot::Page(p));
    }
    if end < total - 1 {
        slots.push(PageSlot::Ellipsis);
    }
    slots.push(PageSlot::Page(total));
    slots
}

/// 1-based [`Pagination`] strip with Prev / page buttons / Next and boundary disabling.
pub struct Pagination {
    current_page: Signal<usize>,
    total_pages: usize,
    on_change: Option<PageCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Pagination {
    pub fn new(current_page: Signal<usize>, total_pages: usize) -> Self {
        Self {
            current_page,
            total_pages: total_pages.max(1),
            on_change: None,
            semantic_key: None,
        }
    }

    pub fn on_change(mut self, f: impl Fn(usize) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

struct PageButton {
    label: String,
    target_page: usize,
    active: bool,
    disabled: bool,
    current_page: Signal<usize>,
    on_change: Option<PageCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Component for PageButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(!self.disabled);
        let disabled = self.disabled;
        let target = self.target_page;
        let current_page = self.current_page;
        let on_change = self.on_change.clone();

        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
            let activated = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => is_activate_key(&k.key),
                _ => false,
            };
            if activated {
                if current_page.get() != target {
                    current_page.set(target);
                    if let Some(cb) = &on_change {
                        cb(target);
                    }
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let (bg, fg) = if self.disabled {
            (tokens.disabled_bg, tokens.text_muted)
        } else if self.active {
            (tokens.accent_primary, tokens.text_on_accent)
        } else {
            (tokens.surface_control, tokens.text_primary)
        };

        let mut node =
            WidgetNode::container(vec![WidgetNode::text(self.label.clone()).with_style(
                Style {
                    color: Some(fg),
                    font_size: Some(13.0),
                    font_weight: self.active.then_some(FontWeight::Bold),
                    ..Style::empty()
                },
            )])
            .with_style(Style {
                padding: Some(Insets::new(4.0, 10.0, 4.0, 10.0)),
                background_color: Some(bg),
                border: Some(Border {
                    width: 1.0,
                    color: if ctx.is_focused() {
                        tokens.border_focus
                    } else if self.active {
                        tokens.accent_primary
                    } else {
                        tokens.border_normal
                    },
                    style: BorderStyle::Solid,
                }),
                corner_radius: Some(4.0),
                cursor: Some(if self.disabled {
                    CursorShape::NotAllowed
                } else {
                    CursorShape::Pointer
                }),
                ..Style::default()
            });

        if let Some(key) = &self.semantic_key {
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Button)
                    .with_label(self.label.clone())
                    .with_state(SemanticState {
                        disabled: self.disabled,
                        selected: self.active,
                        ..SemanticState::default()
                    }),
            );
        }
        node
    }
}

impl Component for Pagination {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let total = self.total_pages;
        let cur = self.current_page.get().clamp(1, total);

        let page_ev = self.current_page;
        let on_change_ev = self.on_change.clone();
        ctx.on_event(move |event| {
            let Event::Keyboard(k) = event else {
                return EventPropagation::Continue;
            };
            let current = page_ev.get().clamp(1, total);
            let next = match k.key {
                Key::ArrowLeft if current > 1 => Some(current - 1),
                Key::ArrowRight if current < total => Some(current + 1),
                Key::Home if current != 1 => Some(1),
                Key::End if current != total => Some(total),
                _ => None,
            };
            if let Some(target) = next {
                page_ev.set(target);
                if let Some(cb) = &on_change_ev {
                    cb(target);
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let mut children = Vec::new();

        let prev_key = self
            .semantic_key
            .as_ref()
            .and_then(|b| SemanticKey::new(format!("{}/prev", b.as_str())).ok());
        children.push(WidgetNode::keyed_component(
            "page-prev",
            PageButton {
                label: "Prev".into(),
                target_page: cur.saturating_sub(1).max(1),
                active: false,
                disabled: cur <= 1,
                current_page: self.current_page,
                on_change: self.on_change.clone(),
                semantic_key: prev_key,
            },
        ));

        for slot in build_page_slots(cur, total) {
            match slot {
                PageSlot::Page(p) => {
                    let page_key = self
                        .semantic_key
                        .as_ref()
                        .and_then(|b| SemanticKey::new(format!("{}/page-{p}", b.as_str())).ok());
                    children.push(WidgetNode::keyed_component(
                        format!("page-{p}"),
                        PageButton {
                            label: p.to_string(),
                            target_page: p,
                            active: p == cur,
                            disabled: false,
                            current_page: self.current_page,
                            on_change: self.on_change.clone(),
                            semantic_key: page_key,
                        },
                    ));
                }
                PageSlot::Ellipsis => {
                    children.push(WidgetNode::text("…").with_style(Style {
                        color: Some(tokens.text_muted),
                        padding: Some(Insets::new(4.0, 4.0, 4.0, 4.0)),
                        ..Style::empty()
                    }));
                }
            }
        }

        let next_key = self
            .semantic_key
            .as_ref()
            .and_then(|b| SemanticKey::new(format!("{}/next", b.as_str())).ok());
        children.push(WidgetNode::keyed_component(
            "page-next",
            PageButton {
                label: "Next".into(),
                target_page: (cur + 1).min(total),
                active: false,
                disabled: cur >= total,
                current_page: self.current_page,
                on_change: self.on_change.clone(),
                semantic_key: next_key,
            },
        ));

        let mut node = WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: 4.0,
            })),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Nav)
                    .with_label("Pagination")
                    .with_value(format!("{cur}/{total}")),
            );
        }
        node
    }
}
