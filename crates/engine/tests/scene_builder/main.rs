use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Point, Rect, Size};
use ironside_core::scene::{Clip, Color, DrawCall};
use ironside_core::style::{Border, BorderStyle, Style};
use ironside_engine::layout::{
    FlexAlign, FlexDirection, FlexLayout, LayoutMode, LayoutTree, MonospaceTextMeasurer, Overflow,
    SceneBuilder,
};
use ironside_engine::runtime::{
    Event, EventPropagation, PointerButton, PointerEvent, Runtime, WidgetChanges,
};
use ironside_reactivity::{Signal, signal};

mod part_1;
mod part_2;

struct PreorderPage;

impl Component for PreorderPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![
                WidgetNode::text("Title"),
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(24.0),
                    height: Some(16.0),
                    background_color: Some(Color::rgb(200, 100, 50)),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    gap: 6.0,
                    ..FlexLayout::row()
                })),
                padding: Some(Insets::all(4.0)),
                background_color: Some(Color::rgb(40, 50, 60)),
                ..Style::empty()
            }),
            WidgetNode::text("Footer"),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::all(10.0)),
            background_color: Some(Color::rgb(10, 20, 30)),
            ..Style::empty()
        })
    }
}

struct PureStructuralTree;

impl Component for PureStructuralTree {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::empty(),
            WidgetNode::placeholder("unstyled-slot").with_style(Style {
                width: Some(40.0),
                height: Some(20.0),
                ..Style::empty()
            }),
            WidgetNode::text(""),
            WidgetNode::container(vec![WidgetNode::empty()]).with_style(Style {
                padding: Some(Insets::all(8.0)),
                width: Some(100.0),
                height: Some(50.0),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            padding: Some(Insets::all(12.0)),
            ..Style::empty()
        })
    }
}

struct StructuralWithSingleVisibleText;

impl Component for StructuralWithSingleVisibleText {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::empty(),
            WidgetNode::container(vec![WidgetNode::text("OnlyVisible")]).with_style(Style {
                padding: Some(Insets::all(6.0)),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            ..Style::empty()
        })
    }
}

struct VisualAttributesShowcase;

impl Component for VisualAttributesShowcase {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let solid_border = Border {
            width: 2.0,
            color: Color::rgb(255, 128, 0),
            style: BorderStyle::Solid,
        };
        let dashed_border = Border {
            width: 1.5,
            color: Color::rgb(0, 120, 215),
            style: BorderStyle::Dashed,
        };
        let dotted_border = Border {
            width: 1.0,
            color: Color::rgb(120, 120, 120),
            style: BorderStyle::Dotted,
        };

        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(Style {
                width: Some(80.0),
                height: Some(30.0),
                border: Some(dashed_border),
                corner_radius: Some(6.0),
                ..Style::empty()
            }),
            WidgetNode::text("Styled").with_style(Style {
                background_color: Some(Color::rgb(240, 245, 255)),
                border: Some(dotted_border),
                corner_radius: Some(4.0),
                color: Some(Color::rgb(20, 40, 160)),
                font_size: Some(18.0),
                ..Style::empty()
            }),
            WidgetNode::text("DefaultSize").with_style(Style {
                color: Some(Color::rgb(10, 150, 30)),
                ..Style::empty()
            }),
            WidgetNode::text("DefaultColor").with_style(Style {
                font_size: Some(22.0),
                ..Style::empty()
            }),
            WidgetNode::placeholder("avatar").with_style(Style {
                width: Some(32.0),
                height: Some(32.0),
                background_color: Some(Color::rgb(180, 190, 200)),
                corner_radius: Some(16.0),
                ..Style::empty()
            }),
            WidgetNode::text("").with_style(Style {
                width: Some(20.0),
                height: Some(10.0),
                background_color: Some(Color::rgb(90, 90, 90)),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 4.0,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::all(8.0)),
            background_color: Some(Color::white()),
            border: Some(solid_border),
            corner_radius: Some(12.0),
            ..Style::empty()
        })
    }
}

struct StyledInnerChip;

impl Component for StyledInnerChip {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::text("Chip").with_style(Style {
            color: Some(Color::white()),
            font_size: Some(16.0),
            ..Style::empty()
        })])
        .with_style(Style {
            padding: Some(Insets::all(6.0)),
            corner_radius: Some(8.0),
            ..Style::empty()
        })
    }
}

struct MidTransparentWrapper;

impl Component for MidTransparentWrapper {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(StyledInnerChip)
    }
}

struct OuterWrapperHost;

