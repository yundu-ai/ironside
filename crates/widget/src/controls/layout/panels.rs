//! Interactive layout and searchable form controls: [`SplitPane`], [`Accordion`], and [`ComboBox`].

use std::collections::BTreeSet;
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
use ironside_engine::runtime::{release_pointer_capture, request_pointer_capture};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

type NodeBuilder = Rc<dyn Fn(&mut BuildContext) -> WidgetNode>;

/// Split axis for [`SplitPane`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplitDirection {
    #[default]
    Horizontal,
    Vertical,
}

/// Interactive resizable [`SplitPane`] with draggable sash and keyboard arrow resizing.
pub struct SplitPane {
    direction: SplitDirection,
    ratio: Signal<f32>,
    dragging: Signal<bool>,
    min_ratio: f32,
    max_ratio: f32,
    total_size: f32,
    first: NodeBuilder,
    second: NodeBuilder,
}

impl SplitPane {
    pub fn new(
        direction: SplitDirection,
        ratio: Signal<f32>,
        total_size: f32,
        first: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
        second: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        Self {
            direction,
            ratio,
            dragging: Signal::new(false),
            min_ratio: 0.15,
            max_ratio: 0.85,
            total_size: total_size.max(80.0),
            first: Rc::new(first),
            second: Rc::new(second),
        }
    }

    pub fn bounds(mut self, min_ratio: f32, max_ratio: f32) -> Self {
        self.min_ratio = min_ratio.clamp(0.05, 0.9);
        self.max_ratio = max_ratio.clamp(self.min_ratio + 0.05, 0.95);
        self
    }
}

impl Component for SplitPane {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let widget_id = ctx.widget_id();
        let ratio_sig = self.ratio;
        let dragging_sig = self.dragging;
        let dir = self.direction;
        let min_r = self.min_ratio;
        let max_r = self.max_ratio;
        let total = self.total_size;

        ctx.on_event(move |event| match event {
            Event::Pointer(p) => {
                let axis_pos = match dir {
                    SplitDirection::Horizontal => p.local_position().0,
                    SplitDirection::Vertical => p.local_position().1,
                };
                let cur_split = ratio_sig.get().clamp(min_r, max_r) * total;
                match p.kind {
                    PointerEventKind::Down if p.button == PointerButton::Left => {
                        if (axis_pos - cur_split).abs() <= 10.0 {
                            dragging_sig.set(true);
                            request_pointer_capture(p.pointer_id, widget_id);
                            EventPropagation::Stop
                        } else {
                            EventPropagation::Continue
                        }
                    }
                    PointerEventKind::Move if dragging_sig.get() => {
                        ratio_sig.set((axis_pos / total).clamp(min_r, max_r));
                        EventPropagation::Stop
                    }
                    PointerEventKind::Up | PointerEventKind::Cancel if dragging_sig.get() => {
                        dragging_sig.set(false);
                        release_pointer_capture(p.pointer_id);
                        EventPropagation::Stop
                    }
                    _ => EventPropagation::Continue,
                }
            }
            Event::Keyboard(k) => {
                let cur = ratio_sig.get().clamp(min_r, max_r);
                let delta = match (dir, &k.key) {
                    (SplitDirection::Horizontal, Key::ArrowRight)
                    | (SplitDirection::Vertical, Key::ArrowDown) => 0.05,
                    (SplitDirection::Horizontal, Key::ArrowLeft)
                    | (SplitDirection::Vertical, Key::ArrowUp) => -0.05,
                    _ => return EventPropagation::Continue,
                };
                ratio_sig.set((cur + delta).clamp(min_r, max_r));
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let tokens = current_theme_tokens();
        let ratio = self.ratio.get().clamp(self.min_ratio, self.max_ratio);
        let sash_thickness = 6.0;
        let usable = (self.total_size - sash_thickness).max(20.0);
        let first_span = usable * ratio;
        let second_span = usable - first_span;

        let (flex_dir, sash_cursor, first_style, second_style, sash_style) = match self.direction {
            SplitDirection::Horizontal => (
                FlexDirection::Row,
                CursorShape::ColResize,
                Style {
                    width: Some(first_span),
                    ..Style::default()
                },
                Style {
                    width: Some(second_span),
                    ..Style::default()
                },
                Style {
                    width: Some(sash_thickness),
                    background_color: Some(tokens.border_normal),
                    cursor: Some(CursorShape::ColResize),
                    ..Style::default()
                },
            ),
            SplitDirection::Vertical => (
                FlexDirection::Column,
                CursorShape::RowResize,
                Style {
                    height: Some(first_span),
                    ..Style::default()
                },
                Style {
                    height: Some(second_span),
                    ..Style::default()
                },
                Style {
                    height: Some(sash_thickness),
                    background_color: Some(tokens.border_normal),
                    cursor: Some(CursorShape::RowResize),
                    ..Style::default()
                },
            ),
        };
        let _ = sash_cursor;

        WidgetNode::container(vec![
            WidgetNode::container(vec![(self.first)(ctx)]).with_style(first_style),
            WidgetNode::container(Vec::new()).with_style(sash_style),
            WidgetNode::container(vec![(self.second)(ctx)]).with_style(second_style),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: flex_dir,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 0.0,
            })),
            width: (self.direction == SplitDirection::Horizontal).then_some(self.total_size),
            height: (self.direction == SplitDirection::Vertical).then_some(self.total_size),
            ..Style::default()
        })
    }
}

