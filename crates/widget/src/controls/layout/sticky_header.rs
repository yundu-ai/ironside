//! Sectioned scroll list with a pinned sticky header overlay: [`StickySection`] and
//! [`StickyHeaderList`].

use std::cell::RefCell;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{
    Border, BorderSides, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow,
    Position, StackAlign, StackLayout, Style,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

const DEFAULT_ESTIMATED_ITEM_HEIGHT: f32 = 44.0;
const DEFAULT_VIEWPORT_HEIGHT: f32 = 480.0;

/// Single section inside a [`StickyHeaderList`], pairing a header with its body items.
pub struct StickySection {
    /// Stable identifier for this section.
    pub id: String,
    /// Height (in logical pixels) reserved for the section header.
    pub header_height: f32,
    header: Option<WidgetNode>,
    items: Vec<WidgetNode>,
    estimated_item_height: f32,
}

impl StickySection {
    /// Creates a new [`StickySection`] with the given `id`, header node, height, and items.
    pub fn new(
        id: impl Into<String>,
        header: WidgetNode,
        header_height: f32,
        items: Vec<WidgetNode>,
    ) -> Self {
        Self {
            id: id.into(),
            header_height: header_height.max(1.0),
            header: Some(header),
            items,
            estimated_item_height: DEFAULT_ESTIMATED_ITEM_HEIGHT,
        }
    }

    /// Sets the estimated height per item used for sticky offset calculations.
    pub fn estimated_item_height(mut self, height: f32) -> Self {
        self.estimated_item_height = height.max(0.0);
        self
    }

    fn body_height(&self, gap: f32) -> f32 {
        let count = self.items.len();
        if count == 0 {
            0.0
        } else {
            count as f32 * self.estimated_item_height + count.saturating_sub(1) as f32 * gap
        }
    }
}

/// Vertically scrolling sectioned list that pins the active section header at the top edge.
pub struct StickyHeaderList {
    sections: RefCell<Vec<StickySection>>,
    section_metrics: Vec<(f32, f32)>,
    scroll_y: Signal<f32>,
    viewport_height: f32,
    gap: f32,
}

impl StickyHeaderList {
    /// Creates a new [`StickyHeaderList`] driven by `scroll_y`.
    pub fn new(sections: Vec<StickySection>, scroll_y: Signal<f32>) -> Self {
        let gap = 0.0;
        let section_metrics = sections
            .iter()
            .map(|sec| (sec.header_height, sec.body_height(gap)))
            .collect();
        Self {
            sections: RefCell::new(sections),
            section_metrics,
            scroll_y,
            viewport_height: DEFAULT_VIEWPORT_HEIGHT,
            gap,
        }
    }

    /// Sets the visible viewport height (in logical pixels) of the list container.
    pub fn viewport_height(mut self, height: f32) -> Self {
        self.viewport_height = height.max(1.0);
        self
    }

    /// Sets the vertical spacing (in logical pixels) between sections and items.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self.section_metrics = self
            .sections
            .borrow()
            .iter()
            .map(|sec| (sec.header_height, sec.body_height(self.gap)))
            .collect();
        self
    }

    /// Returns the index of the section whose header should be pinned at `scroll_y`.
    ///
    /// Returns `None` when `scroll_y <= 0.0`, when there are no sections, or when scrolled past
    /// the last section.
    pub fn active_sticky_section_index(&self, scroll_y: f32) -> Option<usize> {
        if scroll_y <= 0.0 || self.section_metrics.is_empty() {
            return None;
        }
        let gap = self.gap.max(0.0);
        let mut offset = 0.0_f32;
        for (idx, &(header_h, body_h)) in self.section_metrics.iter().enumerate() {
            let section_span = header_h + body_h;
            let section_end = offset + section_span;
            if scroll_y >= offset && scroll_y < section_end {
                return Some(idx);
            }
            offset = section_end + gap;
        }
        None
    }
}

impl Component for StickyHeaderList {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let scroll = self.scroll_y.get();
        let active_idx = self.active_sticky_section_index(scroll);
        let tokens = current_theme_tokens();
        let gap = self.gap.max(0.0);
        let mut sections = std::mem::take(&mut *self.sections.borrow_mut());

        let mut list_children = Vec::with_capacity(sections.len() * 2);
        let mut pinned_overlay: Option<(WidgetNode, f32)> = None;

        for (idx, section) in sections.iter_mut().enumerate() {
            let header_h = section.header_height.max(1.0);
            let is_active = active_idx == Some(idx);
            let header_node = section.header.take().unwrap_or_else(WidgetNode::empty);

            if is_active {
                pinned_overlay = Some((header_node, header_h));
                list_children.push(WidgetNode::empty().with_style(Style {
                    height: Some(header_h),
                    ..Style::default()
                }));
            } else {
                list_children.push(WidgetNode::container(vec![header_node]).with_style(Style {
                    height: Some(header_h),
                    background_color: Some(tokens.surface_panel),
                    border_sides: Some(BorderSides {
                        top: None,
                        right: None,
                        bottom: Some(Border {
                            width: 1.0,
                            color: tokens.border_normal,
                            style: BorderStyle::Solid,
                        }),
                        left: None,
                    }),
                    ..Style::default()
                }));
            }

            let items = std::mem::take(&mut section.items);
            if !items.is_empty() {
                list_children.push(WidgetNode::container(items).with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Column,
                        main_align: FlexAlign::Start,
                        cross_align: FlexAlign::Stretch,
                        gap,
                    })),
                    ..Style::default()
                }));
            }
        }

        let scroll_list = WidgetNode::container(list_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap,
            })),
            height: Some(self.viewport_height),
            overflow_y: Some(Overflow::Scroll),
            ..Style::default()
        });

        let mut layers = vec![scroll_list];
        if let Some((header_node, header_h)) = pinned_overlay {
            layers.push(WidgetNode::container(vec![header_node]).with_style(Style {
                position: Some(Position::Absolute),
                inset: Some(Insets::new(Some(0.0), Some(0.0), None, Some(0.0))),
                height: Some(header_h),
                z_index: Some(10),
                background_color: Some(tokens.surface_panel),
                border_sides: Some(BorderSides {
                    top: None,
                    right: None,
                    bottom: Some(Border {
                        width: 1.0,
                        color: tokens.border_normal,
                        style: BorderStyle::Solid,
                    }),
                    left: None,
                }),
                ..Style::default()
            }));
        }

        WidgetNode::container(layers).with_style(Style {
            layout: Some(LayoutMode::Stack(StackLayout {
                align: StackAlign::TopStart,
            })),
            height: Some(self.viewport_height),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        })
    }
}

/// Pins a header above an independently scrolling viewport that fills the remaining space.
/// The header scrolls internally when it exceeds the given percentage of the host height.
pub fn pinned_header(
    header: WidgetNode,
    scroll_viewport: WidgetNode,
    max_header_percent: f32,
) -> WidgetNode {
    let header = header.merge_style(Style {
        flex_shrink: Some(0.0),
        max_height_percent: Some(max_header_percent.clamp(0.0, 100.0)),
        overflow_y: Some(Overflow::Auto),
        ..Style::empty()
    });
    WidgetNode::container(vec![header, scroll_viewport]).with_style(Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Column,
            cross_align: FlexAlign::Stretch,
            ..Default::default()
        })),
        flex_grow: Some(1.0),
        min_height: Some(0.0),
        width_percent: Some(100.0),
        height_percent: Some(100.0),
        ..Style::empty()
    })
}
