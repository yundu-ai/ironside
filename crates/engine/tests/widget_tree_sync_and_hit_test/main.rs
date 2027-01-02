use std::cell::RefCell;
use std::rc::Rc;

use common::{assert_geom, fixed_box, flex_col, flex_row, measurer_10x20, stack_style};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Point, Size};
use ironside_core::style::Style;
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetKind;
use ironside_engine::layout::{
    Constraints, FlexAlign, FlexDirection, FlexLayout, LayoutMode, LayoutTree, Overflow, StackAlign,
};
use ironside_engine::runtime::{
    ChangeSubscription, Event, EventPropagation, PointerButton, PointerEvent, Runtime,
    WidgetChanges,
};
use ironside_reactivity::{Signal, signal};

mod part_1;
mod part_2;
mod part_3;

#[allow(dead_code)]
mod common {
    include!("../common/mod.rs");
}

fn capture_changes(rt: &Runtime) -> (Rc<RefCell<Option<WidgetChanges>>>, ChangeSubscription) {
    let slot: Rc<RefCell<Option<WidgetChanges>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&slot);
    let sub = rt.subscribe_changes(move |c| *sink.borrow_mut() = Some(c.clone()));
    (slot, sub)
}

struct NestedStyledPage;

impl Component for NestedStyledPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![
                WidgetNode::placeholder("icon").with_style(fixed_box(40.0, 40.0)),
                WidgetNode::text("Hello").with_style(Style {
                    flex_grow: Some(1.0),
                    ..Style::empty()
                }),
                WidgetNode::container(vec![]).with_style(fixed_box(60.0, 40.0)),
            ])
            .with_style(Style {
                height: Some(40.0),
                ..flex_row(12.0)
            }),
            WidgetNode::container(vec![WidgetNode::text("world")]).with_style(Style {
                padding: Some(Insets::all(6.0)),
                flex_grow: Some(1.0),
                ..flex_col(0.0)
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::all(10.0)),
            ..Style::empty()
        })
    }
}

struct SimpleLeafComponent(&'static str);

impl Component for SimpleLeafComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::text(self.0)
    }
}

struct InnerConcreteBox;
impl Component for InnerConcreteBox {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::text("Fill")]).with_style(Style {
            height: Some(60.0),
            padding: Some(Insets::all(5.0)),
            ..Style::empty()
        })
    }
}

struct InnerTransparentWrapper;
impl Component for InnerTransparentWrapper {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(InnerConcreteBox)
    }
}

struct OuterTransparentWrapper;
impl Component for OuterTransparentWrapper {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(InnerTransparentWrapper)
    }
}

struct RowWithNestedWrapper;
impl Component for RowWithNestedWrapper {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(fixed_box(80.0, 60.0)),
            WidgetNode::component(OuterTransparentWrapper).with_style(Style {
                flex_grow: Some(1.0),
                ..Style::empty()
            }),
            WidgetNode::container(vec![]).with_style(fixed_box(50.0, 60.0)),
        ])
        .with_style(Style {
            width: Some(300.0),
            height: Some(60.0),
            ..flex_row(10.0)
        })
    }
}

struct StackWithTransparentWrapper;
impl Component for StackWithTransparentWrapper {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(fixed_box(160.0, 80.0)),
            WidgetNode::component(OuterTransparentWrapper).with_style(fixed_box(40.0, 20.0)),
        ])
        .with_style(Style {
            width: Some(160.0),
            height: Some(80.0),
            ..stack_style(StackAlign::BottomEnd)
        })
    }
}

struct EmptyComponent;
impl Component for EmptyComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::empty()
    }
}

struct WrappedEmptyComponent;
impl Component for WrappedEmptyComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(EmptyComponent)
    }
}

struct ColumnWithEmptyBranches;
impl Component for ColumnWithEmptyBranches {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("A"),
            WidgetNode::empty(),
            WidgetNode::component(WrappedEmptyComponent),
            WidgetNode::text("B"),
        ])
        .with_style(flex_col(10.0))
    }
}

#[derive(Clone)]
struct ItemSpec {
    key: &'static str,
    label: &'static str,
    width: f32,
    has_sub_badge: bool,
}

impl ItemSpec {
    const fn new(key: &'static str, label: &'static str, width: f32, has_sub_badge: bool) -> Self {
        Self {
            key,
            label,
            width,
            has_sub_badge,
        }
    }
}

struct ItemCard(ItemSpec);
impl Component for ItemCard {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut children = vec![WidgetNode::text(self.0.label)];
        if self.0.has_sub_badge {
            children.push(
                WidgetNode::container(vec![WidgetNode::text("B")])
                    .with_style(fixed_box(20.0, 20.0)),
            );
        }
        WidgetNode::container(children).with_style(Style {
            width: Some(self.0.width),
            height: Some(30.0),
            ..flex_row(6.0)
        })
    }
}

struct DynamicListApp {
    items: Signal<Vec<ItemSpec>>,
}

impl Component for DynamicListApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let children = self
            .items
            .get()
            .into_iter()
            .map(|spec| WidgetNode::keyed_component(spec.key, ItemCard(spec)))
            .collect();
        WidgetNode::container(children).with_style(flex_col(10.0))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotMode {
    Hidden,
    Text,
    WrappedBox,
}

