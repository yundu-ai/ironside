//! Semantic surface stepper/value-bar control for `SemanticRole::Slider` and `SemanticRole::SpinButton`.

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{ActionBinding, SemanticKey, SemanticNode, SemanticRole};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, FontWeight, LayoutMode,
    Style,
};
use serde_json::{Number, Value, json};

use crate::theme::current_theme_tokens;

use super::super::SemanticViewContext;

fn is_activate_key(key: &Key) -> bool {
    matches!(key, Key::Enter | Key::Space) || matches!(key, Key::Character(c) if c == " ")
}

fn parse_numeric_value(raw: Option<&str>) -> Option<f64> {
    let trimmed = raw?.trim();
    let stripped = trimmed.strip_suffix('%').unwrap_or(trimmed).trim();
    let parsed: f64 = stripped.parse().ok()?;
    parsed.is_finite().then_some(parsed)
}

fn parse_fill_fraction(raw: Option<&str>) -> f32 {
    let Some(trimmed) = raw.map(str::trim) else {
        return 0.0;
    };
    let is_pct = trimmed.ends_with('%');
    let Some(v) = parse_numeric_value(Some(trimmed)) else {
        return 0.0;
    };
    if is_pct || v > 1.0 {
        ((v / 100.0) as f32).clamp(0.0, 1.0)
    } else {
        (v as f32).clamp(0.0, 1.0)
    }
}

fn build_step_numeric_params(binding: &ActionBinding, next_value: f64) -> Value {
    let number = Number::from_f64(next_value)
        .map(Value::Number)
        .unwrap_or_else(|| json!(0));
    let mut base = binding
        .default_params
        .clone()
        .unwrap_or_else(|| json!({ "value": number }));
    if let Some(obj) = base.as_object_mut() {
        let field = obj
            .iter()
            .find_map(|(k, v)| v.is_number().then(|| k.clone()))
            .or_else(|| {
                ["value", "level", "volume", "position"]
                    .into_iter()
                    .find(|k| obj.contains_key(*k))
                    .map(ToString::to_string)
            })
            .unwrap_or_else(|| "value".to_string());
        obj.insert(field, number);
        base
    } else {
        json!({ "value": number })
    }
}

fn resolve_step_dispatch(node: &SemanticNode, delta: f64) -> Option<(String, Value)> {
    let want = if delta > 0.0 {
        "increment"
    } else {
        "decrement"
    };
    if let Some(binding) = node.actions.iter().find(|b| {
        b.trigger
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case(want))
            || b.action.to_ascii_lowercase().ends_with(want)
    }) {
        let params = binding.default_params.clone().unwrap_or_else(|| json!({}));
        return Some((binding.action.clone(), params));
    }

    let binding = node.actions.first()?;
    if let Some(current) = parse_numeric_value(node.value.as_deref()) {
        let params = build_step_numeric_params(binding, current + delta);
        return Some((binding.action.clone(), params));
    }
    let params = binding.default_params.clone().unwrap_or_else(|| json!({}));
    Some((binding.action.clone(), params))
}

struct StepButton {
    symbol: &'static str,
    disabled: bool,
    dispatch: Option<(String, Value)>,
    target: SemanticKey,
    view_ctx: SemanticViewContext,
    is_terminal: bool,
    font_size: f32,
    corner_radius: f32,
}

