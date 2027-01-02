mod approval;
mod media;
mod stepper;
mod text_input;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerEventKind, WidgetNode,
};
use ironside_core::geometry::Insets;
use ironside_core::rich_text::TextSpan;
use ironside_core::semantic::SemanticNode;
use ironside_core::style::{Color, FontWeight, Overflow, StateStyle, Style, TextModifiers};
use serde_json::json;

use crate::theme::current_theme_tokens;

use super::{BG_APPROVE, BG_BUTTON, SemanticViewContext};

pub(super) use approval::ApprovalPanel;
pub(super) use media::{map_audio_or_track_node, map_vector_graphic_node, map_video_node};
pub(super) use stepper::SemanticStepperControl;
pub(super) use text_input::{SemanticTextInput, build_submit_params};

pub(super) fn bind_activation_handler(ctx: &mut BuildContext, on_activate: impl Fn() + 'static) {
    ctx.set_focusable(true);
    ctx.on_event(move |event| match event {
        Event::Pointer(p) if p.kind == PointerEventKind::Down => {
            on_activate();
            EventPropagation::Stop
        }
        Event::Keyboard(kb) if matches!(kb.key, Key::Enter | Key::Space) => {
            on_activate();
            EventPropagation::Stop
        }
        _ => EventPropagation::Continue,
    });
}

fn bind_first_node_action(
    ctx: &mut BuildContext,
    node: &SemanticNode,
    view_ctx: &SemanticViewContext,
) {
    if let Some(binding) = node.actions.first().cloned() {
        let view_ctx = view_ctx.clone();
        let target = node.key.clone();
        bind_activation_handler(ctx, move || {
            let params = binding.default_params.clone().unwrap_or_else(|| json!({}));
            view_ctx.dispatch_action(binding.action.clone(), Some(target.clone()), params);
        });
    } else {
        ctx.set_focusable(true);
    }
}

pub(super) struct SemanticActionButton {
    pub(super) node: SemanticNode,
    pub(super) view_ctx: SemanticViewContext,
}

impl Component for SemanticActionButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        bind_first_node_action(ctx, &self.node, &self.view_ctx);

        let m = self.view_ctx.metrics();
        let is_terminal = m.is_terminal();
        let tokens = current_theme_tokens();
        let label = self
            .node
            .label
            .clone()
            .or_else(|| self.node.value.clone())
            .unwrap_or_else(|| self.node.key.to_string());
        let bg = if self.node.state.selected {
            BG_APPROVE
        } else {
            BG_BUTTON
        };

        WidgetNode::text(format!("[{label}]")).with_style(Style {
            min_width: is_terminal.then_some(m.button_min_width),
            font_size: Some(m.font_size),
            font_weight: self.node.state.selected.then_some(FontWeight::Bold),
            color: Some(Color::white()),
            background_color: Some(bg),
            corner_radius: Some(m.corner_radius),
            overflow: Some(Overflow::Clip),
            padding: (!is_terminal).then_some(Insets {
                top: 6.0,
                bottom: 6.0,
                left: 10.0,
                right: 10.0,
            }),
            states: Some(Box::new(StateStyle {
                focused: Style {
                    background_color: Some(tokens.border_focus),
                    color: Some(Color::rgb(12, 16, 22)),
                    text_modifiers: Some(TextModifiers::BOLD),
                    ..Style::empty()
                },
                hovered: Style {
                    text_modifiers: Some(TextModifiers::BOLD),
                    ..Style::empty()
                },
                ..StateStyle::default()
            })),
            ..Style::empty()
        })
    }
}

pub(super) struct SemanticCheckbox {
    pub(super) node: SemanticNode,
    pub(super) view_ctx: SemanticViewContext,
}

impl Component for SemanticCheckbox {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        bind_first_node_action(ctx, &self.node, &self.view_ctx);

        let checked = self.node.state.checked.unwrap_or(false);
        let prefix = if checked { "[x] " } else { "[ ] " };
        let label = self
            .node
            .label
            .as_deref()
            .or(self.node.value.as_deref())
            .unwrap_or("");
        let m = self.view_ctx.metrics();
        let tokens = current_theme_tokens();
        let checked_color = tokens.status_success;
        let style = Style {
            flex_grow: Some(1.0),
            color: Some(if checked {
                checked_color
            } else {
                tokens.text_primary
            }),
            font_size: Some(m.font_size),
            text_modifiers: checked
                .then_some(TextModifiers::STRIKETHROUGH.union(TextModifiers::DIM)),
            states: Some(Box::new(StateStyle {
                focused: Style {
                    background_color: Some(tokens.surface_control),
                    text_modifiers: Some(TextModifiers::BOLD),
                    ..Style::empty()
                },
                ..StateStyle::default()
            })),
            ..Style::empty()
        };

        if m.is_terminal() {
            let spans = if checked {
                vec![
                    TextSpan::plain(prefix).bold().color(checked_color),
                    TextSpan::plain(label)
                        .color(checked_color)
                        .strikethrough()
                        .dim(),
                ]
            } else {
                vec![
                    TextSpan::plain(prefix).color(tokens.text_muted),
                    TextSpan::plain(label).color(tokens.text_primary),
                ]
            };
            WidgetNode::rich_text(spans).with_style(style)
        } else {
            WidgetNode::text(format!("{prefix}{label}")).with_style(style)
        }
    }
}
