use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::render::Renderer;
use ironside_core::scene::{Clip, DrawCall, ImageId, PathOp, RenderScene, TransformOp};
use ironside_core::style::{Border, BorderStyle, Color, Overflow, Style};
use ironside_engine::layout::{
    Constraints, FlexAlign, FlexLayout, LayoutMode, LayoutTree, SceneBuilder,
};
use ironside_engine::runtime::{Runtime, WidgetChanges};
use ironside_reactivity::{Signal, signal};
use ironside_render_terminal::{
    ANSI_RESET, TerminalColorMode, TerminalRenderer, TerminalTextMeasurer, encode_bg, encode_fg,
};

mod part_1;
mod part_2;

struct ClippedCardPage {
    outer_bg: Color,
    inner_bg: Color,
    overflow_child_bg: Color,
    border_fg: Color,
    text_fg: Color,
}

impl Component for ClippedCardPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![
                WidgetNode::container(vec![WidgetNode::text("买牛奶买面包").with_style(Style {
                    color: Some(self.text_fg),
                    ..Style::empty()
                })])
                .with_style(Style {
                    width: Some(16.0),
                    height: Some(1.0),
                    flex_shrink: Some(0.0),
                    ..Style::empty()
                }),
                WidgetNode::container(vec![WidgetNode::text("ABCDEFGHIJKLM").with_style(Style {
                    color: Some(self.text_fg),
                    ..Style::empty()
                })])
                .with_style(Style {
                    width: Some(16.0),
                    height: Some(1.0),
                    flex_shrink: Some(0.0),
                    ..Style::empty()
                }),
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(16.0),
                    height: Some(4.0),
                    flex_shrink: Some(0.0),
                    background_color: Some(self.overflow_child_bg),
                    border: Some(Border {
                        width: 1.0,
                        color: self.border_fg,
                        style: BorderStyle::Solid,
                    }),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                width: Some(9.0),
                height: Some(3.0),
                flex_shrink: Some(0.0),
                background_color: Some(self.inner_bg),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
            WidgetNode::text("OK").with_style(Style {
                color: Some(self.text_fg),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(14.0),
            height: Some(6.0),
            background_color: Some(self.outer_bg),
            border: Some(Border {
                width: 1.0,
                color: self.border_fg,
                style: BorderStyle::Solid,
            }),
            ..Style::empty()
        })
    }
}

struct RoundedCardPage;

impl Component for RoundedCardPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::text("Card").with_style(Style {
            color: Some(Color::white()),
            ..Style::empty()
        })])
        .with_style(Style {
            width: Some(8.0),
            height: Some(3.0),
            background_color: Some(Color::rgb(20, 40, 60)),
            border: Some(Border {
                width: 1.0,
                color: Color::rgb(160, 200, 240),
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(6.0),
            ..Style::empty()
        })
    }
}

fn strip_ansi_sgr(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for esc_ch in chars.by_ref() {
                if esc_ch == 'm' {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

struct ResponsiveSplitPage {
    status: Signal<String>,
}

impl Component for ResponsiveSplitPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let status = self.status.get();
        let border = Border {
            width: 1.0,
            color: Color::rgb(150, 180, 210),
            style: BorderStyle::Solid,
        };

        WidgetNode::container(vec![
            WidgetNode::text(format!("状态:{status}")).with_style(Style {
                height: Some(1.0),
                flex_shrink: Some(0.0),
                color: Some(Color::white()),
                ..Style::empty()
            }),
            WidgetNode::container(vec![
                WidgetNode::container(vec![WidgetNode::text("左").with_style(Style {
                    color: Some(Color::white()),
                    ..Style::empty()
                })])
                .with_style(Style {
                    flex_grow: Some(1.0),
                    border: Some(border),
                    overflow: Some(Overflow::Clip),
                    ..Style::empty()
                }),
                WidgetNode::container(vec![WidgetNode::text("右").with_style(Style {
                    color: Some(Color::white()),
                    ..Style::empty()
                })])
                .with_style(Style {
                    flex_grow: Some(1.0),
                    border: Some(border),
                    overflow: Some(Overflow::Clip),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    cross_align: FlexAlign::Stretch,
                    ..FlexLayout::row()
                })),
                flex_grow: Some(1.0),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                cross_align: FlexAlign::Stretch,
                ..FlexLayout::column()
            })),
            background_color: Some(Color::rgb(15, 20, 30)),
            border: Some(border),
            ..Style::empty()
        })
    }
}