struct ToggleTarget(Signal<SlotMode>);
impl Component for ToggleTarget {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        match self.0.get() {
            SlotMode::Hidden => WidgetNode::empty(),
            SlotMode::Text => WidgetNode::text("Middle"),
            SlotMode::WrappedBox => WidgetNode::component(InnerConcreteBox),
        }
    }
}

struct MiddleSlotWrapper(Signal<SlotMode>);
impl Component for MiddleSlotWrapper {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(ToggleTarget(self.0))
    }
}

struct ToggleHost(Signal<SlotMode>);
impl Component for ToggleHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("Top"),
            WidgetNode::component(MiddleSlotWrapper(self.0)),
            WidgetNode::text("Bottom"),
        ])
        .with_style(flex_col(10.0))
    }
}

struct AdjacentFlexRow;
impl Component for AdjacentFlexRow {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(fixed_box(100.0, 50.0)),
            WidgetNode::container(vec![]).with_style(fixed_box(0.0, 50.0)),
            WidgetNode::container(vec![]).with_style(fixed_box(100.0, 50.0)),
        ])
        .with_style(Style {
            width: Some(220.0),
            height: Some(80.0),
            padding: Some(Insets::new(10.0, 10.0, 20.0, 10.0)),
            ..flex_row(0.0)
        })
    }
}

struct BadgeBox;
impl Component for BadgeBox {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![]).with_style(fixed_box(40.0, 40.0))
    }
}

struct BadgeWrapper;
impl Component for BadgeWrapper {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(BadgeBox)
    }
}

struct OverlappingStackPage;
impl Component for OverlappingStackPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(fixed_box(200.0, 120.0)),
            WidgetNode::container(vec![]).with_style(fixed_box(120.0, 80.0)),
            WidgetNode::component(BadgeWrapper),
            WidgetNode::empty(),
        ])
        .with_style(Style {
            width: Some(200.0),
            height: Some(120.0),
            ..stack_style(StackAlign::Center)
        })
    }
}

struct OverflowHitTestPage;
impl Component for OverflowHitTestPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let clipped_branch = WidgetNode::container(vec![
            WidgetNode::container(vec![WidgetNode::container(vec![]).with_style(Style {
                flex_shrink: Some(0.0),
                ..fixed_box(100.0, 100.0)
            })])
            .with_style(Style {
                flex_shrink: Some(0.0),
                margin: Some(Insets::new(0.0, 0.0, 0.0, 50.0)),
                overflow: Some(Overflow::Clip),
                ..fixed_box(100.0, 100.0)
            }),
        ])
        .with_style(Style {
            overflow: Some(Overflow::Clip),
            ..fixed_box(100.0, 60.0)
        });

        let visible_branch =
            WidgetNode::container(vec![WidgetNode::container(vec![]).with_style(Style {
                flex_shrink: Some(0.0),
                ..fixed_box(120.0, 90.0)
            })])
            .with_style(Style {
                overflow: Some(Overflow::Visible),
                ..fixed_box(60.0, 40.0)
            });

        WidgetNode::container(vec![clipped_branch, visible_branch]).with_style(Style {
            width: Some(300.0),
            height: Some(120.0),
            ..flex_row(60.0)
        })
    }
}

struct ActionButtonBody(&'static str);
impl Component for ActionButtonBody {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::text(self.0)]).with_style(Style {
            padding: Some(Insets::all(8.0)),
            ..fixed_box(100.0, 36.0)
        })
    }
}

struct ActionButtonWrapper {
    count: Signal<u32>,
    expanded: Signal<bool>,
}

impl Component for ActionButtonWrapper {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let count = self.count;
        let expanded = self.expanded;
        ctx.on_event(move |event| {
            if matches!(
                event,
                Event::Pointer(PointerEvent {
                    button: PointerButton::Left,
                    ..
                })
            ) {
                count.set(count.get() + 1);
                expanded.set(!expanded.get());
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        WidgetNode::component(ActionButtonBody("Toggle"))
    }
}

struct ExpandablePanel(Signal<bool>);
impl Component for ExpandablePanel {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        if self.0.get() {
            WidgetNode::container(vec![WidgetNode::text("Details")]).with_style(Style {
                padding: Some(Insets::all(8.0)),
                ..fixed_box(200.0, 60.0)
            })
        } else {
            WidgetNode::empty()
        }
    }
}

struct InteractiveCounterPage {
    count: Signal<u32>,
    expanded: Signal<bool>,
}

impl Component for InteractiveCounterPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let display_value = 10_u32.pow(self.count.get());
        WidgetNode::container(vec![
            WidgetNode::text(format!("Count: {display_value}")),
            WidgetNode::component(ActionButtonWrapper {
                count: self.count,
                expanded: self.expanded,
            }),
            WidgetNode::component(ExpandablePanel(self.expanded)),
            WidgetNode::container(vec![WidgetNode::text("Footer")])
                .with_style(fixed_box(120.0, 30.0)),
        ])
        .with_style(Style {
            padding: Some(Insets::all(10.0)),
            ..flex_col(10.0)
        })
    }
}
