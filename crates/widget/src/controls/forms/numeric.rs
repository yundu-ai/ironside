//! Numeric form controls: [`Slider`] and [`NumberInput`] / `SpinButton` (issue 21).

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::native_control::{
    NativeControlDescriptor, NativeControlEvent, NativeControlKind,
};
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style,
    TextWrap,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

pub use super::slider::Slider;

type F64Callback = Rc<dyn Fn(f64)>;

fn snap_and_clamp_f64(val: f64, min: f64, max: f64, step: f64) -> f64 {
    let clamped = if val.is_finite() {
        val.clamp(min, max)
    } else {
        min
    };
    if step.is_finite() && step > 0.0 {
        let steps = ((clamped - min) / step).round();
        (min + steps * step).clamp(min, max)
    } else {
        clamped
    }
}

/// Numeric SpinButton / NumberInput mapped to `SemanticRole::SpinButton` with direct typing,
/// range clamping, stepping, and validation.
pub struct NumberInput {
    value: Signal<f64>,
    draft: Signal<Option<String>>,
    min: f64,
    max: f64,
    step: f64,
    precision: usize,
    disabled: bool,
    readonly: bool,
    on_change: Option<F64Callback>,
    semantic_key: Option<SemanticKey>,
    label: Option<String>,
    use_native: bool,
}

