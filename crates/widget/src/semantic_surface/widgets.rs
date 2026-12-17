use ironside_core::a11y::{APPROVALS_ROOT_KEY, approval_action_key, approval_item_key};
use ironside_core::agent::{ApprovalDecision, ApprovalId, ApprovalRecord};
use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerEventKind, WidgetNode,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{ActionBinding, SemanticKey, SemanticNode};
use ironside_core::style::{
    Border, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};
use serde_json::{Value, json};

use super::{
    BG_APPROVAL_BANNER, BG_APPROVE, BG_BUTTON, BG_PANEL, BG_REJECT, BORDER_APPROVAL,
    BORDER_FOCUSED, BORDER_NORMAL, FG_MUTED, FG_PRIMARY, FG_WARN, SemanticViewContext,
};

fn bind_activation_handler(ctx: &mut BuildContext, on_activate: impl Fn() + 'static) {
    ctx.set_focusable(true);
    ctx.on_event(move |event| match event {
        Event::Pointer(p) if p.kind == PointerEventKind::Down => {
            on_activate();
            EventPropagation::Stop
        }
        Event::Keyboard(kb) if kb.key == Key::Enter => {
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
            min_width: Some(m.button_min_width),
            font_size: Some(m.font_size),
            color: Some(Color::white()),
            background_color: Some(bg),
            corner_radius: Some(m.corner_radius),
            padding: (m.corner_radius > 0.0).then_some(Insets {
                top: 4.0,
                bottom: 4.0,
                left: 8.0,
                right: 8.0,
            }),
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
        let prefix = if checked { "[x]" } else { "[ ]" };
        let label = self
            .node
            .label
            .as_deref()
            .or(self.node.value.as_deref())
            .unwrap_or("");
        let m = self.view_ctx.metrics();

        WidgetNode::text(format!("{prefix} {label}")).with_style(Style {
            flex_grow: Some(1.0),
            color: Some(if checked {
                Color::rgb(100, 220, 140)
            } else {
                FG_PRIMARY
            }),
            font_size: Some(m.font_size),
            ..Style::empty()
        })
    }
}

pub(super) struct SemanticTextInput {
    pub(super) node: SemanticNode,
    pub(super) view_ctx: SemanticViewContext,
}

impl Component for SemanticTextInput {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let key = self.node.key.clone();
        let initial_value = self.node.value.clone().unwrap_or_default();
        let binding = self.node.actions.first().cloned();
        let view_ctx = self.view_ctx.clone();

        ctx.on_event(move |event| match event {
            Event::Focus(focus) => {
                if focus.focused {
                    view_ctx.acquire_or_renew_lease(&key);
                } else {
                    view_ctx.release_lease(&key);
                }
                EventPropagation::Stop
            }
            Event::Ime(ime) => {
                if let ironside_core::component::ImeEventKind::Commit(text) = &ime.kind {
                    let mut draft = view_ctx.draft_for(&key, &initial_value);
                    draft.push_str(text);
                    view_ctx.set_draft(&key, draft);
                    view_ctx.acquire_or_renew_lease(&key);
                }
                EventPropagation::Stop
            }
            Event::Keyboard(kb) => {
                match &kb.key {
                    Key::Character(text)
                        if !kb.modifiers.ctrl && !kb.modifiers.alt && !kb.modifiers.meta =>
                    {
                        let mut draft = view_ctx.draft_for(&key, &initial_value);
                        draft.push_str(text);
                        view_ctx.set_draft(&key, draft);
                        view_ctx.acquire_or_renew_lease(&key);
                    }
                    Key::Backspace => {
                        let mut draft = view_ctx.draft_for(&key, &initial_value);
                        draft.pop();
                        view_ctx.set_draft(&key, draft);
                        view_ctx.acquire_or_renew_lease(&key);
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
        let focused = self.view_ctx.is_key_focused(&self.node.key);
        let fallback = self.node.value.as_deref().unwrap_or("");
        let draft = self.view_ctx.draft_for(&self.node.key, fallback);
        let placeholder = self
            .node
            .label
            .as_deref()
            .unwrap_or("输入内容后按 Enter...");
        let (display, fg) = if draft.is_empty() && !focused {
            (format!("> {placeholder}"), FG_MUTED)
        } else if focused {
            (format!("> {draft}_"), FG_PRIMARY)
        } else {
            (format!("> {draft}"), FG_PRIMARY)
        };

        WidgetNode::container(vec![WidgetNode::text(display).with_style(Style {
            color: Some(fg),
            font_size: Some(m.font_size),
            ..Style::empty()
        })])
        .with_style(Style {
            flex_grow: Some(1.0),
            height: Some(m.input_height),
            padding: Some(Insets::all(m.padding)),
            overflow: Some(Overflow::Clip),
            background_color: Some(BG_PANEL),
            corner_radius: Some(m.corner_radius),
            border: Some(Border {
                width: 1.0,
                color: if focused {
                    BORDER_FOCUSED
                } else {
                    BORDER_NORMAL
                },
                style: BorderStyle::Solid,
            }),
            ..Style::empty()
        })
    }
}

pub(super) fn build_submit_params(binding: &ActionBinding, submitted: &str) -> Value {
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

pub(super) struct ApprovalPanel {
    pub(super) approvals: Vec<ApprovalRecord>,
    pub(super) view_ctx: SemanticViewContext,
}

impl Component for ApprovalPanel {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let m = self.view_ctx.metrics();
        let mut rows = vec![
            WidgetNode::text(format!("待人工审批 ({})", self.approvals.len())).with_style(Style {
                color: Some(FG_WARN),
                font_size: Some(m.font_size),
                height: Some(m.row_height),
                ..Style::empty()
            }),
        ];

        for record in &self.approvals {
            let row = WidgetNode::container(vec![
                WidgetNode::text(format!("{} {}", record.id, record.impact_summary)).with_style(
                    Style {
                        flex_grow: Some(1.0),
                        color: Some(FG_PRIMARY),
                        font_size: Some(m.font_size),
                        ..Style::empty()
                    },
                ),
                WidgetNode::keyed_component(
                    format!("approve-{}", record.id.value()),
                    ApprovalDecisionButton {
                        approval_id: record.id,
                        approve: true,
                        view_ctx: self.view_ctx.clone(),
                    },
                )
                .with_semantic_key(approval_action_key(record.id, "approve")),
                WidgetNode::keyed_component(
                    format!("reject-{}", record.id.value()),
                    ApprovalDecisionButton {
                        approval_id: record.id,
                        approve: false,
                        view_ctx: self.view_ctx.clone(),
                    },
                )
                .with_semantic_key(approval_action_key(record.id, "reject")),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    main_align: FlexAlign::SpaceBetween,
                    cross_align: FlexAlign::Center,
                    gap: m.gap,
                })),
                height: Some(m.row_height),
                ..Style::empty()
            })
            .with_semantic_key(approval_item_key(record.id));
            rows.push(row);
        }

        WidgetNode::container(rows)
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Stretch,
                    gap: m.gap,
                })),
                padding: Some(Insets::all(m.padding)),
                background_color: Some(BG_APPROVAL_BANNER),
                corner_radius: Some(m.corner_radius),
                border: Some(Border {
                    width: 1.0,
                    color: BORDER_APPROVAL,
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            })
            .with_semantic_key(
                SemanticKey::new(APPROVALS_ROOT_KEY).expect("valid synthetic approvals key"),
            )
    }
}

struct ApprovalDecisionButton {
    approval_id: ApprovalId,
    approve: bool,
    view_ctx: SemanticViewContext,
}

impl Component for ApprovalDecisionButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let view_ctx = self.view_ctx.clone();
        let id = self.approval_id;
        let approve = self.approve;
        bind_activation_handler(ctx, move || {
            let decision = if approve {
                ApprovalDecision::Approve {
                    reason: Some("approved in UI".into()),
                }
            } else {
                ApprovalDecision::Reject {
                    reason: "rejected in UI".into(),
                }
            };
            view_ctx.decide_approval(id, decision);
        });

        let m = self.view_ctx.metrics();
        let (label, bg) = if self.approve {
            ("[批准]", BG_APPROVE)
        } else {
            ("[拒绝]", BG_REJECT)
        };
        WidgetNode::text(label).with_style(Style {
            min_width: Some(m.button_min_width),
            color: Some(Color::white()),
            background_color: Some(bg),
            corner_radius: Some(m.corner_radius),
            font_size: Some(m.font_size),
            ..Style::empty()
        })
    }
}
