//! Range [`Slider`] control mapped to `SemanticRole::Slider`.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::{Insets, LogicalInsets};
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{Border, BorderStyle, CursorShape, LayoutDirection, Position, Style};
use ironside_engine::runtime::{release_pointer_capture, request_pointer_capture};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

type F32Callback = Rc<dyn Fn(f32)>;

fn snap_and_clamp_f32(val: f32, min: f32, max: f32, step: f32) -> f32 {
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

/// Range slider mapped to `SemanticRole::Slider` with local-coordinate drag, thumb knob, and keyboard stepping.
pub struct Slider {
    value: Signal<f32>,
    dragging: Signal<bool>,
    min: f32,
    max: f32,
    step: f32,
    width: f32,
    direction: LayoutDirection,
    disabled: bool,
    on_change: Option<F32Callback>,
    semantic_key: Option<SemanticKey>,
    label: Option<String>,
}

impl Slider {
    pub fn new(value: Signal<f32>, min: f32, max: f32) -> Self {
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        Self {
            value,
            dragging: Signal::new(false),
            min: lo,
            max: hi,
            step: 1.0,
            width: 200.0,
            direction: LayoutDirection::Ltr,
            disabled: false,
            on_change: None,
            semantic_key: None,
            label: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Sets the layout direction (`Ltr` or `Rtl`); in RTL, dragging/stepping left increases value.
    pub fn direction(mut self, direction: LayoutDirection) -> Self {
        self.direction = direction;
        self
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = step.max(0.0);
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(20.0);
        self
    }

    pub fn on_change(mut self, f: impl Fn(f32) + 'static) -> Self {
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
}

impl Component for Slider {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(!self.disabled);

        let widget_id = ctx.widget_id();
        let value_sig = self.value;
        let dragging_sig = self.dragging;
        let min = self.min;
        let max = self.max;
        let step = self.step;
        let width = self.width;
        let is_rtl = self.direction.is_rtl();
        let disabled = self.disabled;
        let on_change = self.on_change.clone();

        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
            let apply_x = |local_x: f32| {
                let raw_ratio = (local_x / width).clamp(0.0, 1.0);
                let ratio = if is_rtl { 1.0 - raw_ratio } else { raw_ratio };
                let raw = min + (max - min) * ratio;
                let snapped = snap_and_clamp_f32(raw, min, max, step);
                value_sig.set(snapped);
                if let Some(cb) = &on_change {
                    cb(snapped);
                }
            };

            match event {
                Event::Pointer(p) => match p.kind {
                    PointerEventKind::Down if p.button == PointerButton::Left => {
                        dragging_sig.set(true);
                        request_pointer_capture(p.pointer_id, widget_id);
                        apply_x(p.local_position().0);
                        EventPropagation::Stop
                    }
                    PointerEventKind::Move if dragging_sig.get() => {
                        apply_x(p.local_position().0);
                        EventPropagation::Stop
                    }
                    PointerEventKind::Up | PointerEventKind::Cancel if dragging_sig.get() => {
                        dragging_sig.set(false);
                        release_pointer_capture(p.pointer_id);
                        EventPropagation::Stop
                    }
                    _ => EventPropagation::Continue,
                },
                Event::Keyboard(k) => {
                    let cur = value_sig.get();
                    let delta = if step > 0.0 { step } else { (max - min) * 0.05 };
                    let next = match k.key {
                        Key::ArrowUp => snap_and_clamp_f32(cur + delta, min, max, step),
                        Key::ArrowDown => snap_and_clamp_f32(cur - delta, min, max, step),
                        Key::ArrowRight => {
                            let signed = if is_rtl { -delta } else { delta };
                            snap_and_clamp_f32(cur + signed, min, max, step)
                        }
                        Key::ArrowLeft => {
                            let signed = if is_rtl { delta } else { -delta };
                            snap_and_clamp_f32(cur + signed, min, max, step)
                        }
                        Key::Home => min,
                        Key::End => max,
                        _ => return EventPropagation::Continue,
                    };
                    value_sig.set(next);
                    if let Some(cb) = &on_change {
                        cb(next);
                    }
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            }
        });

        let tokens = current_theme_tokens();
        let cur = snap_and_clamp_f32(self.value.get(), self.min, self.max, self.step);
        let span = (self.max - self.min).max(f32::EPSILON);
        let fraction = ((cur - self.min) / span).clamp(0.0, 1.0);
        let fill_w = (self.width * fraction).max(0.0);
        let thumb_size = 14.0_f32;
        let thumb_left = (fill_w - thumb_size * 0.5).clamp(0.0, (self.width - thumb_size).max(0.0));

        let fill = WidgetNode::container(Vec::new()).with_style(Style {
            position: Some(Position::Absolute),
            inset_logical: Some(LogicalInsets::new(Some(3.0), None, None, Some(0.0))),
            width: Some(fill_w),
            height: Some(8.0),
            background_color: Some(tokens.accent_primary),
            corner_radius: Some(4.0),
            ..Style::default()
        });

        let thumb = WidgetNode::container(Vec::new()).with_style(Style {
            position: Some(Position::Absolute),
            inset_logical: Some(LogicalInsets::new(Some(0.0), None, None, Some(thumb_left))),
            width: Some(thumb_size),
            height: Some(thumb_size),
            background_color: Some(tokens.text_on_accent),
            border: Some(Border {
                width: 2.0,
                color: tokens.accent_primary,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(thumb_size * 0.5),
            ..Style::default()
        });

        let track = WidgetNode::container(Vec::new()).with_style(Style {
            position: Some(Position::Absolute),
            inset: Some(Insets::new(Some(3.0), None, None, Some(0.0))),
            width: Some(self.width),
            height: Some(8.0),
            background_color: Some(tokens.surface_control),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(4.0),
            ..Style::default()
        });

        let mut node = WidgetNode::container(vec![track, fill, thumb]).with_style(Style {
            direction: Some(self.direction),
            width: Some(self.width),
            height: Some(thumb_size),
            cursor: Some(if self.disabled {
                CursorShape::NotAllowed
            } else {
                CursorShape::Pointer
            }),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let mut sem = WidgetSemantics::new(key.clone(), SemanticRole::Slider)
                .with_value(format!("{cur}"))
                .with_state(SemanticState {
                    disabled: self.disabled,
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