impl Component for StepButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let disabled = self.disabled || self.dispatch.is_none();
        ctx.set_focusable(!disabled);

        let dispatch = self.dispatch.clone();
        let target = self.target.clone();
        let view_ctx = self.view_ctx.clone();
        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
            let activated = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => is_activate_key(&k.key),
                _ => false,
            };
            if activated {
                if let Some((action, params)) = &dispatch {
                    view_ctx.dispatch_action(action.clone(), Some(target.clone()), params.clone());
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let text = if self.is_terminal {
            format!("[{}]", self.symbol)
        } else {
            self.symbol.to_string()
        };
        WidgetNode::container(vec![WidgetNode::text(text).with_style(Style {
            color: Some(if disabled {
                tokens.text_muted
            } else {
                tokens.text_primary
            }),
            font_size: Some(self.font_size),
            font_weight: Some(FontWeight::Bold),
            ..Style::empty()
        })])
        .with_style(Style {
            padding: (!self.is_terminal).then_some(Insets::new(2.0, 8.0, 2.0, 8.0)),
            background_color: Some(if disabled {
                tokens.disabled_bg
            } else {
                tokens.surface_control
            }),
            border: (!self.is_terminal).then_some(Border {
                width: 1.0,
                color: if ctx.is_focused() {
                    tokens.border_focus
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(self.corner_radius),
            cursor: Some(if disabled {
                CursorShape::NotAllowed
            } else {
                CursorShape::Pointer
            }),
            ..Style::empty()
        })
    }
}

/// Labeled value bar with `-` / `+` step buttons projected for `SemanticRole::Slider` and
/// `SemanticRole::SpinButton`.
pub(in crate::semantic_surface) struct SemanticStepperControl {
    pub(in crate::semantic_surface) node: SemanticNode,
    pub(in crate::semantic_surface) view_ctx: SemanticViewContext,
}

impl Component for SemanticStepperControl {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let disabled = self.node.state.disabled;
        ctx.set_focusable(!disabled);

        let dec_dispatch = resolve_step_dispatch(&self.node, -1.0);
        let inc_dispatch = resolve_step_dispatch(&self.node, 1.0);

        let dec_ev = dec_dispatch.clone();
        let inc_ev = inc_dispatch.clone();
        let target_ev = self.node.key.clone();
        let view_ctx_ev = self.view_ctx.clone();
        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
            let Event::Keyboard(kb) = event else {
                return EventPropagation::Continue;
            };
            let chosen = match &kb.key {
                Key::ArrowLeft | Key::ArrowDown => dec_ev.as_ref(),
                Key::ArrowRight | Key::ArrowUp => inc_ev.as_ref(),
                key if is_activate_key(key) => inc_ev.as_ref().or(dec_ev.as_ref()),
                _ => return EventPropagation::Continue,
            };
            if let Some((action, params)) = chosen {
                view_ctx_ev.dispatch_action(
                    action.clone(),
                    Some(target_ev.clone()),
                    params.clone(),
                );
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let m = self.view_ctx.metrics();
        let is_terminal = m.is_terminal();
        let tokens = current_theme_tokens();

        let mut children = Vec::with_capacity(5);
        if let Some(label) = &self.node.label
            && !label.is_empty()
        {
            children.push(WidgetNode::text(label.clone()).with_style(Style {
                color: Some(tokens.text_primary),
                font_size: Some(m.font_size),
                ..Style::empty()
            }));
        }

        children.push(WidgetNode::keyed_component(
            "step-dec",
            StepButton {
                symbol: "-",
                disabled,
                dispatch: dec_dispatch,
                target: self.node.key.clone(),
                view_ctx: self.view_ctx.clone(),
                is_terminal,
                font_size: m.font_size,
                corner_radius: m.corner_radius,
            },
        ));

        if self.node.role == SemanticRole::Slider && !is_terminal {
            let frac = parse_fill_fraction(self.node.value.as_deref());
            let track_w = 72.0_f32;
            let fill = WidgetNode::container(Vec::new()).with_style(Style {
                width: Some((track_w * frac).max(0.0)),
                height: Some(6.0),
                background_color: Some(tokens.accent_primary),
                corner_radius: Some(3.0),
                ..Style::empty()
            });
            children.push(WidgetNode::container(vec![fill]).with_style(Style {
                width: Some(track_w),
                height: Some(6.0),
                background_color: Some(tokens.surface_control),
                corner_radius: Some(3.0),
                ..Style::empty()
            }));
        }

        let value_text = self.node.value.clone().unwrap_or_else(|| "0".to_string());
        children.push(WidgetNode::text(value_text).with_style(Style {
            color: Some(tokens.text_title),
            font_size: Some(m.font_size),
            font_weight: Some(FontWeight::SemiBold),
            ..Style::empty()
        }));

        children.push(WidgetNode::keyed_component(
            "step-inc",
            StepButton {
                symbol: "+",
                disabled,
                dispatch: inc_dispatch,
                target: self.node.key.clone(),
                view_ctx: self.view_ctx.clone(),
                is_terminal,
                font_size: m.font_size,
                corner_radius: m.corner_radius,
            },
        ));

        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: m.gap,
            })),
            height: Some(m.row_height),
            padding: (!is_terminal).then_some(Insets::new(2.0, 8.0, 2.0, 8.0)),
            background_color: Some(tokens.surface_panel),
            border: (!is_terminal).then_some(Border {
                width: 1.0,
                color: if ctx.is_focused() {
                    tokens.border_focus
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(m.corner_radius),
            ..Style::empty()
        })
    }
}
