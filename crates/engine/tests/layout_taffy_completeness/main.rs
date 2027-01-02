use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

use common::{assert_geom, fixed_box, flex_col, flex_row, id, measurer_10x20, stack_style};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Point, Size, Transform};
use ironside_core::i18n::LocaleId;
use ironside_core::style::{
    Border, BorderSides, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, GridLayout,
    GridTrack, GridTrackMax, LayoutDirection, LayoutMode, MarginAuto, Overflow, StackAlign, Style,
};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::signal;

mod part_1;
mod part_2;
mod part_3;

#[allow(dead_code)]
mod common {
    include!("../common/mod.rs");
}

fn solid_border(width: f32) -> Border {
    Border {
        width,
        color: Color::rgb(80, 90, 100),
        style: BorderStyle::Solid,
    }
}

struct IndependentOverflowApp;

impl Component for IndependentOverflowApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        // Box A: clips X only, allows Y overflow.
        let clip_x_only =
            WidgetNode::container(vec![WidgetNode::container(vec![]).with_style(Style {
                flex_shrink: Some(0.0),
                ..fixed_box(160.0, 120.0)
            })])
            .with_style(Style {
                overflow_x: Some(Overflow::Clip),
                overflow_y: Some(Overflow::Visible),
                ..fixed_box(80.0, 50.0)
            });

        // Box B: Overflow::Auto clips both axes and scrolls content.
        let scroll_auto = WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(Style {
                flex_shrink: Some(0.0),
                ..fixed_box(80.0, 50.0)
            }),
            WidgetNode::container(vec![]).with_style(Style {
                flex_shrink: Some(0.0),
                ..fixed_box(80.0, 50.0)
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            overflow: Some(Overflow::Auto),
            ..fixed_box(80.0, 50.0)
        });

        WidgetNode::container(vec![clip_x_only, scroll_auto]).with_style(Style {
            width: Some(300.0),
            height: Some(200.0),
            ..flex_row(40.0)
        })
    }
}

struct TransformHitTestApp;

impl Component for TransformHitTestApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        // [0] Translated box: layout (0, 0, 40, 40) -> screen (150, 50, 40, 40)
        let translated = WidgetNode::container(vec![]).with_style(Style {
            transform: Some(Transform::translate(150.0, 50.0)),
            ..fixed_box(40.0, 40.0)
        });

        // [1] Scaled 2x box: layout (0, 40, 40, 20), center (20, 50) -> screen (0, 40) expanded to (0..40, 30..70)
        // Place with margin so center is well inside canvas: layout (60, 100, 40, 20), center (80, 110)
        // -> scaled 2x covers (40..120, 90..130).
        let scaled = WidgetNode::container(vec![]).with_style(Style {
            margin: Some(Insets::new(60.0, 0.0, 0.0, 60.0)),
            transform: Some(Transform::scale(2.0, 2.0)),
            ..fixed_box(40.0, 20.0)
        });

        // [2] Rotated 90 deg bar: layout (60, 160, 80, 20), center (100, 170)
        // -> rotated 90 deg covers (90..110, 130..210).
        let rotated_90 = WidgetNode::container(vec![]).with_style(Style {
            margin: Some(Insets::new(40.0, 0.0, 0.0, 60.0)),
            transform: Some(Transform::rotate(FRAC_PI_2)),
            ..fixed_box(80.0, 20.0)
        });

        // [3] Rotated 45 deg square: layout (200, 200, 100, 100), center (250, 250)
        // Diamond extends vertically/horizontally to 250 +/- 50*sqrt(2) ~= 250 +/- 70.71.
        let rotated_45 = WidgetNode::container(vec![]).with_style(Style {
            margin: Some(Insets::new(20.0, 0.0, 0.0, 200.0)),
            transform: Some(Transform::rotate(FRAC_PI_4)),
            ..fixed_box(100.0, 100.0)
        });

        // [4] Singular zero-scale box: never hittable, must not NaN/panic.
        let singular = WidgetNode::container(vec![]).with_style(Style {
            transform: Some(Transform::scale(0.0, 1.0)),
            ..fixed_box(40.0, 40.0)
        });

        WidgetNode::container(vec![translated, scaled, rotated_90, rotated_45, singular])
            .with_style(Style {
                width: Some(400.0),
                height: Some(400.0),
                ..flex_col(0.0)
            })
    }
}

struct ClippedTranslatedApp;

impl Component for ClippedTranslatedApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        // Parent clip box (0, 0, 100, 100) contains child (0, 0, 60, 60) translated +70px right -> visual x in [70, 130).
        // Ancestor clip cuts off x >= 100!
        WidgetNode::container(vec![
            WidgetNode::container(vec![WidgetNode::container(vec![]).with_style(Style {
                transform: Some(Transform::translate(70.0, 0.0)),
                ..fixed_box(60.0, 60.0)
            })])
            .with_style(Style {
                overflow: Some(Overflow::Clip),
                ..fixed_box(100.0, 100.0)
            }),
        ])
        .with_style(fixed_box(200.0, 100.0))
    }
}

struct NestedTransformsApp;

impl Component for NestedTransformsApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        // Parent (0, 0, 100, 100) translated by (+80, +50) -> visual (80..180, 50..150).
        // Child at local (20, 40, 60, 20), center (50, 50), rotated 90° -> local (40..60, 20..80)
        // -> screen (120..140, 70..130).
        let child = WidgetNode::container(vec![]).with_style(Style {
            margin: Some(Insets::new(40.0, 0.0, 0.0, 20.0)),
            transform: Some(Transform::rotate(FRAC_PI_2)),
            ..fixed_box(60.0, 20.0)
        });
        let parent = WidgetNode::container(vec![child]).with_style(Style {
            transform: Some(Transform::translate(80.0, 50.0)),
            ..fixed_box(100.0, 100.0)
        });
        WidgetNode::container(vec![parent]).with_style(fixed_box(300.0, 300.0))
    }
}
