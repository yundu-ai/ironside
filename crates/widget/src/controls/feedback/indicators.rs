//! Feedback and surface primitives: [`ToastHost`], [`Badge`], [`Card`], [`Divider`], and [`Spinner`].

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, OverlaySpec, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, FontWeight, LayoutMode,
    Style,
};
use ironside_engine::runtime::schedule_deferred_timer;
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

use super::progress::CircularProgress;

/// Semantic severity tone shared by [`ToastItem`] and [`Badge`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
}

/// Notification item rendered inside [`ToastHost`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastItem {
    pub id: String,
    pub message: String,
    pub tone: Tone,
    pub ttl: Option<Duration>,
}

impl ToastItem {
    pub fn new(id: impl Into<String>, message: impl Into<String>, tone: Tone) -> Self {
        Self {
            id: id.into(),
            message: message.into(),
            tone,
            ttl: None,
        }
    }

    /// Configures an auto-dismiss duration driven by the runtime's Sans-I/O clock.
    pub fn with_ttl(mut self, ttl: Duration) -> Self {
        self.ttl = Some(ttl);
        self
    }

    /// Convenience helper setting auto-dismiss TTL in milliseconds.
    pub fn ttl_ms(self, ms: u64) -> Self {
        self.with_ttl(Duration::from_millis(ms))
    }
}

/// Reactive toast queue helper driving [`ToastHost`].
#[derive(Clone)]
pub struct ToastQueue {
    items: Signal<Vec<ToastItem>>,
}

impl ToastQueue {
    pub fn new() -> Self {
        Self {
            items: Signal::new(Vec::new()),
        }
    }

    pub fn push(&self, item: ToastItem) {
        let mut next = self.items.get();
        next.retain(|existing| existing.id != item.id);
        next.push(item);
        self.items.set(next);
    }

    pub fn dismiss(&self, id: &str) {
        let mut next = self.items.get();
        next.retain(|existing| existing.id != id);
        self.items.set(next);
    }

    pub fn clear(&self) {
        self.items.set(Vec::new());
    }

    pub fn len(&self) -> usize {
        self.items.get().len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.get().is_empty()
    }

    pub fn signal(&self) -> Signal<Vec<ToastItem>> {
        self.items
    }
}

impl Default for ToastQueue {
    fn default() -> Self {
        Self::new()
    }
}

struct ToastRow {
    item: ToastItem,
    queue: ToastQueue,
    semantic_key: Option<SemanticKey>,
}

impl Component for ToastRow {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let id = self.item.id.clone();
        let queue = self.queue.clone();
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                queue.dismiss(&id);
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let accent = match self.item.tone {
            Tone::Neutral => tokens.border_normal,
            Tone::Info => tokens.accent_primary,
            Tone::Success => tokens.status_success,
            Tone::Warning => tokens.status_warning,
            Tone::Danger => tokens.status_danger,
        };
        let mut node = WidgetNode::container(vec![
            WidgetNode::text(self.item.message.clone()).with_style(Style {
                color: Some(tokens.text_primary),
                ..Style::empty()
            }),
            WidgetNode::text("×").with_style(Style {
                color: Some(tokens.text_muted),
                font_weight: Some(FontWeight::Bold),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 10.0,
            })),
            padding: Some(Insets::new(8.0, 12.0, 8.0, 12.0)),
            background_color: Some(tokens.surface_popup),
            border: Some(Border {
                width: 1.5,
                color: accent,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(6.0),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            let role = match self.item.tone {
                Tone::Danger | Tone::Warning => SemanticRole::Alert,
                _ => SemanticRole::Status,
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), role).with_label(self.item.message.clone()),
            );
        }
        node
    }
}

/// Renders active [`ToastItem`] notifications from a [`ToastQueue`].
pub struct ToastHost {
    queue: ToastQueue,
    semantic_key: Option<SemanticKey>,
}

