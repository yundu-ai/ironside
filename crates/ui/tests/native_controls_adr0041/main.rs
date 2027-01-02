//! End-to-end headless verification suite for ADR-0041:
//! - Unified 6-control `.native()` opt-in vs default GPU rendering & inbound event round-trip
//! - Monotonic `sync_revision` echo suppression & external/Agent mutation propagation
//! - Real modal & non-modal `WidgetNode::overlay` occlusion hide/blur/restore
//! - `overflow-y: auto` / `overflow-x: auto` / `overflow: clip` exact `PushClip` bounds
//! - Mobile touch scroll routing preserving Safe Area & fixed bottom TabBar
//! - Daypulse `My shelf` / `In this collection` / `New session` `.native()` form + Layer B C-FFI

use std::ffi::CStr;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Rect;
use ironside_core::native_control::{KeyboardKind, ReturnKeyKind};
use ironside_core::style::{FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_core::text::TextEditor;
use ironside_core::types::WidgetId;
use ironside_platform::NativeControlState;
use ironside_reactivity::Signal;
use ironside_ui::app_controller::AppController;
use ironside_ui::mobile_bridge::{
    IronsideAppHandle, ironside_app_export_native_controls_json, ironside_string_free,
};
use ironside_widget::{
    DatePicker, NumberInput, Select, SelectOption, SimpleDate, Switch, TextInput, TextInputMode,
};

mod controls_sync;
mod daypulse_cffi;
mod overlay_and_scroll;
mod remount_lease;

pub(crate) struct AllSixForm {
    pub(crate) use_native: bool,
    pub(crate) email: Signal<TextEditor>,
    pub(crate) submitted: Signal<String>,
    pub(crate) password: Signal<TextEditor>,
    pub(crate) amount: Signal<f64>,
    pub(crate) notes: Signal<TextEditor>,
    pub(crate) date: Signal<SimpleDate>,
    pub(crate) category: Signal<String>,
    pub(crate) remind: Signal<bool>,
}

impl Component for AllSixForm {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let sub_sig = self.submitted;
        let mut email = TextInput::new(self.email)
            .placeholder("Email")
            .keyboard_kind(KeyboardKind::Email)
            .return_key(ReturnKeyKind::Send)
            .on_submit(move |v| sub_sig.set(v.to_string()));
        let mut password = TextInput::new(self.password)
            .mode(TextInputMode::Password)
            .placeholder("Secret");
        let mut amount = NumberInput::new(self.amount, 5.0, 240.0)
            .step(5.0)
            .precision(1);
        let mut notes = TextInput::new(self.notes)
            .mode(TextInputMode::MultiLine)
            .placeholder("Notes");
        let mut date = DatePicker::new(self.date);
        let mut select = Select::new(
            vec![
                SelectOption::new("reading", "Reading"),
                SelectOption::new("music", "Music"),
            ],
            self.category,
        );
        let mut switch = Switch::new("Remind", self.remind);
        if self.use_native {
            email = email.native();
            password = password.native();
            amount = amount.native();
            notes = notes.native();
            date = date.native();
            select = select.native();
            switch = switch.native();
        }
        WidgetNode::container(vec![
            WidgetNode::component(email),
            WidgetNode::component(password),
            WidgetNode::component(amount),
            WidgetNode::component(notes),
            WidgetNode::component(date),
            WidgetNode::component(select),
            WidgetNode::component(switch),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 8.0,
                ..FlexLayout::default()
            })),
            width: Some(360.0),
            height: Some(520.0),
            ..Style::empty()
        })
    }
}

pub(crate) fn make_editor(text: &str) -> Signal<TextEditor> {
    let mut ed = TextEditor::new();
    ed.text = text.to_string();
    ed.cursor_position = ed.text.len();
    Signal::new(ed)
}

pub(crate) fn mount_headless(
    component: impl Component + 'static,
    w: u32,
    h: u32,
    scale: f32,
) -> AppController {
    let mut ctrl = AppController::new();
    ctrl.start(component);
    ctrl.attach_headless_surface(w, h, scale)
        .expect("attach headless surface");
    let _ = ctrl.render_frame();
    ctrl
}

pub(crate) fn collect_platform_states(ctrl: &AppController) -> Vec<NativeControlState> {
    ctrl.collect_native_controls()
        .into_iter()
        .map(|d| {
            NativeControlState::new(
                WidgetId::new(d.id),
                Rect::new(d.x, d.y, d.width, d.height),
                d.descriptor,
            )
            .with_visible(d.visible)
        })
        .collect()
}

#[allow(unsafe_code)]
pub(crate) unsafe fn export_controls_json(
    handle: *const IronsideAppHandle,
) -> Vec<serde_json::Value> {
    let raw = unsafe { ironside_app_export_native_controls_json(handle) };
    assert!(!raw.is_null());
    let text = unsafe { CStr::from_ptr(raw) }.to_str().unwrap().to_string();
    unsafe { ironside_string_free(raw) };
    serde_json::from_str(&text).unwrap()
}
