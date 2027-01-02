//! Elastic log-session composer sheet combining GPU-drawn hobby chips with real `.native()`
//! controls (`TextInput`, `NumberInput`, `DatePicker`, `Switch`) per ADR-0041.
//!
//! All user edits and submissions flow through [`DaypulseContext::dispatch_human`] into the
//! unified [`ironside_kernel::AgentKernel`].

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerButton, PointerEventKind, WidgetNode,
};
use ironside_core::geometry::{Insets, Transform};
use ironside_core::native_control::{KeyboardKind, ReturnKeyKind};
use ironside_core::semantic::SemanticKey;
use ironside_core::style::Color;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::ergonomics::{block, comp};
use ironside_widget::{
    DatePicker, NumberInput, SimpleDate, StyledNode, Switch, TextInput, col, row, text,
};
use serde_json::json;

use super::bridge::DaypulseContext;
use super::chrome::{tap_pill, tap_pill_keyed};
use super::model::{DaypulseState, HobbyCategory};

struct NativeSessionForm {
    ctx: DaypulseContext,
    ink: Color,
    card_muted: Color,
    pill_bg: Color,
    pill_fg: Color,
}

impl Component for NativeSessionForm {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let initial = self.ctx.snapshot();
        let title_ed = ctx.use_state("daypulse_native_title", || {
            let mut ed = TextEditor::new();
            ed.text = initial.draft_title.clone();
            ed.cursor_position = ed.text.len();
            Signal::new(ed)
        });
        let duration_sig = ctx.use_state("daypulse_native_duration", || {
            Signal::new(f64::from(initial.draft_duration_min))
        });
        let date_sig = ctx.use_state("daypulse_native_date", || {
            Signal::new(SimpleDate::new(2026, 12, 25))
        });
        let remind_sig = ctx.use_state("daypulse_native_remind", || Signal::new(true));

        let ctx_for_title = self.ctx.clone();
        let ctx_for_submit = self.ctx.clone();
        let title_input = TextInput::new(title_ed)
            .placeholder("Session title...")
            .width(325.0)
            .height(42.0)
            .keyboard_kind(KeyboardKind::Default)
            .return_key(ReturnKeyKind::Done)
            .semantic_key(SemanticKey::new("daypulse/sheet/title").expect("valid key"))
            .label("Session title")
            .on_change(move |val| {
                ctx_for_title.dispatch_human("daypulse.set_draft", json!({ "title": val }));
            })
            .on_submit(move |val| {
                let snap = ctx_for_submit.snapshot();
                ctx_for_submit.dispatch_human(
                    "daypulse.log_session",
                    json!({
                        "category": snap.draft_category.slug(),
                        "title": val,
                        "notes": "Logged via native input",
                        "duration_min": snap.draft_duration_min,
                    }),
                );
                ctx_for_submit.pump_animations();
            })
            .native();

        let ctx_for_dur = self.ctx.clone();
        let duration_input = NumberInput::new(duration_sig, 5.0, 240.0)
            .step(5.0)
            .precision(0)
            .semantic_key(SemanticKey::new("daypulse/sheet/duration").expect("valid key"))
            .label("Minutes")
            .on_change(move |val| {
                let mins = val.round().clamp(5.0, 240.0) as u32;
                ctx_for_dur.dispatch_human("daypulse.set_draft", json!({ "duration_min": mins }));
            })
            .native();

        let date_picker = DatePicker::new(date_sig)
            .width(126.0)
            .semantic_key(SemanticKey::new("daypulse/sheet/date").expect("valid key"))
            .label("Date")
            .native();

        let remind_switch = Switch::new("Remind", remind_sig)
            .semantic_key(SemanticKey::new("daypulse/sheet/remind").expect("valid key"))
            .native();

        let mut cat_chips = Vec::new();
        for cat in HobbyCategory::ALL {
            let cat_ctx = self.ctx.clone();
            let active = initial.draft_category == cat;
            cat_chips.push(tap_pill(
                cat.label(),
                if active {
                    self.pill_bg
                } else {
                    self.card_muted
                },
                if active { self.pill_fg } else { self.ink },
                move || {
                    cat_ctx.dispatch_human("daypulse.set_draft", json!({ "category": cat.slug() }));
                },
            ));
        }

