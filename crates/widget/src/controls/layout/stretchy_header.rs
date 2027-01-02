//! Parallax/overscroll stretchy header layout widget: [`StretchyHeader`].

use std::cell::RefCell;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Transform;
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

const DEFAULT_MAX_STRETCH: f32 = 120.0;

/// Container featuring a hero header that stretches on negative overscroll and collapses smoothly
/// when scrolled upward (`scroll_y > 0.0`).
pub struct StretchyHeader {
    header: RefCell<Option<WidgetNode>>,
    base_height: f32,
    max_stretch: f32,
    min_height: f32,
    content: RefCell<Vec<WidgetNode>>,
    scroll_y: Signal<f32>,
}

impl StretchyHeader {
    /// Creates a new [`StretchyHeader`] driven by `scroll_y`.
    pub fn new(
        header: WidgetNode,
        base_height: f32,
        content: Vec<WidgetNode>,
        scroll_y: Signal<f32>,
    ) -> Self {
        Self {
            header: RefCell::new(Some(header)),
            base_height: base_height.max(1.0),
            max_stretch: DEFAULT_MAX_STRETCH,
            min_height: 0.0,
            content: RefCell::new(content),
            scroll_y,
        }
    }

    /// Sets the maximum extra height (in logical pixels) allowed when pulling downward.
    pub fn max_stretch(mut self, max_stretch: f32) -> Self {
        self.max_stretch = max_stretch.max(0.0);
        self
    }

    /// Sets the minimum collapsed height (in logical pixels) when scrolling upward.
    pub fn min_height(mut self, min_height: f32) -> Self {
        self.min_height = min_height.max(0.0).min(self.base_height);
        self
    }

    /// Computes `(height, scale)` for a stretchy header given `base_height`, `max_stretch`, and
    /// `scroll_y`.
    ///
    /// - Negative `scroll_y` (overscroll pull-down) stretches `height` up to
    ///   `base_height + max_stretch` and returns a uniform `scale > 1.0`.
    /// - Positive `scroll_y` collapses `height` smoothly toward `0.0` with `scale == 1.0`.
    pub fn compute_header_metrics(base_height: f32, max_stretch: f32, scroll_y: f32) -> (f32, f32) {
        let base = base_height.max(1.0);
        let stretch = max_stretch.max(0.0);
        if scroll_y < 0.0 {
            let pull = (-scroll_y).min(stretch);
            let height = base + pull;
            let scale = height / base;
            (height, scale)
        } else {
            let height = (base - scroll_y).max(0.0);
            (height, 1.0)
        }
    }
}

impl Component for StretchyHeader {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let scroll = self.scroll_y.get();
        let tokens = current_theme_tokens();
        let (raw_height, scale) =
            Self::compute_header_metrics(self.base_height, self.max_stretch, scroll);
        let height = if scroll >= 0.0 {
            raw_height.max(self.min_height.max(0.0))
        } else {
            raw_height
        };

        let header_node = self
            .header
            .borrow_mut()
            .take()
            .unwrap_or_else(WidgetNode::empty)
            .with_style(Style {
                transform: Some(Transform::scale(scale, scale)),
                ..Style::default()
            });

        let header_wrapper = WidgetNode::container(vec![header_node]).with_style(Style {
            height: Some(height),
            overflow: Some(Overflow::Clip),
            background_color: Some(tokens.surface_panel),
            ..Style::default()
        });

        let content_items = std::mem::take(&mut *self.content.borrow_mut());
        let content_column = WidgetNode::container(content_items).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 0.0,
            })),
            ..Style::default()
        });

        WidgetNode::container(vec![header_wrapper, content_column]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 0.0,
            })),
            overflow_y: Some(Overflow::Scroll),
            ..Style::default()
        })
    }
}