impl NumberInput {
    pub fn new(value: Signal<f64>, min: f64, max: f64) -> Self {
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        Self {
            value,
            draft: Signal::new(None),
            min: lo,
            max: hi,
            step: 1.0,
            precision: 0,
            disabled: false,
            readonly: false,
            on_change: None,
            semantic_key: None,
            label: None,
            use_native: false,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn readonly(mut self, readonly: bool) -> Self {
        self.readonly = readonly;
        self
    }

    pub fn step(mut self, step: f64) -> Self {
        self.step = step.max(0.0);
        self
    }

    pub fn precision(mut self, digits: usize) -> Self {
        self.precision = digits.min(6);
        self
    }

    pub fn on_change(mut self, f: impl Fn(f64) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Opts into OS-native numeric control rendering via Native View Island (ADR-0041).
    pub fn native(mut self) -> Self {
        self.use_native = true;
        self
    }

    /// Parses and validates a string input against `[min, max]` and `step`.
    pub fn parse_and_validate(&self, raw: &str) -> Option<f64> {
        parse_and_validate_num(raw, self.min, self.max, self.step)
    }
}

fn parse_and_validate_num(raw: &str, min: f64, max: f64, step: f64) -> Option<f64> {
    let parsed: f64 = raw.trim().parse().ok()?;
    if !parsed.is_finite() {
        return None;
    }
    Some(snap_and_clamp_f64(parsed, min, max, step))
}

struct SpinStepButton {
    symbol: &'static str,
    delta: f64,
    value: Signal<f64>,
    draft: Signal<Option<String>>,
    min: f64,
    max: f64,
    step: f64,
    disabled: bool,
    readonly: bool,
    on_change: Option<F64Callback>,
}

impl Component for SpinStepButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let value = self.value;
        let draft = self.draft;
        let delta = self.delta;
        let min = self.min;
        let max = self.max;
        let step = self.step;
        let blocked = self.disabled || self.readonly;
        let on_change = self.on_change.clone();
        ctx.on_event(move |event| {
            if blocked {
                return EventPropagation::Continue;
            }
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                let next = snap_and_clamp_f64(value.get() + delta, min, max, step);
                draft.set(None);
                value.set(next);
                if let Some(cb) = &on_change {
                    cb(next);
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        let tokens = current_theme_tokens();
        WidgetNode::container(vec![WidgetNode::text(self.symbol).with_style(Style {
            color: Some(if blocked {
                tokens.text_muted
            } else {
                tokens.text_primary
            }),
            ..Style::empty()
        })])
        .with_style(Style {
            padding: Some(Insets::new(2.0, 6.0, 2.0, 6.0)),
            flex_shrink: Some(0.0),
            background_color: Some(if self.disabled {
                tokens.disabled_bg
            } else {
                tokens.surface_panel
            }),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(4.0),
            cursor: Some(if self.disabled {
                CursorShape::NotAllowed
            } else if self.readonly {
                CursorShape::Default
            } else {
                CursorShape::Pointer
            }),
            ..Style::default()
        })
    }
}

impl Component for NumberInput {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(!self.disabled);
        if self.use_native {
            let value_sig = self.value;
            let min = self.min;
            let max = self.max;
            let step = self.step;
            let blocked = self.disabled || self.readonly;
            let on_change = self.on_change.clone();
            ctx.on_event(move |event| match event {
                Event::NativeControl(NativeControlEvent::NumberChanged { value, .. })
                    if !blocked =>
                {
                    let next = snap_and_clamp_f64(*value, min, max, step);
                    value_sig.set(next);
                    if let Some(cb) = &on_change {
                        cb(next);
                    }
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            });
            let tokens = current_theme_tokens();
            let val = self.value.get();
            let desc = NativeControlDescriptor::new(NativeControlKind::NumberInput {
                value: val,
                min: self.min,
                max: self.max,
                step: self.step,
                precision: self.precision as u8,
                disabled: self.disabled,
            })
            .with_corner_radius(10.0)
            .with_accent_color(tokens.accent_primary)
            .with_dark_mode(tokens.surface_canvas.r < 128);
            let key = self.semantic_key.clone().unwrap_or_else(|| {
                SemanticKey::new("native/number_input").expect("valid fallback key")
            });
            let mut semantics = WidgetSemantics::new(key, SemanticRole::SpinButton)
                .with_value(format!("{val:.prec$}", prec = self.precision))
                .with_state(SemanticState {
                    disabled: self.disabled,
                    readonly: self.readonly,
                    ..SemanticState::default()
                })
                .with_native_control(desc);
            if let Some(label) = &self.label {
                semantics = semantics.with_label(label.clone());
            }
            return WidgetNode::placeholder("native_number_input")
                .semantics(semantics)
                .with_style(Style {
                    width: Some(130.0),
                    height: Some(36.0),
                    flex_shrink: Some(0.0),
                    ..Style::empty()
                });
        }
        let value_sig = self.value;
        let draft_sig = ctx.use_state("draft", || self.draft);
        let min = self.min;
        let max = self.max;
        let step = self.step;
        let blocked = self.disabled || self.readonly;
        let on_change = self.on_change.clone();

        ctx.on_event(move |event| {
            if blocked {
                return EventPropagation::Continue;
            }
            match event {
                Event::Focus(f) if !f.focused => {
                    if let Some(raw) = draft_sig.get() {
                        if let Some(parsed) = parse_and_validate_num(&raw, min, max, step) {
                            value_sig.set(parsed);
                            if let Some(cb) = &on_change {
                                cb(parsed);
                            }
                        }
                        draft_sig.set(None);
                    }
                    EventPropagation::Continue
                }
                Event::Keyboard(k) => {
                    let delta = if step > 0.0 { step } else { 1.0 };
                    let cur = value_sig.get();
                    match &k.key {
                        Key::ArrowUp => {
                            let next = snap_and_clamp_f64(cur + delta, min, max, step);
                            draft_sig.set(None);
                            value_sig.set(next);
                            if let Some(cb) = &on_change {
                                cb(next);
                            }
                            EventPropagation::Stop
                        }
                        Key::ArrowDown => {
                            let next = snap_and_clamp_f64(cur - delta, min, max, step);
                            draft_sig.set(None);
                            value_sig.set(next);
                            if let Some(cb) = &on_change {
                                cb(next);
                            }
                            EventPropagation::Stop
                        }
                        Key::Home => {
                            draft_sig.set(None);
                            value_sig.set(min);
                            if let Some(cb) = &on_change {
                                cb(min);
                            }
                            EventPropagation::Stop
                        }
                        Key::End => {
                            draft_sig.set(None);
                            value_sig.set(max);
                            if let Some(cb) = &on_change {
                                cb(max);
                            }
                            EventPropagation::Stop
                        }
                        Key::Enter => {
                            if let Some(raw) = draft_sig.get() {
                                if let Some(parsed) = parse_and_validate_num(&raw, min, max, step) {
                                    value_sig.set(parsed);
                                    if let Some(cb) = &on_change {
                                        cb(parsed);
                                    }
                                }
                                draft_sig.set(None);
                            }
                            EventPropagation::Stop
                        }
                        Key::Escape if draft_sig.get().is_some() => {
                            draft_sig.set(None);
                            EventPropagation::Stop
                        }
                        Key::Backspace => {
                            let mut text = draft_sig.get().unwrap_or_else(|| format!("{cur}"));
                            text.pop();
                            draft_sig.set(Some(text));
                            EventPropagation::Stop
                        }
                        Key::Character(ch)
                            if !k.modifiers.ctrl
                                && !k.modifiers.alt
                                && !k.modifiers.meta
                                && ch
                                    .chars()
                                    .all(|c| c.is_ascii_digit() || c == '.' || c == '-') =>
                        {
                            let mut text = draft_sig.get().unwrap_or_default();
                            text.push_str(ch);
                            draft_sig.set(Some(text));
                            EventPropagation::Stop
                        }
                        _ => EventPropagation::Continue,
                    }
                }
                _ => EventPropagation::Continue,
            }
        });

        let tokens = current_theme_tokens();
        let cur = snap_and_clamp_f64(self.value.get(), self.min, self.max, self.step);
        let formatted = draft_sig
            .get()
            .unwrap_or_else(|| format!("{cur:.*}", self.precision));
        let step_val = if self.step > 0.0 { self.step } else { 1.0 };

        let dec = WidgetNode::keyed_component(
            "spin-dec",
            SpinStepButton {
                symbol: "-",
                delta: -step_val,
                value: self.value,
                draft: draft_sig,
                min: self.min,
                max: self.max,
                step: self.step,
                disabled: self.disabled,
                readonly: self.readonly,
                on_change: self.on_change.clone(),
            },
        );
        let inc = WidgetNode::keyed_component(
            "spin-inc",
            SpinStepButton {
                symbol: "+",
                delta: step_val,
                value: self.value,
                draft: draft_sig,
                min: self.min,
                max: self.max,
                step: self.step,
                disabled: self.disabled,
                readonly: self.readonly,
                on_change: self.on_change.clone(),
            },
        );

        let mut node = WidgetNode::container(vec![
            dec,
            WidgetNode::text(formatted.clone()).with_style(Style {
                color: Some(if self.disabled {
                    tokens.text_muted
                } else {
                    tokens.text_primary
                }),
                min_width: Some(36.0),
                flex_shrink: Some(0.0),
                text_wrap: Some(TextWrap::NoWrap),
                ..Style::empty()
            }),
            inc,
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 6.0,
            })),
            padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
            flex_shrink: Some(0.0),
            background_color: Some(if self.disabled {
                tokens.disabled_bg
            } else {
                tokens.surface_control
            }),
            border: Some(Border {
                width: 1.0,
                color: if ctx.is_focused() {
                    tokens.border_focus
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(4.0),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let mut sem = WidgetSemantics::new(key.clone(), SemanticRole::SpinButton)
                .with_value(formatted)
                .with_state(SemanticState {
                    disabled: self.disabled,
                    readonly: self.readonly,
                    ..SemanticState::default()
                });
            if let Some(label) = &self.label {
                sem = sem.with_label(label.clone());
            }
            node = node.semantics(sem);
        }
        node
    }
}