        let mut duration_chips = Vec::new();
        for mins in [15_u32, 30, 45, 60] {
            let chip_ctx = self.ctx.clone();
            let active = initial.draft_duration_min == mins;
            duration_chips.push(tap_pill(
                &format!("{mins}m"),
                if active {
                    self.pill_bg
                } else {
                    self.card_muted
                },
                if active { self.pill_fg } else { self.ink },
                move || {
                    duration_sig.set(f64::from(mins));
                    chip_ctx.dispatch_human("daypulse.set_draft", json!({ "duration_min": mins }));
                },
            ));
        }

        let save_ctx = self.ctx.clone();
        let save_btn = tap_pill_keyed(
            "✓ Log session",
            "daypulse/sheet/submit",
            self.pill_bg,
            self.pill_fg,
            move || {
                let snap = save_ctx.snapshot();
                save_ctx.dispatch_human(
                    "daypulse.log_session",
                    json!({
                        "category": snap.draft_category.slug(),
                        "title": snap.draft_title,
                        "notes": "Logged on device",
                        "duration_min": snap.draft_duration_min,
                    }),
                );
                title_ed.update(|ed| {
                    ed.text.clear();
                    ed.cursor_position = 0;
                    ed.selection_start = 0;
                    ed.selection_end = 0;
                });
                save_ctx.pump_animations();
            },
        );

        let close_ctx = self.ctx.clone();
        let close_btn = tap_pill_keyed(
            "×",
            "daypulse/sheet/close",
            self.card_muted,
            self.ink,
            move || {
                close_ctx.dispatch_human("daypulse.toggle_sheet", json!({ "open": false }));
                close_ctx.pump_animations();
            },
        );

        let accent_fg = initial.draft_category.text_on_accent();

        let grab_handle = row([block()
            .bg(Color::rgba(255, 255, 255, 130))
            .rounded(3.0)
            .size(38.0, 5.0)])
        .justify_center()
        .items_center()
        .w_full();

        let header_row = row([
            text("New session").color(accent_fg).text_size(20.0).bold(),
            close_btn,
        ])
        .justify_between()
        .items_center()
        .w_full();

        let controls_row = row([
            row([
                comp(duration_input),
                text("min").color(accent_fg).text_size(13.0).bold(),
            ])
            .gap(6.0)
            .items_center(),
            comp(date_picker),
        ])
        .gap(10.0)
        .justify_between()
        .items_center()
        .w_full();

        let footer_row = row([
            row([
                text("Daily reminder")
                    .color(accent_fg)
                    .text_size(13.0)
                    .bold(),
                comp(remind_switch),
            ])
            .gap(8.0)
            .items_center(),
            save_btn,
        ])
        .gap(8.0)
        .justify_between()
        .items_center()
        .w_full();

        let p = initial.log_sheet.progress().clamp(0.0, 1.0);
        let slide_y = (1.0 - p) * 460.0;
        let scrim_alpha = (p * 125.0).round() as u8;

        let card = col([
            grab_handle,
            header_row,
            row(cat_chips).gap(6.0).flex_wrap(),
            comp(title_input),
            row(duration_chips).gap(8.0).flex_wrap(),
            controls_row,
            footer_row,
        ])
        .gap(12.0)
        .bg(initial.draft_category.accent_color())
        .rounded(28.0)
        .p_insets(Insets::new(12.0, 20.0, 38.0, 20.0))
        .w_full()
        .shrink(0.0)
        .transform(Transform::translate(0.0, slide_y));

        let scrim_dismiss = comp(ScrimDismissBackdrop {
            ctx: self.ctx.clone(),
        });

        col([scrim_dismiss, card])
            .justify_end()
            .items_stretch()
            .bg(Color::rgba(0, 0, 0, scrim_alpha))
            .absolute()
            .inset_all(0.0)
    }
}

struct ScrimDismissBackdrop {
    ctx: DaypulseContext,
}

impl Component for ScrimDismissBackdrop {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let bridge = self.ctx.clone();
        ctx.on_event(move |ev: &Event| {
            if matches!(
                ev,
                Event::Pointer(p)
                    if p.kind == PointerEventKind::Down && p.button == PointerButton::Left
            ) {
                if bridge.snapshot().log_sheet.is_open() {
                    bridge.dispatch_human("daypulse.toggle_sheet", json!({ "open": false }));
                    bridge.pump_animations();
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        block().grow(1.0).w_full()
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_log_session_sheet(
    _state: &DaypulseState,
    ink: Color,
    _sub_ink: Color,
    card_muted: Color,
    pill_bg: Color,
    pill_fg: Color,
    ctx: DaypulseContext,
) -> WidgetNode {
    comp(NativeSessionForm {
        ctx,
        ink,
        card_muted,
        pill_bg,
        pill_fg,
    })
}
