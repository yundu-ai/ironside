//! Interactive 120Hz `My shelf` Coverflow carousel view for Daypulse.

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerButton, PointerEventKind, WidgetNode,
};
use ironside_core::geometry::Transform;
use ironside_core::style::{Color, StackAlign};
use ironside_engine::runtime::{release_pointer_capture, request_pointer_capture};
use ironside_reactivity::Signal;
use ironside_widget::ergonomics::{block, comp};
use ironside_widget::{StyledNode, col, row, stack, text};
use serde_json::json;

use super::super::bridge::DaypulseContext;
use super::super::chrome::tap_pill;
use super::super::model::{DaypulseState, HobbyCategory};

struct InteractiveShelfDeck {
    ctx: DaypulseContext,
}

impl Component for InteractiveShelfDeck {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let drag_start_x = ctx.use_state("shelf_drag_x", || Signal::new(None::<f32>));
        let last_x = ctx.use_state("shelf_last_x", || Signal::new(0.0_f32));
        let last_dx = ctx.use_state("shelf_last_dx", || Signal::new(0.0_f32));

        let deck_id = ctx.widget_id();
        let bridge = self.ctx.clone();
        ctx.on_event(move |ev: &Event| match ev {
            Event::Pointer(p)
                if p.kind == PointerEventKind::Down && p.button == PointerButton::Left =>
            {
                request_pointer_capture(p.pointer_id, deck_id);
                drag_start_x.set(Some(p.position.0));
                last_x.set(p.position.0);
                last_dx.set(0.0);
                EventPropagation::Stop
            }
            Event::Pointer(p) if p.kind == PointerEventKind::Move => {
                if drag_start_x.get().is_some() {
                    let dx = p.position.0 - last_x.get();
                    last_x.set(p.position.0);
                    last_dx.set(dx);
                    bridge.mutate_ephemeral(|s| {
                        let now = s.anim_clock_ms;
                        s.shelf_carousel.drag_by(dx, 240.0, now);
                    });
                    return EventPropagation::Stop;
                }
                EventPropagation::Continue
            }
            Event::Pointer(p)
                if matches!(p.kind, PointerEventKind::Up | PointerEventKind::Cancel) =>
            {
                if drag_start_x.get().is_some() {
                    release_pointer_capture(p.pointer_id);
                    drag_start_x.set(None);
                    let velocity = (last_dx.get() * 60.0).clamp(-1200.0, 1200.0);
                    let active = bridge.snapshot().shelf_carousel.active_index();
                    bridge.dispatch_human(
                        "daypulse.select_shelf_card",
                        json!({ "index": active, "release_velocity": velocity }),
                    );
                    bridge.pump_animations();
                    return EventPropagation::Stop;
                }
                EventPropagation::Continue
            }
            _ => EventPropagation::Continue,
        });

        let state = self.ctx.snapshot();
        let mut ordered: Vec<(usize, i32)> = (0..HobbyCategory::ALL.len())
            .map(|idx| (idx, state.shelf_carousel.card_pose(idx).z_order))
            .collect();
        ordered.sort_by_key(|&(_, z)| z);

        let cards: Vec<WidgetNode> = ordered
            .into_iter()
            .map(|(idx, _)| {
                let cat = HobbyCategory::ALL[idx];
                let pose = state.shelf_carousel.card_pose(idx);
                let count = state.sessions.iter().filter(|s| s.category == cat).count();
                let mins: u32 = state
                    .sessions
                    .iter()
                    .filter(|s| s.category == cat)
                    .map(|s| s.duration_min)
                    .sum();
                let tx = pose.offset_x_ratio * 245.0;
                let ty = (1.0 - pose.scale) * 85.0;
                let card_w = (236.0 * pose.scale).round();
                let card_h = (224.0 * pose.scale).round();
                let fg = cat.text_on_accent();

                let footer = row([
                    text(state.format_session_count(count))
                        .color(fg)
                        .text_size(13.0)
                        .medium()
                        .min_w(88.0)
                        .shrink(0.0),
                    text(DaypulseState::format_duration(mins))
                        .color(fg)
                        .text_size(13.0)
                        .bold()
                        .shrink(0.0),
                ])
                .justify_between()
                .items_center()
                .w_full();

                col([
                    text(format!("{} ↗", cat.volume_label()))
                        .color(fg)
                        .text_size(12.0)
                        .bold(),
                    text(cat.label()).color(fg).text_size(30.0).bold(),
                    footer,
                ])
                .justify_between()
                .gap(10.0)
                .bg(cat.accent_color())
                .rounded(24.0)
                .p(20.0)
                .w(card_w)
                .min_w(card_w)
                .h(card_h)
                .shrink(0.0)
                .opacity(pose.opacity)
                .transform(Transform::translate(tx, ty))
                .relative()
            })
            .collect();

        stack(cards)
            .stack_align(StackAlign::Center)
            .w_full()
            .h(244.0)
            .overflow_hidden()
            .shrink(0.0)
    }
}

pub(super) fn build_shelf_carousel(
    state: &DaypulseState,
    ink: Color,
    sub_ink: Color,
    card_muted: Color,
    pill_bg: Color,
    ctx: DaypulseContext,
) -> WidgetNode {
    let active_idx = state.shelf_carousel.active_index();
    let active_cat = HobbyCategory::ALL[active_idx];

    let prev_ctx = ctx.clone();
    let next_ctx = ctx.clone();
    let mut dots = vec![tap_pill("<", card_muted, ink, move || {
        let next = prev_ctx
            .snapshot()
            .shelf_carousel
            .active_index()
            .saturating_sub(1);
        prev_ctx.dispatch_human("daypulse.select_shelf_card", json!({ "index": next }));
        prev_ctx.pump_animations();
    })];

    for idx in 0..HobbyCategory::ALL.len() {
        let w = state.shelf_carousel.pagination_dot_width(idx);
        let proximity =
            (1.0 - (idx as f32 - state.shelf_carousel.position()).abs()).clamp(0.0, 1.0);
        dots.push(
            block()
                .bg(if proximity > 0.5 { pill_bg } else { sub_ink })
                .rounded(4.0)
                .size(w, 6.0),
        );
    }

    dots.push(tap_pill(">", card_muted, ink, move || {
        let next = (next_ctx.snapshot().shelf_carousel.active_index() + 1)
            .min(HobbyCategory::ALL.len() - 1);
        next_ctx.dispatch_human("daypulse.select_shelf_card", json!({ "index": next }));
        next_ctx.pump_animations();
    }));

    let pager = row(dots).gap(8.0).justify_center().items_center();

    let mut collection_rows = vec![text("In this collection").color(ink).text_size(16.0).bold()];
    for entry in state.sessions.iter().filter(|s| s.category == active_cat) {
        collection_rows.push(
            row([
                text(entry.title.clone()).color(ink).text_size(14.0).bold(),
                text(DaypulseState::format_duration(entry.duration_min))
                    .color(sub_ink)
                    .text_size(13.0),
            ])
            .justify_between()
            .items_center()
            .bg(card_muted)
            .rounded(14.0)
            .px(14.0)
            .py(12.0)
            .w_full()
            .shrink(0.0),
        );
    }

    col([
        text("My shelf").color(ink).text_size(26.0).bold(),
        comp(InteractiveShelfDeck { ctx }),
        pager,
        col(collection_rows).gap(8.0).items_stretch().w_full(),
    ])
    .gap(14.0)
    .shrink(0.0)
}
