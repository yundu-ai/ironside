//! Declarative [`DockWorkspace`] widget rendering a reactive [`DockLayoutState`].

use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_reactivity::Signal;

use crate::ergonomics::{Interactive, StyledNode, col, row, spacer, text};
use crate::theme::current_theme_tokens;

use super::split::{DockSplitContainer, SPLIT_HANDLE_THICKNESS, SplitResizeCallback};
use super::tree::{DockLayoutState, DockNode, DockSplitAxis};

type PanelRenderer = Rc<dyn Fn(&str, &mut BuildContext) -> WidgetNode>;

/// Declarative dockable workspace widget with nested splits, interactive split resize handles,
/// collapsible tab bars, and single-panel maximize mode.
pub struct DockWorkspace {
    state: Signal<DockLayoutState>,
    render_panel: PanelRenderer,
    viewport_size: Option<(f32, f32)>,
    on_split_resize: Option<SplitResizeCallback>,
}

impl DockWorkspace {
    pub fn new(
        state: Signal<DockLayoutState>,
        render_panel: impl Fn(&str, &mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        Self {
            state,
            render_panel: Rc::new(render_panel),
            viewport_size: None,
            on_split_resize: None,
        }
    }

    /// Supplies an explicit workspace viewport size `(width, height)` for exact split-drag math
    /// even when pointer events are dispatched without layout localization.
    pub fn viewport_size(mut self, width: f32, height: f32) -> Self {
        if width.is_finite() && height.is_finite() && width > 20.0 && height > 20.0 {
            self.viewport_size = Some((width, height));
        }
        self
    }

    /// Registers a callback invoked whenever a user resizes a split via drag or keyboard.
    pub fn on_split_resize(mut self, f: impl Fn(&str, f32) + 'static) -> Self {
        self.on_split_resize = Some(Rc::new(f));
        self
    }

    fn render_node(
        &self,
        node: &DockNode,
        size_hint: Option<(f32, f32)>,
        ctx: &mut BuildContext,
    ) -> WidgetNode {
        let tokens = current_theme_tokens();
        match node {
            DockNode::Tabs {
                group_id,
                tabs,
                active_index,
                collapsed,
            } => {
                let mut tab_bar_items = Vec::with_capacity(tabs.len() + 2);
                for (i, tab) in tabs.iter().enumerate() {
                    let is_active = i == *active_index;
                    let sig = self.state;
                    let gid = group_id.clone();
                    let pid = tab.id.clone();
                    let bg = if is_active {
                        tokens.accent_primary
                    } else {
                        tokens.surface_control
                    };
                    let fg = if is_active {
                        tokens.text_on_accent
                    } else {
                        tokens.text_primary
                    };
                    let btn = Interactive::new(
                        text(tab.title.clone())
                            .font_size(12.0)
                            .text_color(fg)
                            .bg(bg)
                            .px(10.0)
                            .py(5.0)
                            .rounded(5.0)
                            .style_with(
                                ironside_core::style::Style::empty().cursor(CursorShape::Pointer),
                            )
                            .semantics(
                                WidgetSemantics::new(
                                    SemanticKey::new(format!("dock/tab/{}", tab.id))
                                        .unwrap_or_else(|_| {
                                            SemanticKey::new("dock/tab/item").unwrap()
                                        }),
                                    SemanticRole::Tab,
                                )
                                .with_label(tab.title.clone()),
                            ),
                    )
                    .focusable(true)
                    .on_click(move || {
                        sig.update(|s| {
                            s.focus_tab(&gid, &pid);
                        });
                    })
                    .into_node();
                    tab_bar_items.push(btn);
                }

                let collapse_sig = self.state;
                let gid_col = group_id.clone();
                tab_bar_items.push(spacer());
                tab_bar_items.push(
                    Interactive::new(
                        text(if *collapsed { "+" } else { "−" })
                            .muted()
                            .px(6.0)
                            .py(4.0),
                    )
                    .focusable(true)
                    .on_click(move || {
                        collapse_sig.update(|s| {
                            s.toggle_collapse(&gid_col);
                        });
                    })
                    .into_node(),
                );

                let tab_bar = row(tab_bar_items)
                    .items_center()
                    .gap(4.0)
                    .p(6.0)
                    .bg(tokens.surface_panel);

                if *collapsed {
                    return col([tab_bar])
                        .border(1.0, tokens.border_normal)
                        .rounded(6.0);
                }

                let body = tabs
                    .get(*active_index)
                    .map(|t| (self.render_panel)(&t.id, ctx))
                    .unwrap_or_else(|| text("Empty group").muted())
                    .grow(1.0)
                    .p(8.0);

                col([tab_bar, body])
                    .surface()
                    .border(1.0, tokens.border_normal)
                    .rounded(6.0)
                    .grow(1.0)
            }
            DockNode::Split {
                split_id,
                axis,
                ratio,
                first,
                second,
            } => {
                let (known_span, first_hint, second_hint) = match (size_hint, axis) {
                    (Some((w, h)), DockSplitAxis::Horizontal) => {
                        let usable = (w - SPLIT_HANDLE_THICKNESS).max(20.0);
                        (
                            Some(usable),
                            Some((usable * *ratio, h)),
                            Some((usable * (1.0 - *ratio), h)),
                        )
                    }
                    (Some((w, h)), DockSplitAxis::Vertical) => {
                        let usable = (h - SPLIT_HANDLE_THICKNESS).max(20.0);
                        (
                            Some(usable),
                            Some((w, usable * *ratio)),
                            Some((w, usable * (1.0 - *ratio))),
                        )
                    }
                    (None, _) => (None, None, None),
                };
                let first_node = self.render_node(first, first_hint, ctx);
                let second_node = self.render_node(second, second_hint, ctx);
                WidgetNode::keyed_component(
                    format!("dock-split-{split_id}"),
                    DockSplitContainer {
                        split_id: split_id.clone(),
                        axis: *axis,
                        ratio: *ratio,
                        known_span,
                        state: self.state,
                        on_resize: self.on_split_resize.clone(),
                        first_node: RefCell::new(Some(first_node)),
                        second_node: RefCell::new(Some(second_node)),
                    },
                )
            }
        }
    }
}

impl Component for DockWorkspace {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let state = self.state.get();
        if let Some(max_id) = &state.maximized_panel {
            let sig = self.state;
            let pid = max_id.clone();
            let restore = Interactive::new(text("Restore").body().px(8.0).py(4.0))
                .focusable(true)
                .on_click(move || {
                    sig.update(|s| {
                        s.toggle_maximize(&pid);
                    });
                })
                .into_node();
            let bar = row([text(max_id.clone()).title_md(), spacer(), restore])
                .items_center()
                .p(8.0);
            let body = (self.render_panel)(max_id, ctx).grow(1.0).p(8.0);
            return col([bar, body]).surface().grow(1.0);
        }
        WidgetNode::container(vec![self.render_node(&state.root, self.viewport_size, ctx)])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Stretch,
                    gap: 0.0,
                })),
                flex_grow: Some(1.0),
                min_width: Some(0.0),
                min_height: Some(0.0),
                ..Style::default()
            })
    }
}
