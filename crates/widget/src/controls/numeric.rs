//! Numeric form controls: [`Slider`] and [`NumberInput`] / `SpinButton` (issue 21).

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{
    Border, BorderStyle, Color, CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode,
    Position, Style,
};
use ironside_reactivity::Signal;

const TRACK_BG: Color = Color::rgb(51, 65, 85);
const FILL_BG: Color = Color::rgb(59, 130, 246);
const INPUT_BG: Color = Color::rgb(30, 41, 59);
const BORDER_COLOR: Color = Color::rgb(100, 116, 139);

type F32Callback = Rc<dyn Fn(f32)>;
type F64Callback = Rc<dyn Fn(f64)>;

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

/// Range slider mapped to `SemanticRole::Slider` with pointer drag and keyboard stepping.
pub struct Slider {
    value: Signal<f32>,
    dragging: Signal<bool>,
    min: f32,
    max: f32,
    step: f32,
    width: f32,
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
            on_change: None,
            semantic_key: None,
            label: None,
        }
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
        ctx.set_focusable(true);

        let value_sig = self.value.clone();
        let dragging_sig = self.dragging.clone();
        let min = self.min;
        let max = self.max;
        let step = self.step;
        let width = self.width;
        let on_change = self.on_change.clone();

        ctx.on_event(move |event| {
            let apply_x = |x: f32| {
                let ratio = (x / width).clamp(0.0, 1.0);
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
                        apply_x(p.position.0);
                        EventPropagation::Stop
                    }
                    PointerEventKind::Move if dragging_sig.get() => {
                        apply_x(p.position.0);
                        EventPropagation::Stop
                    }
                    PointerEventKind::Up | PointerEventKind::Cancel if dragging_sig.get() => {
                        dragging_sig.set(false);
                        EventPropagation::Stop
                    }
                    _ => EventPropagation::Continue,
                },
                Event::Keyboard(k) => {
                    let cur = value_sig.get();
                    let delta = if step > 0.0 { step } else { (max - min) * 0.05 };
                    let next = match k.key {
                        Key::ArrowRight | Key::ArrowUp => {
                            snap_and_clamp_f32(cur + delta, min, max, step)
                        }
                        Key::ArrowLeft | Key::ArrowDown => {
                            snap_and_clamp_f32(cur - delta, min, max, step)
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

        let cur = snap_and_clamp_f32(self.value.get(), self.min, self.max, self.step);
        let span = (self.max - self.min).max(f32::EPSILON);
        let fraction = ((cur - self.min) / span).clamp(0.0, 1.0);
        let fill_w = (self.width * fraction).max(0.0);

        let fill = WidgetNode::container(Vec::new()).with_style(Style {
            position: Some(Position::Absolute),
            inset: Some(Insets::new(Some(0.0), None, Some(0.0), Some(0.0))),
            width: Some(fill_w),
            height: Some(12.0),
            background_color: Some(FILL_BG),
            corner_radius: Some(6.0),
            ..Style::default()
        });

        let mut node = WidgetNode::container(vec![fill]).with_style(Style {
            width: Some(self.width),
            height: Some(12.0),
            background_color: Some(TRACK_BG),
            corner_radius: Some(6.0),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let mut sem = WidgetSemantics::new(key.clone(), SemanticRole::Slider)
                .with_value(format!("{cur}"));
            if let Some(label) = &self.label {
                sem = sem.with_label(label.clone());
            }
            node = node.semantics(sem);
        }
        node
    }
}

/// Numeric SpinButton / NumberInput mapped to `SemanticRole::SpinButton` with range, step, and
/// validation.
pub struct NumberInput {
    value: Signal<f64>,
    min: f64,
    max: f64,
    step: f64,
    precision: usize,
    on_change: Option<F64Callback>,
    semantic_key: Option<SemanticKey>,
    label: Option<String>,
}

impl NumberInput {
    pub fn new(value: Signal<f64>, min: f64, max: f64) -> Self {
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        Self {
            value,
            min: lo,
            max: hi,
            step: 1.0,
            precision: 0,
            on_change: None,
            semantic_key: None,
            label: None,
        }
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

    /// Parses and validates a string input against `[min, max]` and `step`.
    pub fn parse_and_validate(&self, raw: &str) -> Option<f64> {
        let parsed: f64 = raw.trim().parse().ok()?;
        if !parsed.is_finite() {
            return None;
        }
        Some(snap_and_clamp_f64(parsed, self.min, self.max, self.step))
    }
}

struct SpinStepButton {
    symbol: &'static str,
    delta: f64,
    value: Signal<f64>,
    min: f64,
    max: f64,
    step: f64,
    on_change: Option<F64Callback>,
}

impl Component for SpinStepButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let value = self.value.clone();
        let delta = self.delta;
        let min = self.min;
        let max = self.max;
        let step = self.step;
        let on_change = self.on_change.clone();
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                let next = snap_and_clamp_f64(value.get() + delta, min, max, step);
                value.set(next);
                if let Some(cb) = &on_change {
                    cb(next);
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        WidgetNode::container(vec![WidgetNode::text(self.symbol).with_style(Style {
            color: Some(Color::white()),
            ..Style::empty()
        })])
        .with_style(Style {
            padding: Some(Insets::new(2.0, 6.0, 2.0, 6.0)),
            background_color: Some(TRACK_BG),
            corner_radius: Some(4.0),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        })
    }
}

impl Component for NumberInput {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let value_sig = self.value.clone();
        let min = self.min;
        let max = self.max;
        let step = self.step;
        let on_change = self.on_change.clone();

        ctx.on_event(move |event| {
            let Event::Keyboard(k) = event else {
                return EventPropagation::Continue;
            };
            let delta = if step > 0.0 { step } else { 1.0 };
            let cur = value_sig.get();
            let next = match k.key {
                Key::ArrowUp => snap_and_clamp_f64(cur + delta, min, max, step),
                Key::ArrowDown => snap_and_clamp_f64(cur - delta, min, max, step),
                Key::Home => min,
                Key::End => max,
                _ => return EventPropagation::Continue,
            };
            value_sig.set(next);
            if let Some(cb) = &on_change {
                cb(next);
            }
            EventPropagation::Stop
        });

        let cur = snap_and_clamp_f64(self.value.get(), self.min, self.max, self.step);
        let formatted = format!("{cur:.*}", self.precision);
        let step_val = if self.step > 0.0 { self.step } else { 1.0 };

        let dec = WidgetNode::keyed_component(
            "spin-dec",
            SpinStepButton {
                symbol: "-",
                delta: -step_val,
                value: self.value.clone(),
                min: self.min,
                max: self.max,
                step: self.step,
                on_change: self.on_change.clone(),
            },
        );
        let inc = WidgetNode::keyed_component(
            "spin-inc",
            SpinStepButton {
                symbol: "+",
                delta: step_val,
                value: self.value.clone(),
                min: self.min,
                max: self.max,
                step: self.step,
                on_change: self.on_change.clone(),
            },
        );

        let mut node = WidgetNode::container(vec![
            dec,
            WidgetNode::text(formatted.clone()).with_style(Style {
                color: Some(Color::white()),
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
            background_color: Some(INPUT_BG),
            border: Some(Border {
                width: 1.0,
                color: BORDER_COLOR,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(4.0),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let mut sem =
                WidgetSemantics::new(key.clone(), SemanticRole::SpinButton).with_value(formatted);
            if let Some(label) = &self.label {
                sem = sem.with_label(label.clone());
            }
            node = node.semantics(sem);
        }
        node
    }
}
