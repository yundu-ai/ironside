use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Point, Rect, Size};
use ironside_core::scene::DrawCall;
use ironside_core::style::{
    Color, FlexAlign, FlexDirection, FlexLayout, FlexWrap, GridLayout, GridTrack, LayoutMode,
    StackAlign, StackLayout, Style,
};
use ironside_core::text::TextAlign;
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::{
    DragEventKind, DragPayload, DropEffect, Event, EventPropagation, Runtime,
};
use ironside_reactivity::Signal;

mod part_1;

fn assert_rect_near(actual: Rect<f32>, expected: Rect<f32>, label: &str) {
    assert!(
        (actual.x - expected.x).abs() < 1e-2
            && (actual.y - expected.y).abs() < 1e-2
            && (actual.width - expected.width).abs() < 1e-2
            && (actual.height - expected.height).abs() < 1e-2,
        "{label}: expected {expected:?}, got {actual:?}"
    );
}

struct PercentAndAspectApp;

impl Component for PercentAndAspectApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(Style {
                width_percent: Some(50.0),
                height_percent: Some(25.0),
                ..Style::default()
            }),
            WidgetNode::container(vec![]).with_style(Style {
                width: Some(160.0),
                aspect_ratio: Some(2.0),
                ..Style::default()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(400.0),
            height: Some(200.0),
            ..Style::default()
        })
    }
}

struct FlexWrapBasisAlignApp;

impl Component for FlexWrapBasisAlignApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            // Row 1: wrap test with flex_basis
            WidgetNode::container(vec![
                WidgetNode::container(vec![]).with_style(Style {
                    flex_basis: Some(120.0),
                    height: Some(30.0),
                    ..Style::default()
                }),
                WidgetNode::container(vec![]).with_style(Style {
                    flex_basis: Some(120.0),
                    height: Some(30.0),
                    ..Style::default()
                }),
                WidgetNode::container(vec![]).with_style(Style {
                    flex_basis: Some(120.0),
                    height: Some(30.0),
                    ..Style::default()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::row())),
                flex_wrap: Some(FlexWrap::Wrap),
                width: Some(250.0),
                ..Style::default()
            }),
            // Row 2: align_self overrides parent cross_align (Start)
            WidgetNode::container(vec![
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(40.0),
                    height: Some(20.0),
                    align_self: Some(FlexAlign::Start),
                    ..Style::default()
                }),
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(40.0),
                    height: Some(20.0),
                    align_self: Some(FlexAlign::Center),
                    ..Style::default()
                }),
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(40.0),
                    height: Some(20.0),
                    align_self: Some(FlexAlign::End),
                    ..Style::default()
                }),
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(40.0),
                    align_self: Some(FlexAlign::Stretch),
                    ..Style::default()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Start,
                    gap: 0.0,
                })),
                width: Some(250.0),
                height: Some(100.0),
                ..Style::default()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(250.0),
            height: Some(200.0),
            ..Style::default()
        })
    }
}

struct GridSpanApp;

impl Component for GridSpanApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(Style {
                grid_column_span: Some(2),
                ..Style::default()
            }),
            WidgetNode::container(vec![]).with_style(Style {
                grid_row_span: Some(2),
                ..Style::default()
            }),
            WidgetNode::container(vec![]),
            WidgetNode::container(vec![]),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Grid(GridLayout {
                columns: vec![
                    GridTrack::Px(100.0),
                    GridTrack::Px(100.0),
                    GridTrack::Px(100.0),
                ],
                rows: vec![GridTrack::Px(40.0), GridTrack::Px(40.0)],
                column_gap: 10.0,
                row_gap: 5.0,
            })),
            width: Some(320.0),
            height: Some(85.0),
            ..Style::default()
        })
    }
}

struct ZIndexStackApp;