/// Single collapsible section inside an [`Accordion`].
#[derive(Clone)]
pub struct AccordionSection {
    pub id: String,
    pub title: String,
    content: NodeBuilder,
}

impl AccordionSection {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        content: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            content: Rc::new(content),
        }
    }
}

struct AccordionHeader {
    id: String,
    title: String,
    expanded: bool,
    allow_multiple: bool,
    open_ids: Signal<BTreeSet<String>>,
    semantic_key: Option<SemanticKey>,
}

impl Component for AccordionHeader {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let id = self.id.clone();
        let allow_multiple = self.allow_multiple;
        let open_ids = self.open_ids;
        ctx.on_event(move |event| {
            let toggle = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => {
                    matches!(k.key, Key::Enter | Key::Space)
                        || matches!(&k.key, Key::Character(c) if c == " ")
                }
                _ => false,
            };
            if toggle {
                let mut set = open_ids.get();
                if !set.remove(&id) {
                    if !allow_multiple {
                        set.clear();
                    }
                    set.insert(id.clone());
                }
                open_ids.set(set);
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let chevron = if self.expanded { "▾" } else { "▸" };
        let mut node = WidgetNode::container(vec![
            WidgetNode::text(format!("{chevron} {}", self.title)).with_style(Style {
                color: Some(tokens.text_title),
                font_weight: Some(FontWeight::SemiBold),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            padding: Some(Insets::new(6.0, 10.0, 6.0, 10.0)),
            background_color: Some(tokens.surface_control),
            corner_radius: Some(4.0),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Button)
                    .with_label(self.title.clone())
                    .with_state(SemanticState {
                        expanded: Some(self.expanded),
                        ..SemanticState::default()
                    }),
            );
        }
        node
    }
}

/// Collapsible [`Accordion`] supporting single-section or multi-section expansion.
pub struct Accordion {
    sections: Vec<AccordionSection>,
    open_ids: Signal<BTreeSet<String>>,
    allow_multiple: bool,
    semantic_key: Option<SemanticKey>,
}

impl Accordion {
    pub fn new(sections: Vec<AccordionSection>, open_ids: Signal<BTreeSet<String>>) -> Self {
        Self {
            sections,
            open_ids,
            allow_multiple: true,
            semantic_key: None,
        }
    }

    pub fn allow_multiple(mut self, allow: bool) -> Self {
        self.allow_multiple = allow;
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for Accordion {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let open_set = self.open_ids.get();
        let mut children = Vec::with_capacity(self.sections.len() * 2);

        for (idx, sec) in self.sections.iter().enumerate() {
            let expanded = open_set.contains(&sec.id);
            let hdr_key = self
                .semantic_key
                .as_ref()
                .and_then(|b| SemanticKey::new(format!("{}/sec-{idx}", b.as_str())).ok());
            children.push(WidgetNode::keyed_component(
                format!("acc-hdr-{}", sec.id),
                AccordionHeader {
                    id: sec.id.clone(),
                    title: sec.title.clone(),
                    expanded,
                    allow_multiple: self.allow_multiple,
                    open_ids: self.open_ids,
                    semantic_key: hdr_key,
                },
            ));
            if expanded {
                children.push(
                    WidgetNode::container(vec![(sec.content)(ctx)]).with_style(Style {
                        padding: Some(Insets::all(10.0)),
                        background_color: Some(tokens.surface_panel),
                        border: Some(Border {
                            width: 1.0,
                            color: tokens.border_normal,
                            style: BorderStyle::Solid,
                        }),
                        corner_radius: Some(4.0),
                        ..Style::default()
                    }),
                );
            }
        }

        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 4.0,
            })),
            ..Style::default()
        })
    }
}
