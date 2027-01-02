use ironside_core::a11y::{APPROVALS_ROOT_KEY, approval_action_key, approval_item_key};
use ironside_core::agent::{ApprovalDecision, ApprovalId, ApprovalRecord};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::semantic::SemanticKey;
use ironside_core::style::{
    Border, BorderSides, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, FontWeight,
    LayoutMode, StateStyle, Style, TextModifiers,
};

use super::super::{
    BG_APPROVAL_BANNER, BG_APPROVE, BG_REJECT, BORDER_APPROVAL, FG_PRIMARY, FG_WARN,
    SemanticViewContext,
};
use super::bind_activation_handler;

pub(in crate::semantic_surface) struct ApprovalPanel {
    pub(in crate::semantic_surface) approvals: Vec<ApprovalRecord>,
    pub(in crate::semantic_surface) view_ctx: SemanticViewContext,
}

impl Component for ApprovalPanel {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let m = self.view_ctx.metrics();
        let is_terminal = m.is_terminal();
        let mut rows = vec![
            WidgetNode::text(format!("▲ 待人工审批 ({})", self.approvals.len())).with_style(
                Style {
                    color: Some(FG_WARN),
                    font_size: Some(m.font_size),
                    font_weight: Some(FontWeight::Bold),
                    height: Some(m.row_height),
                    ..Style::empty()
                },
            ),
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
                    style: if is_terminal {
                        BorderStyle::Rounded
                    } else {
                        BorderStyle::Solid
                    },
                }),
                border_sides: is_terminal.then_some(BorderSides {
                    left: Some(Border {
                        width: 0.5,
                        color: BORDER_APPROVAL,
                        style: BorderStyle::Solid,
                    }),
                    ..BorderSides::default()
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
            font_weight: Some(FontWeight::Bold),
            corner_radius: Some(m.corner_radius),
            font_size: Some(m.font_size),
            states: Some(Box::new(StateStyle {
                focused: Style {
                    text_modifiers: Some(TextModifiers::REVERSE.union(TextModifiers::BOLD)),
                    ..Style::empty()
                },
                ..StateStyle::default()
            })),
            ..Style::empty()
        })
    }
}
