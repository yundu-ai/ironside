use ironside_core::component::{BuildContext, Component, Event, EventPropagation, Key, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{ActionBinding, SemanticNode};
use ironside_core::style::{
    Border, BorderStyle, CaretShape, FlexAlign, FlexDirection, FlexLayout, FontWeight, LayoutMode,
    Overflow, Style, TextModifiers,
};
use ironside_core::text::TextEditor;
use serde_json::{Value, json};

use crate::theme::current_theme_tokens;

use super::super::SemanticViewContext;

pub(in crate::semantic_surface) struct SemanticTextInput {
    pub(in crate::semantic_surface) node: SemanticNode,
    pub(in crate::semantic_surface) view_ctx: SemanticViewContext,
}

impl Component for SemanticTextInput {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let key = self.node.key.clone();
        let initial_value = self.node.value.clone().unwrap_or_default();
        let binding = self.node.actions.first().cloned();
        let view_ctx = self.view_ctx.clone();
        let preedit_state = ctx.use_state("ime_preedit", || {
            ironside_reactivity::Signal::new(None::<String>)
        });
        let preedit_for_event = preedit_state;

        ctx.on_event(move |event| match event {
            Event::Focus(focus) => {
                if focus.focused {
                    view_ctx.acquire_or_renew_lease(&key);
                } else {
                    preedit_for_event.set(None);
                    view_ctx.release_lease(&key);
                }
                EventPropagation::Stop
            }
            Event::Ime(ime) => {
                match &ime.kind {
                    ironside_core::component::ImeEventKind::Preedit { text, .. } => {
                        if text.is_empty() {
                            preedit_for_event.set(None);
                        } else {
                            preedit_for_event.set(Some(text.clone()));
                            view_ctx.acquire_or_renew_lease(&key);
                        }
                    }
                    ironside_core::component::ImeEventKind::Commit(text) => {
                        preedit_for_event.set(None);
                        if !text.is_empty() {
                            view_ctx.edit_draft(&key, &initial_value, |ed| ed.insert(text));
                            view_ctx.acquire_or_renew_lease(&key);
                        }
                    }
                    ironside_core::component::ImeEventKind::Disabled => {
                        preedit_for_event.set(None);
                    }
                    _ => {}
                }
                EventPropagation::Stop
            }
            Event::Keyboard(kb) => {
                let ctrl_or_meta = kb.modifiers.ctrl || kb.modifiers.meta;
                match &kb.key {
                    Key::Character(text) if !ctrl_or_meta && !kb.modifiers.alt => {
                        view_ctx.edit_draft(&key, &initial_value, |ed| ed.insert(text));
                        view_ctx.acquire_or_renew_lease(&key);
                    }
                    Key::Space if !ctrl_or_meta && !kb.modifiers.alt => {
                        view_ctx.edit_draft(&key, &initial_value, |ed| ed.insert(" "));
                        view_ctx.acquire_or_renew_lease(&key);
                    }
                    Key::Backspace => {
                        view_ctx.edit_draft(&key, &initial_value, |ed| {
                            if kb.modifiers.alt || kb.modifiers.ctrl {
                                ed.delete_word_backward();
                            } else {
                                ed.delete_backward();
                            }
                        });
                        view_ctx.acquire_or_renew_lease(&key);
                    }
                    Key::Delete => {
                        view_ctx.edit_draft(&key, &initial_value, |ed| ed.delete_forward());
                        view_ctx.acquire_or_renew_lease(&key);
                    }
                    Key::ArrowLeft => {
                        view_ctx.edit_draft(&key, &initial_value, |ed| {
                            if kb.modifiers.alt || kb.modifiers.ctrl {
                                ed.move_word_left(kb.modifiers.shift);
                            } else {
                                ed.move_left(kb.modifiers.shift);
                            }
                        });
                    }
                    Key::ArrowRight => {
                        view_ctx.edit_draft(&key, &initial_value, |ed| {
                            if kb.modifiers.alt || kb.modifiers.ctrl {
                                ed.move_word_right(kb.modifiers.shift);
                            } else {
                                ed.move_right(kb.modifiers.shift);
                            }
                        });
                    }
                    Key::Home => {
                        view_ctx.edit_draft(&key, &initial_value, |ed| {
                            ed.move_line_start(kb.modifiers.shift);
                        });
                    }
                    Key::End => {
                        view_ctx.edit_draft(&key, &initial_value, |ed| {
                            ed.move_line_end(kb.modifiers.shift);
                        });
                    }
                    Key::Character(ch) if kb.modifiers.ctrl && ch.eq_ignore_ascii_case("a") => {
                        view_ctx.edit_draft(&key, &initial_value, |ed| ed.move_line_start(false));
                    }
                    Key::Character(ch) if kb.modifiers.ctrl && ch.eq_ignore_ascii_case("e") => {
                        view_ctx.edit_draft(&key, &initial_value, |ed| ed.move_line_end(false));
                    }
                    Key::Character(ch) if kb.modifiers.ctrl && ch.eq_ignore_ascii_case("w") => {
                        view_ctx.edit_draft(&key, &initial_value, |ed| ed.delete_word_backward());
                        view_ctx.acquire_or_renew_lease(&key);
                    }
                    Key::Character(ch) if kb.modifiers.ctrl && ch.eq_ignore_ascii_case("u") => {
                        view_ctx.clear_draft(&key);
                        view_ctx.acquire_or_renew_lease(&key);
                    }
                    Key::Escape => {
                        let current = view_ctx.draft_for(&key, &initial_value);
                        if !current.is_empty() {
                            view_ctx.clear_draft(&key);
                            return EventPropagation::Stop;
                        }
                        return EventPropagation::Continue;
                    }
                    Key::Enter => {
                        let draft = view_ctx.draft_for(&key, &initial_value);
                        let trimmed = draft.trim();
                        if !trimmed.is_empty()
                            && let Some(ref action_binding) = binding
                        {
                            let params = build_submit_params(action_binding, trimmed);
                            view_ctx.dispatch_action(
                                action_binding.action.clone(),
                                Some(key.clone()),
                                params,
                            );
                            view_ctx.clear_draft(&key);
                        }
                    }
                    _ => return EventPropagation::Continue,
                }
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let m = self.view_ctx.metrics();
        let is_terminal = m.is_terminal();
        let focused = self.view_ctx.is_key_focused(&self.node.key) || ctx.is_focused();
        let fallback = self.node.value.as_deref().unwrap_or("");
        let editor = self.view_ctx.editor_for(&self.node.key, fallback);
        let placeholder = self
            .node
            .label
            .as_deref()
            .unwrap_or("输入内容后按 Enter...");

        let tokens = current_theme_tokens();
        let preedit = preedit_state.get();
        let line_node = build_input_line(
            &editor,
            preedit.as_deref(),
            placeholder,
            focused,
            m.font_size,
            is_terminal,
            &tokens,
        );

        WidgetNode::container(vec![line_node])
            .semantics(ironside_core::component::WidgetSemantics::new(
                self.node.key.clone(),
                self.node.role,
            ))
            .with_style(Style {
                flex_shrink: Some(0.0),
                height: Some(m.input_height),
                padding: Some(Insets::all(m.padding)),
                overflow: Some(Overflow::Clip),
                background_color: Some(tokens.surface_panel),
                corner_radius: Some(m.corner_radius),
                border: Some(Border {
                    width: 1.0,
                    color: if focused {
                        tokens.border_focus
                    } else {
                        tokens.border_normal
                    },
                    style: if is_terminal {
                        BorderStyle::Rounded
                    } else {
                        BorderStyle::Solid
                    },
                }),
                ..Style::empty()
            })
    }
}

fn build_input_line(
    editor: &TextEditor,
    preedit: Option<&str>,
    placeholder: &str,
    focused: bool,
    font_size: f32,
    is_terminal: bool,
    tokens: &ironside_core::theme::ThemeTokens,
) -> WidgetNode {
    let prompt_color = if focused {
        tokens.border_focus
    } else {
        tokens.text_muted
    };
    let prompt = WidgetNode::text("❯ ").with_style(Style {
        color: Some(prompt_color),
        font_size: Some(font_size),
        font_weight: focused.then_some(FontWeight::Bold),
        ..Style::empty()
    });

    let active_preedit = preedit.filter(|s| !s.is_empty());
    let mut row = vec![prompt];
    if editor.text.is_empty() && active_preedit.is_none() && !focused {
        row.push(WidgetNode::text(placeholder).with_style(Style {
            color: Some(tokens.text_muted),
            font_size: Some(font_size),
            text_modifiers: Some(TextModifiers::DIM),
            ..Style::empty()
        }));
    } else if focused {
        let mut cursor = editor.cursor_position.min(editor.text.len());
        while !editor.text.is_char_boundary(cursor) {
            cursor -= 1;
        }
        let (before, after) = editor.text.split_at(cursor);
        if !before.is_empty() {
            row.push(WidgetNode::text(before).with_style(Style {
                color: Some(tokens.text_primary),
                font_size: Some(font_size),
                ..Style::empty()
            }));
        }
        if let Some(comp) = active_preedit {
            row.push(WidgetNode::text(comp).with_style(Style {
                color: Some(tokens.text_primary),
                font_size: Some(font_size),
                text_modifiers: Some(TextModifiers::UNDERLINE),
                ..Style::empty()
            }));
        }
        row.push(WidgetNode::container(vec![]).with_style(Style {
            width: Some(if is_terminal { 0.0 } else { 1.0 }),
            height: Some(if is_terminal { 1.0 } else { font_size }),
            caret_shape: Some(CaretShape::Bar),
            background_color: (!is_terminal).then_some(tokens.border_focus),
            ..Style::empty()
        }));
        if !after.is_empty() {
            row.push(WidgetNode::text(after).with_style(Style {
                color: Some(tokens.text_primary),
                font_size: Some(font_size),
                ..Style::empty()
            }));
        } else if editor.text.is_empty() && active_preedit.is_none() {
            row.push(WidgetNode::text(placeholder).with_style(Style {
                color: Some(tokens.text_muted),
                font_size: Some(font_size),
                text_modifiers: Some(TextModifiers::DIM),
                ..Style::empty()
            }));
        }
    } else {
        row.push(WidgetNode::text(editor.text.clone()).with_style(Style {
            color: Some(tokens.text_primary),
            font_size: Some(font_size),
            ..Style::empty()
        }));
    }

    WidgetNode::container(row).with_style(Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Row,
            main_align: FlexAlign::Start,
            cross_align: FlexAlign::Center,
            gap: 0.0,
        })),
        ..Style::empty()
    })
}

pub(in crate::semantic_surface) fn build_submit_params(
    binding: &ActionBinding,
    submitted: &str,
) -> Value {
    let mut base = binding
        .default_params
        .clone()
        .unwrap_or_else(|| json!({ "value": "" }));
    if let Some(obj) = base.as_object_mut() {
        let field = obj
            .iter()
            .find_map(|(k, v)| (v.as_str() == Some("")).then(|| k.clone()))
            .or_else(|| {
                ["title", "text", "value"]
                    .into_iter()
                    .find(|k| obj.contains_key(*k))
                    .map(ToString::to_string)
            })
            .unwrap_or_else(|| "value".to_string());
        obj.insert(field, Value::String(submitted.to_string()));
        base
    } else {
        json!({ "value": submitted })
    }
}
