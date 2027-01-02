//! Floating bottom pill navigation bar and tactile pill button component for Daypulse.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerButton, PointerEventKind, WidgetNode,
};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::Color;
use ironside_widget::ergonomics::comp;
use ironside_widget::{StyledNode, row, text};
use serde_json::json;

use super::bridge::DaypulseContext;
use super::model::{DaypulseState, DaypulseTab};

pub(super) struct TapPill {
    label: String,
    bg: Color,
    fg: Color,
    semantic_key: Option<SemanticKey>,
    on_tap: Rc<dyn Fn()>,
}

impl TapPill {
    pub(super) fn node(
        label: impl Into<String>,
        bg: Color,
        fg: Color,
        semantic_key: Option<&str>,
        on_tap: impl Fn() + 'static,
    ) -> WidgetNode {
        let key = semantic_key.and_then(|k| SemanticKey::new(k).ok());
        comp(Self {
            label: label.into(),
            bg,
            fg,
            semantic_key: key,
            on_tap: Rc::new(on_tap),
        })
    }
}

impl Component for TapPill {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let on_tap = Rc::clone(&self.on_tap);
        ctx.on_event(move |ev: &Event| {
            if matches!(
                ev,
                Event::Pointer(p)
                    if p.kind == PointerEventKind::Down && p.button == PointerButton::Left
            ) {
                on_tap();
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        let pill = row([text(self.label.clone())
            .color(self.fg)
            .text_size(13.0)
            .bold()])
        .bg(self.bg)
        .rounded(18.0)
        .px(14.0)
        .py(8.0)
        .shrink(0.0)
        .cursor_pointer();
        if let Some(key) = &self.semantic_key {
            pill.semantic(key.clone(), SemanticRole::Button, self.label.clone())
        } else {
            pill
        }
    }
}

pub(super) fn tap_pill(
    label: &str,
    bg: Color,
    fg: Color,
    on_tap: impl Fn() + 'static,
) -> WidgetNode {
    TapPill::node(label, bg, fg, None, on_tap)
}

pub(super) fn tap_pill_keyed(
    label: &str,
    key: &str,
    bg: Color,
    fg: Color,
    on_tap: impl Fn() + 'static,
) -> WidgetNode {
    TapPill::node(label, bg, fg, Some(key), on_tap)
}

pub(super) fn build_floating_bottom_bar(
    state: &DaypulseState,
    card_muted: Color,
    ink: Color,
    pill_bg: Color,
    pill_fg: Color,
    ctx: DaypulseContext,
) -> WidgetNode {
    let c1 = ctx.clone();
    let c2 = ctx.clone();
    let c3 = ctx.clone();
    let c4 = ctx;

    let dock_bg = if ink.r < 128 {
        Color::rgb(255, 255, 255)
    } else {
        Color::rgb(28, 34, 46)
    };
    let dock_border = if ink.r < 128 {
        Color::rgba(17, 17, 17, 28)
    } else {
        Color::rgba(255, 255, 255, 34)
    };

    let tab_colors = |tab: DaypulseTab| {
        if state.active_tab == tab {
            (pill_bg, pill_fg)
        } else {
            (card_muted, ink)
        }
    };
    let (today_bg, today_fg) = tab_colors(DaypulseTab::Today);
    let (shelf_bg, shelf_fg) = tab_colors(DaypulseTab::MyShelf);
    let (hist_bg, hist_fg) = tab_colors(DaypulseTab::History);

    row([
        tap_pill_keyed(
            "Today",
            "daypulse/nav/today",
            today_bg,
            today_fg,
            move || {
                c1.dispatch_human("daypulse.switch_tab", json!({ "tab": "today" }));
                c1.pump_animations();
            },
        ),
        tap_pill_keyed("+", "daypulse/nav/sheet", pill_bg, pill_fg, move || {
            c2.dispatch_human("daypulse.toggle_sheet", json!({}));
            c2.pump_animations();
        }),
        tap_pill_keyed(
            "My shelf",
            "daypulse/nav/my_shelf",
            shelf_bg,
            shelf_fg,
            move || {
                c3.dispatch_human("daypulse.switch_tab", json!({ "tab": "my_shelf" }));
                c3.pump_animations();
            },
        ),
        tap_pill_keyed("10k", "daypulse/nav/history", hist_bg, hist_fg, move || {
            c4.dispatch_human("daypulse.switch_tab", json!({ "tab": "history" }));
            c4.pump_animations();
        }),
    ])
    .gap(8.0)
    .justify_between()
    .items_center()
    .bg(dock_bg)
    .border(1.0, dock_border)
    .rounded(30.0)
    .px(12.0)
    .py(8.0)
    .w_full()
    .shrink(0.0)
}
