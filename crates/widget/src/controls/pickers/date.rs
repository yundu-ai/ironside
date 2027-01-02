//! Overlay-backed calendar [`DatePicker`] control.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, OverlaySpec, PointerButton,
    PointerEventKind, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::native_control::{
    DatePickerMode, NativeControlDescriptor, NativeControlEvent, NativeControlKind,
};
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style,
};
use ironside_reactivity::Signal;

use crate::controls::chevron::chevron_icon;
use crate::theme::current_theme_tokens;

use super::calendar_grid::{CalendarPopupParams, DateCallback, build_calendar_popup};
use super::simple_date::SimpleDate;

fn is_activate_key(key: &Key) -> bool {
    matches!(key, Key::Enter | Key::Space) || matches!(key, Key::Character(c) if c == " ")
}

/// Overlay-backed calendar [`DatePicker`] supporting month navigation, 7-column day grid,
/// and keyboard Arrow/Enter/Escape interaction.
pub struct DatePicker {
    selected: Signal<SimpleDate>,
    open: Option<Signal<bool>>,
    label: Option<String>,
    width: f32,
    disabled: bool,
    on_change: Option<DateCallback>,
    semantic_key: Option<SemanticKey>,
    picker_mode: DatePickerMode,
    use_native: bool,
}

impl DatePicker {
    pub fn new(selected: Signal<SimpleDate>) -> Self {
        Self {
            selected,
            open: None,
            label: None,
            width: 190.0,
            disabled: false,
            on_change: None,
            semantic_key: None,
            picker_mode: DatePickerMode::Date,
            use_native: false,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn open_signal(mut self, open: Signal<bool>) -> Self {
        self.open = Some(open);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(120.0);
        self
    }

    pub fn on_change(mut self, f: impl Fn(SimpleDate) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    pub fn mode(mut self, mode: DatePickerMode) -> Self {
        self.picker_mode = mode;
        self
    }

    /// Opts into OS-native date picker rendering via Native View Island (ADR-0041).
    pub fn native(mut self) -> Self {
        self.use_native = true;
        self
    }
}

struct DateTrigger {
    display: String,
    is_open: bool,
    width: f32,
    focused_ring: bool,
    disabled: bool,
    selected: Signal<SimpleDate>,
    view_month: Signal<SimpleDate>,
    focused_day: Signal<SimpleDate>,
    open: Signal<bool>,
}

impl Component for DateTrigger {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let selected = self.selected;
        let view_month = self.view_month;
        let focused_day = self.focused_day;
        let open = self.open;
        let disabled = self.disabled;
        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                let next = !open.get();
                if next {
                    let cur = selected.get();
                    focused_day.set(cur);
                    view_month.set(SimpleDate::new(cur.year, cur.month, 1));
                }
                open.set(next);
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let chevron = chevron_icon(self.is_open, tokens.text_muted, 12.0);
        WidgetNode::container(vec![
            WidgetNode::text(self.display.clone()).with_style(Style {
                color: Some(if self.disabled {
                    tokens.text_muted
                } else {
                    tokens.text_primary
                }),
                ..Style::empty()
            }),
            chevron,
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 8.0,
            })),
            width: Some(self.width),
            padding: Some(Insets::new(6.0, 10.0, 6.0, 10.0)),
            background_color: Some(if self.disabled {
                tokens.disabled_bg
            } else {
                tokens.surface_control
            }),
            border: Some(Border {
                width: 1.0,
                color: if self.focused_ring {
                    tokens.border_focus
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(6.0),
            cursor: Some(if self.disabled {
                CursorShape::NotAllowed
            } else {
                CursorShape::Pointer
            }),
            ..Style::default()
        })
    }
}

impl Component for DatePicker {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(!self.disabled);
        if self.use_native {
            let selected_sig = self.selected;
            let disabled = self.disabled;
            let on_change = self.on_change.clone();
            ctx.on_event(move |event| match event {
                Event::NativeControl(NativeControlEvent::DateChanged {
                    year, month, day, ..
                }) if !disabled => {
                    let picked = SimpleDate::new(*year, *month, *day);
                    selected_sig.set(picked);
                    if let Some(cb) = &on_change {
                        cb(picked);
                    }
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            });
            let tokens = current_theme_tokens();
            let cur = self.selected.get();
            let desc = NativeControlDescriptor::new(NativeControlKind::DatePicker {
                year: cur.year,
                month: cur.month,
                day: cur.day,
                mode: self.picker_mode,
                disabled: self.disabled,
            })
            .with_corner_radius(10.0)
            .with_accent_color(tokens.accent_primary)
            .with_dark_mode(tokens.surface_canvas.r < 128);
            let key = self.semantic_key.clone().unwrap_or_else(|| {
                SemanticKey::new("native/date_picker").expect("valid fallback key")
            });
            let mut semantics = WidgetSemantics::new(key, SemanticRole::TextInput)
                .with_value(cur.format_iso())
                .with_state(SemanticState {
                    disabled: self.disabled,
                    ..SemanticState::default()
                })
                .with_native_control(desc);
            if let Some(label) = &self.label {
                semantics = semantics.with_label(label.clone());
            }
            return WidgetNode::placeholder("native_date_picker")
                .semantics(semantics)
                .with_style(Style {
                    width: Some(self.width),
                    height: Some(36.0),
                    flex_shrink: Some(0.0),
                    ..Style::empty()
                });
        }

        let initial = self.selected.get_untracked();
        let view_month_state = ctx.use_state("view_month", || {
            Signal::new(SimpleDate::new(initial.year, initial.month, 1))
        });
        let focused_day_state = ctx.use_state("focused_day", || Signal::new(initial));
        let open_state = self
            .open
            .unwrap_or_else(|| ctx.use_state("open", || Signal::new(false)));

        let selected = self.selected;
        let view_month = view_month_state;
        let focused_day = focused_day_state;
        let open = open_state;
        let disabled = self.disabled;
        let on_change = self.on_change.clone();

        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
            match event {
                Event::Dismiss(_) => {
                    if open.get() {
                        open.set(false);
                        EventPropagation::Stop
                    } else {
                        EventPropagation::Continue
                    }
                }
                Event::Keyboard(k) => {
                    if !open.get() {
                        if is_activate_key(&k.key) || matches!(k.key, Key::ArrowDown) {
                            let cur = selected.get();
                            focused_day.set(cur);
                            view_month.set(SimpleDate::new(cur.year, cur.month, 1));
                            open.set(true);
                            return EventPropagation::Stop;
                        }
                        return EventPropagation::Continue;
                    }
                    let step = match &k.key {
                        Key::ArrowLeft => Some(-1),
                        Key::ArrowRight => Some(1),
                        Key::ArrowUp => Some(-7),
                        Key::ArrowDown => Some(7),
                        _ => None,
                    };
                    if let Some(delta) = step {
                        let next = focused_day.get().add_days(delta);
                        focused_day.set(next);
                        view_month.set(SimpleDate::new(next.year, next.month, 1));
                        return EventPropagation::Stop;
                    }
                    match &k.key {
                        Key::PageUp => {
                            let next = focused_day.get().prev_month();
                            focused_day.set(next);
                            view_month.set(SimpleDate::new(next.year, next.month, 1));
                            EventPropagation::Stop
                        }
                        Key::PageDown => {
                            let next = focused_day.get().next_month();
                            focused_day.set(next);
                            view_month.set(SimpleDate::new(next.year, next.month, 1));
                            EventPropagation::Stop
                        }
                        Key::Escape => {
                            open.set(false);
                            EventPropagation::Stop
                        }
                        key if is_activate_key(key) => {
                            let picked = focused_day.get();
                            selected.set(picked);
                            open.set(false);
                            if let Some(cb) = &on_change {
                                cb(picked);
                            }
                            EventPropagation::Stop
                        }
                        _ => EventPropagation::Continue,
                    }
                }
                _ => EventPropagation::Continue,
            }
        });

        let cur_selected = self.selected.get();
        let is_open = !self.disabled && open_state.get();
        let iso = cur_selected.format_iso();

        let trigger = WidgetNode::keyed_component(
            "date-trigger",
            DateTrigger {
                display: iso.clone(),
                is_open,
                width: self.width,
                focused_ring: is_open || ctx.is_focused(),
                disabled: self.disabled,
                selected: self.selected,
                view_month: view_month_state,
                focused_day: focused_day_state,
                open: open_state,
            },
        );
        let mut children = vec![trigger];

        if is_open {
            let popup = build_calendar_popup(CalendarPopupParams {
                cur_selected,
                view: view_month_state.get(),
                focus: focused_day_state.get(),
                selected: self.selected,
                view_month: view_month_state,
                focused_day: focused_day_state,
                open: open_state,
                on_change: self.on_change.clone(),
                semantic_key: self.semantic_key.as_ref(),
            });
            children.push(WidgetNode::overlay(OverlaySpec::popover(), popup));
        }

        let mut root = WidgetNode::container(children);
        if let Some(key) = &self.semantic_key {
            let mut sem = WidgetSemantics::new(key.clone(), SemanticRole::Button)
                .with_value(iso)
                .with_state(SemanticState {
                    expanded: Some(is_open),
                    disabled: self.disabled,
                    ..SemanticState::default()
                });
            if let Some(label) = &self.label {
                sem = sem.with_label(label.clone());
            }
            root = root.semantics(sem);
        }
        root
    }
}