impl ToastHost {
    pub fn new(queue: ToastQueue) -> Self {
        Self {
            queue,
            semantic_key: None,
        }
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for ToastHost {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let items = self.queue.signal().get();
        let scheduled = ctx.use_state("ttl_scheduled", || {
            Rc::new(RefCell::new(HashSet::<String>::new()))
        });
        {
            let active_ids: HashSet<&str> = items.iter().map(|i| i.id.as_str()).collect();
            scheduled
                .borrow_mut()
                .retain(|id| active_ids.contains(id.as_str()));
        }
        if items.is_empty() {
            return WidgetNode::empty();
        }
        for item in &items {
            if let Some(ttl) = item.ttl {
                let mut set = scheduled.borrow_mut();
                if set.insert(item.id.clone()) {
                    let id = item.id.clone();
                    let queue = self.queue.clone();
                    let scheduled_cb = Rc::clone(&scheduled);
                    let _ = schedule_deferred_timer(ttl, move || {
                        scheduled_cb.borrow_mut().remove(&id);
                        queue.dismiss(&id);
                    });
                }
            }
        }
        let rows: Vec<WidgetNode> = items
            .into_iter()
            .enumerate()
            .map(|(idx, item)| {
                let key = self
                    .semantic_key
                    .as_ref()
                    .and_then(|b| SemanticKey::new(format!("{}/toast-{idx}", b.as_str())).ok());
                WidgetNode::keyed_component(
                    format!("toast-{}", item.id),
                    ToastRow {
                        item,
                        queue: self.queue.clone(),
                        semantic_key: key,
                    },
                )
            })
            .collect();
        let panel = WidgetNode::container(rows).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 6.0,
            })),
            padding: Some(Insets::all(12.0)),
            ..Style::default()
        });
        let overlay_spec = OverlaySpec {
            anchor: ironside_core::component::OverlayAnchor::Viewport,
            placement: ironside_core::component::Placement::new(
                ironside_core::component::PlacementSide::Bottom,
                ironside_core::component::PlacementAlign::End,
            )
            .with_offset(16.0),
            modal: false,
            pass_through: false,
            dismiss: ironside_core::component::DismissPolicy::none(),
            ..OverlaySpec::default()
        };
        WidgetNode::container(vec![WidgetNode::overlay(overlay_spec, panel)])
    }
}

/// Compact pill status [`Badge`].
pub struct Badge {
    label: String,
    tone: Tone,
}

impl Badge {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            tone: Tone::Neutral,
        }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

impl Component for Badge {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let (bg, fg) = match self.tone {
            Tone::Neutral => (tokens.surface_control, tokens.text_primary),
            Tone::Info => (tokens.accent_primary, tokens.text_on_accent),
            Tone::Success => (tokens.status_success, tokens.text_on_accent),
            Tone::Warning => (tokens.status_warning, tokens.text_on_accent),
            Tone::Danger => (tokens.status_danger, tokens.text_on_accent),
        };
        WidgetNode::container(vec![WidgetNode::text(self.label.clone()).with_style(
            Style {
                color: Some(fg),
                font_size: Some(12.0),
                font_weight: Some(FontWeight::SemiBold),
                ..Style::empty()
            },
        )])
        .with_style(Style {
            padding: Some(Insets::new(2.0, 8.0, 2.0, 8.0)),
            background_color: Some(bg),
            corner_radius: Some(10.0),
            ..Style::default()
        })
    }
}

/// Elevated themed [`Card`] container with optional title header.
pub struct Card {
    title: Option<String>,
    body: Rc<dyn Fn(&mut BuildContext) -> WidgetNode>,
}

impl Card {
    pub fn new(body: impl Fn(&mut BuildContext) -> WidgetNode + 'static) -> Self {
        Self {
            title: None,
            body: Rc::new(body),
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
}

impl Component for Card {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let mut children = Vec::new();
        if let Some(title) = &self.title {
            children.push(WidgetNode::text(title.clone()).with_style(Style {
                color: Some(tokens.text_title),
                font_size: Some(15.0),
                font_weight: Some(FontWeight::Bold),
                ..Style::empty()
            }));
        }
        children.push((self.body)(ctx));
        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            padding: Some(Insets::all(12.0)),
            background_color: Some(tokens.surface_panel),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(8.0),
            ..Style::default()
        })
    }
}

/// Horizontal or vertical hairline [`Divider`].
pub struct Divider {
    vertical: bool,
    thickness: f32,
}

impl Divider {
    pub fn horizontal() -> Self {
        Self {
            vertical: false,
            thickness: 1.0,
        }
    }

    pub fn vertical() -> Self {
        Self {
            vertical: true,
            thickness: 1.0,
        }
    }
}

impl Component for Divider {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        WidgetNode::container(Vec::new()).with_style(Style {
            width: self.vertical.then_some(self.thickness),
            height: (!self.vertical).then_some(self.thickness),
            background_color: Some(tokens.border_normal),
            ..Style::default()
        })
    }
}

/// Indeterminate spinning progress indicator wrapping [`CircularProgress`].
pub struct Spinner {
    size: f32,
    phase: f32,
    label: Option<String>,
}

impl Spinner {
    pub fn new(phase: f32) -> Self {
        Self {
            size: 24.0,
            phase: if phase.is_finite() {
                phase.rem_euclid(1.0)
            } else {
                0.25
            },
            label: None,
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size.max(8.0);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl Component for Spinner {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut ring = CircularProgress::new(0.25 + (self.phase * 0.5).min(0.5)).size(self.size);
        if let Some(label) = &self.label {
            ring = ring.label(label.clone());
        }
        WidgetNode::component(ring)
    }
}