impl Component for OuterWrapperHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(MidTransparentWrapper).with_style(Style {
                background_color: Some(Color::rgb(30, 110, 220)),
                border: Some(Border {
                    width: 1.0,
                    color: Color::rgb(15, 60, 140),
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            padding: Some(Insets::all(10.0)),
            ..Style::empty()
        })
    }
}

struct NestedClipPage;

impl Component for NestedClipPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![
                WidgetNode::container(vec![WidgetNode::text("InsideNested")]).with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout::column())),
                    width: Some(100.0),
                    height: Some(60.0),
                    padding: Some(Insets::all(4.0)),
                    background_color: Some(Color::rgb(220, 230, 240)),
                    corner_radius: Some(4.0),
                    overflow: Some(Overflow::Clip),
                    ..Style::empty()
                }),
                WidgetNode::text("InsideOuter"),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    gap: 6.0,
                    ..FlexLayout::column()
                })),
                width: Some(200.0),
                height: Some(120.0),
                padding: Some(Insets::all(8.0)),
                background_color: Some(Color::rgb(245, 245, 245)),
                corner_radius: Some(10.0),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
            WidgetNode::text("Outside"),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 8.0,
                ..FlexLayout::column()
            })),
            ..Style::empty()
        })
    }
}

struct EmptyClipContainers;

impl Component for EmptyClipContainers {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![
                WidgetNode::empty(),
                WidgetNode::text(""),
                WidgetNode::container(vec![WidgetNode::empty()]).with_style(Style {
                    width: Some(40.0),
                    height: Some(20.0),
                    overflow: Some(Overflow::Clip),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                width: Some(100.0),
                height: Some(50.0),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
            WidgetNode::container(vec![
                WidgetNode::empty(),
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(20.0),
                    height: Some(20.0),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                width: Some(100.0),
                height: Some(50.0),
                background_color: Some(Color::rgb(200, 210, 220)),
                corner_radius: Some(6.0),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            ..Style::empty()
        })
    }
}

#[derive(Clone)]
struct BannerState {
    label: String,
    height: f32,
    bg: Color,
    text_color: Color,
    font_size: f32,
    clip: bool,
}

struct ReactiveBannerPage {
    state: Signal<BannerState>,
}

impl Component for ReactiveBannerPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let s = self.state.get();
        WidgetNode::container(vec![
            WidgetNode::container(vec![WidgetNode::text(s.label).with_style(Style {
                color: Some(s.text_color),
                font_size: Some(s.font_size),
                ..Style::empty()
            })])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                width: Some(180.0),
                height: Some(s.height),
                padding: Some(Insets::all(6.0)),
                background_color: Some(s.bg),
                corner_radius: Some(8.0),
                overflow: Some(if s.clip {
                    Overflow::Clip
                } else {
                    Overflow::Visible
                }),
                ..Style::empty()
            }),
            WidgetNode::text("Footer"),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 10.0,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::all(10.0)),
            ..Style::empty()
        })
    }
}

struct PaddedAndInvisibleStylesPage;

impl Component for PaddedAndInvisibleStylesPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![WidgetNode::container(vec![]).with_style(Style {
                width: Some(40.0),
                height: Some(20.0),
                background_color: Some(Color::transparent()),
                border: Some(Border {
                    width: 0.0,
                    color: Color::rgb(255, 0, 0),
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            })])
            .with_style(Style {
                width: Some(100.0),
                height: Some(40.0),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
            WidgetNode::text("Padded").with_style(Style {
                padding: Some(Insets {
                    top: 6.0,
                    right: 12.0,
                    bottom: 6.0,
                    left: 10.0,
                }),
                background_color: Some(Color::rgb(40, 80, 120)),
                color: Some(Color::white()),
                font_size: Some(-5.0),
                corner_radius: Some(-2.0),
                ..Style::empty()
            }),
        ])
    }
}

struct ClickableCounterPage {
    clicks: Signal<usize>,
}

impl Component for ClickableCounterPage {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let clicks = self.clicks;
        ctx.on_event(move |event| {
            if matches!(event, Event::Pointer(_)) {
                clicks.set(clicks.get() + 1);
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let count = self.clicks.get();
        WidgetNode::container(vec![
            WidgetNode::text(format!("Clicks:{count}")).with_style(Style {
                color: Some(Color::white()),
                font_size: Some(16.0),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            width: Some(120.0),
            height: Some(40.0),
            padding: Some(Insets::all(8.0)),
            background_color: Some(if count == 0 {
                Color::rgb(60, 60, 60)
            } else {
                Color::rgb(30, 140, 70)
            }),
            ..Style::empty()
        })
    }
}