impl Component for ZIndexStackApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        // Overlapping boxes in a Stack:
        // [0] z=10 (red)
        // [1] z=0  (green)
        // [2] z=10 (blue)  -- ties with [0], declared later => painted AFTER [0], hit FIRST!
        // [3] z=-5 (white) -- lowest z => painted FIRST, hit LAST!
        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(Style {
                width: Some(100.0),
                height: Some(100.0),
                z_index: Some(10),
                background_color: Some(Color::rgb(255, 0, 0)),
                ..Style::default()
            }),
            WidgetNode::container(vec![]).with_style(Style {
                width: Some(100.0),
                height: Some(100.0),
                background_color: Some(Color::rgb(0, 255, 0)),
                ..Style::default()
            }),
            WidgetNode::container(vec![]).with_style(Style {
                width: Some(100.0),
                height: Some(100.0),
                z_index: Some(10),
                background_color: Some(Color::rgb(0, 0, 255)),
                ..Style::default()
            }),
            WidgetNode::container(vec![]).with_style(Style {
                width: Some(100.0),
                height: Some(100.0),
                z_index: Some(-5),
                background_color: Some(Color::rgb(255, 255, 255)),
                ..Style::default()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Stack(StackLayout {
                align: StackAlign::TopStart,
            })),
            width: Some(100.0),
            height: Some(100.0),
            ..Style::default()
        })
    }
}

struct TextAlignApp;

impl Component for TextAlignApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("Hi").with_style(Style {
                width: Some(100.0),
                height: Some(20.0),
                padding: Some(Insets::horizontal(10.0)),
                text_align: Some(TextAlign::Left),
                ..Style::default()
            }),
            WidgetNode::text("Hi").with_style(Style {
                width: Some(100.0),
                height: Some(20.0),
                padding: Some(Insets::horizontal(10.0)),
                text_align: Some(TextAlign::Center),
                ..Style::default()
            }),
            WidgetNode::text("Hi").with_style(Style {
                width: Some(100.0),
                height: Some(20.0),
                padding: Some(Insets::horizontal(10.0)),
                text_align: Some(TextAlign::Right),
                ..Style::default()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(100.0),
            height: Some(60.0),
            ..Style::default()
        })
    }
}

#[derive(Clone)]
struct DragTile {
    name: &'static str,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for DragTile {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let name = self.name;
        let log = Rc::clone(&self.log);
        ctx.on_event(move |event| {
            if let Event::Drag(drag) = event {
                let entry = match &drag.kind {
                    DragEventKind::Start { payload, .. } => {
                        format!("{name}:Start({})", payload.data)
                    }
                    DragEventKind::Enter { payload, .. } => {
                        format!("{name}:Enter({})", payload.data)
                    }
                    DragEventKind::Over { payload, .. } => {
                        format!("{name}:Over({})", payload.data)
                    }
                    DragEventKind::Leave => format!("{name}:Leave"),
                    DragEventKind::Drop { payload, .. } => {
                        format!("{name}:Drop({})", payload.data)
                    }
                    DragEventKind::End { dropped } => format!("{name}:End({dropped})"),
                };
                log.borrow_mut().push(entry);
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        WidgetNode::container(vec![]).with_style(Style {
            width: Some(100.0),
            height: Some(60.0),
            ..Style::default()
        })
    }
}

struct DndBoardApp {
    show_source: Signal<bool>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for DndBoardApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut children = Vec::new();
        if self.show_source.get() {
            children.push(WidgetNode::keyed_component(
                "source",
                DragTile {
                    name: "source",
                    log: Rc::clone(&self.log),
                },
            ));
        }
        children.push(WidgetNode::keyed_component(
            "target_a",
            DragTile {
                name: "target_a",
                log: Rc::clone(&self.log),
            },
        ));
        children.push(WidgetNode::keyed_component(
            "target_b",
            DragTile {
                name: "target_b",
                log: Rc::clone(&self.log),
            },
        ));
        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::row())),
            width: Some(300.0),
            height: Some(60.0),
            ..Style::default()
        })
    }
}
