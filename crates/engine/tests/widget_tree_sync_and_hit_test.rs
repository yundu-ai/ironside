use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Point, Rect, Size};
use ironside_core::style::Style;
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetKind;
use ironside_engine::layout::{
    Constraints, FlexAlign, FlexDirection, FlexLayout, LayoutMode, LayoutTree,
    MonospaceTextMeasurer, Overflow, StackAlign, StackLayout,
};
use ironside_engine::runtime::{
    Event, EventPropagation, PointerButton, PointerEvent, Runtime, WidgetChanges,
};
use ironside_reactivity::{Signal, signal};

const EPS: f32 = 1e-3;

fn assert_rect_approx(actual: Rect<f32>, expected: Rect<f32>, label: &str) {
    assert!(
        (actual.x - expected.x).abs() < EPS
            && (actual.y - expected.y).abs() < EPS
            && (actual.width - expected.width).abs() < EPS
            && (actual.height - expected.height).abs() < EPS,
        "{label}: expected {:?}, got {:?}",
        expected,
        actual
    );
}

fn fixed_box(width: f32, height: f32) -> Style {
    Style {
        width: Some(width),
        height: Some(height),
        ..Style::empty()
    }
}

// ============================================================================
// Slice 1: 全量 sync_widget_tree + compute(Size) 与全局逻辑坐标断言
// ============================================================================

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
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    gap: 12.0,
                    ..FlexLayout::row()
                })),
                height: Some(40.0),
                ..Style::empty()
            }),
            WidgetNode::container(vec![WidgetNode::text("world")]).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                padding: Some(Insets::all(6.0)),
                flex_grow: Some(1.0),
                ..Style::empty()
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

#[test]
fn full_sync_nested_styled_widget_tree_computes_exact_global_geometry() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(NestedStyledPage);
    let tree = rt.widget_tree().expect("mounted tree");

    let header_id = tree.get(root_id).unwrap().children()[0];
    let body_id = tree.get(root_id).unwrap().children()[1];
    let header_children = tree.get(header_id).unwrap().children();
    let (icon_id, title_id, badge_id) =
        (header_children[0], header_children[1], header_children[2]);
    let body_text_id = tree.get(body_id).unwrap().children()[0];

    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    assert_eq!(layout.len(), 7);

    // 直接传入 Size<f32> 视口尺寸（Into<Constraints>）
    layout.compute(Size::new(300.0, 200.0), &measurer);

    // Root: 300x200 with padding=10 -> content box (10, 10, 280, 180)
    assert_rect_approx(
        layout.geometry(root_id).unwrap().rect,
        Rect::new(0.0, 0.0, 300.0, 200.0),
        "root",
    );
    // Header Row: (10, 10, 280, 40)
    assert_rect_approx(
        layout.geometry(header_id).unwrap().rect,
        Rect::new(10.0, 10.0, 280.0, 40.0),
        "header row",
    );
    // Icon: (10, 10, 40, 40)
    assert_rect_approx(
        layout.geometry(icon_id).unwrap().rect,
        Rect::new(10.0, 10.0, 40.0, 40.0),
        "icon",
    );
    // Title: width = 280 - 40 - 60 - 24 (2 gaps) = 156, x = 10 + 40 + 12 = 62, h = 20
    assert_rect_approx(
        layout.geometry(title_id).unwrap().rect,
        Rect::new(62.0, 10.0, 156.0, 20.0),
        "title",
    );
    // Badge: x = 62 + 156 + 12 = 230, width = 60, height = 40
    assert_rect_approx(
        layout.geometry(badge_id).unwrap().rect,
        Rect::new(230.0, 10.0, 60.0, 40.0),
        "badge",
    );
    // Body container: y = 10 + 40 + 8 = 58, height = 180 - 40 - 8 = 132
    assert_rect_approx(
        layout.geometry(body_id).unwrap().rect,
        Rect::new(10.0, 58.0, 280.0, 132.0),
        "body container",
    );
    // Body text: (10 + 6, 58 + 6, 50, 20)
    assert_rect_approx(
        layout.geometry(body_text_id).unwrap().rect,
        Rect::new(16.0, 64.0, 50.0, 20.0),
        "body text",
    );

    // Unknown WidgetId returns None
    assert_eq!(layout.geometry(WidgetId::new(999_999)), None);

    // Re-syncing a completely new tree cleans up all stale nodes from the old tree
    let new_root = rt.mount(SimpleLeafComponent("fresh"));
    let new_tree = rt.widget_tree().expect("new mounted tree");
    layout.sync_widget_tree(new_tree);
    assert_eq!(layout.len(), 1);
    assert_eq!(layout.geometry(root_id), None);
    assert_eq!(layout.geometry(title_id), None);

    layout.compute(Size::new(120.0, 40.0), &measurer);
    assert_rect_approx(
        layout.geometry(new_root).unwrap().rect,
        Rect::new(0.0, 0.0, 120.0, 40.0),
        "re-synced new root",
    );
}

// ============================================================================
// Slice 2: 透明 WidgetKind::Component 包装传导与 WidgetKind::Empty 零占位
// ============================================================================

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
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                gap: 10.0,
                ..FlexLayout::row()
            })),
            width: Some(300.0),
            height: Some(60.0),
            ..Style::empty()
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
            layout: Some(LayoutMode::Stack(StackLayout {
                align: StackAlign::BottomEnd,
            })),
            width: Some(160.0),
            height: Some(80.0),
            ..Style::empty()
        })
    }
}

#[test]
fn transparent_component_wrappers_preserve_flex_grow_stack_and_alias_geometry() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    // 1. Multi-level transparent wrapper inside a Row with flex_grow: 1.0
    let mut rt = Runtime::new();
    let root_id = rt.mount(RowWithNestedWrapper);
    let tree = rt.widget_tree().expect("tree");

    let row_children = tree.get(root_id).unwrap().children();
    let left_id = row_children[0];
    let outer_wrapper_id = row_children[1];
    let right_id = row_children[2];
    let inner_wrapper_id = tree.get(outer_wrapper_id).unwrap().children()[0];
    let concrete_box_id = tree.get(inner_wrapper_id).unwrap().children()[0];
    let label_id = tree.get(concrete_box_id).unwrap().children()[0];

    assert_eq!(
        tree.get(outer_wrapper_id).unwrap().kind(),
        &WidgetKind::Component
    );
    assert_eq!(
        tree.get(inner_wrapper_id).unwrap().kind(),
        &WidgetKind::Component
    );
    assert_eq!(
        tree.get(concrete_box_id).unwrap().kind(),
        &WidgetKind::Container
    );

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    // Concrete nodes: root, left, concrete_box, label, right (5 nodes; 2 wrappers do not allocate Taffy nodes)
    assert_eq!(layout.len(), 5);

    layout.compute(Size::new(300.0, 60.0), &measurer);

    assert_rect_approx(
        layout.geometry(left_id).unwrap().rect,
        Rect::new(0.0, 0.0, 80.0, 60.0),
        "left box",
    );
    // Remaining width = 300 - 80 - 50 - 20 (2 gaps) = 150, starting at x = 80 + 10 = 90
    let expected_box = Rect::new(90.0, 0.0, 150.0, 60.0);
    assert_rect_approx(
        layout.geometry(concrete_box_id).unwrap().rect,
        expected_box,
        "concrete inner box gets flex_grow directly inside Row",
    );
    // Transparent wrappers alias exact ComputedGeometry of inner concrete node
    assert_eq!(
        layout.geometry(outer_wrapper_id),
        layout.geometry(concrete_box_id)
    );
    assert_eq!(
        layout.geometry(inner_wrapper_id),
        layout.geometry(concrete_box_id)
    );
    assert_rect_approx(
        layout.geometry(label_id).unwrap().rect,
        Rect::new(95.0, 5.0, 40.0, 20.0),
        "label inside wrapped box has zero extra wrapper offset",
    );
    assert_rect_approx(
        layout.geometry(right_id).unwrap().rect,
        Rect::new(250.0, 0.0, 50.0, 60.0),
        "right box",
    );

    // 2. Transparent wrapper chain as the root of WidgetTree
    let wrapper_root = rt.mount(OuterTransparentWrapper);
    let tree = rt.widget_tree().expect("wrapper root tree");
    let mid_wrapper = tree.get(wrapper_root).unwrap().children()[0];
    let root_concrete = tree.get(mid_wrapper).unwrap().children()[0];
    let root_label = tree.get(root_concrete).unwrap().children()[0];

    layout.sync_widget_tree(tree);
    assert_eq!(layout.len(), 2);
    assert_eq!(layout.root(), Some(root_concrete));
    layout.compute(Size::new(200.0, 100.0), &measurer);

    assert_rect_approx(
        layout.geometry(root_concrete).unwrap().rect,
        Rect::new(0.0, 0.0, 200.0, 100.0),
        "concrete root under tight viewport",
    );
    assert_eq!(
        layout.geometry(wrapper_root),
        layout.geometry(root_concrete)
    );
    assert_eq!(layout.geometry(mid_wrapper), layout.geometry(root_concrete));
    assert_rect_approx(
        layout.geometry(root_label).unwrap().rect,
        Rect::new(5.0, 5.0, 40.0, 20.0),
        "label inside root wrapper",
    );

    // 3. Transparent wrapper inside StackLayout aligns directly in Stack
    let stack_root = rt.mount(StackWithTransparentWrapper);
    let tree = rt.widget_tree().expect("stack tree");
    let stack_wrapper = tree.get(stack_root).unwrap().children()[1];
    let stack_mid = tree.get(stack_wrapper).unwrap().children()[0];
    let stack_concrete = tree.get(stack_mid).unwrap().children()[0];

    layout.sync_widget_tree(tree);
    layout.compute(Size::new(160.0, 80.0), &measurer);
    assert_rect_approx(
        layout.geometry(stack_concrete).unwrap().rect,
        Rect::new(120.0, 60.0, 40.0, 20.0),
        "wrapped child aligns BottomEnd directly inside Stack",
    );
    assert_eq!(
        layout.geometry(stack_wrapper),
        layout.geometry(stack_concrete)
    );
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
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 10.0,
                ..FlexLayout::column()
            })),
            ..Style::empty()
        })
    }
}

#[test]
fn empty_widget_omits_phantom_gap_and_empty_root_has_no_geometry() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut rt = Runtime::new();
    let root_id = rt.mount(ColumnWithEmptyBranches);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root_id).unwrap().children();
    let (a_id, inline_empty_id, wrapped_empty_id, b_id) =
        (children[0], children[1], children[2], children[3]);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    // Only root + A + B exist as concrete Taffy nodes
    assert_eq!(layout.len(), 3);

    layout.compute(Size::new(100.0, 100.0), &measurer);

    assert_rect_approx(
        layout.geometry(a_id).unwrap().rect,
        Rect::new(0.0, 0.0, 10.0, 20.0),
        "A",
    );
    // Only ONE gap (10.0) between A and B — hidden Empty branches contribute zero gap!
    assert_rect_approx(
        layout.geometry(b_id).unwrap().rect,
        Rect::new(0.0, 30.0, 10.0, 20.0),
        "B positioned after single gap",
    );
    assert_eq!(layout.geometry(inline_empty_id), None);
    assert_eq!(layout.geometry(wrapped_empty_id), None);

    // Empty root produces empty LayoutTree with no root and no geometry
    let empty_root = rt.mount(WrappedEmptyComponent);
    let empty_tree = rt.widget_tree().expect("empty tree");
    layout.sync_widget_tree(empty_tree);
    assert!(layout.is_empty());
    assert_eq!(layout.root(), None);
    layout.compute(Size::new(200.0, 100.0), &measurer);
    assert_eq!(layout.geometry(empty_root), None);
}

// ============================================================================
// Slice 3: 基于 WidgetChanges 的增量同步 sync_changes（增删改、重排、Empty/Wrapper 切换、零泄漏）
// ============================================================================

#[derive(Clone)]
struct ItemSpec {
    key: &'static str,
    label: String,
    width: f32,
    has_sub_badge: bool,
}

struct ItemCard {
    label: String,
    width: f32,
    has_sub_badge: bool,
}

impl Component for ItemCard {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut children = vec![WidgetNode::text(self.label.clone())];
        if self.has_sub_badge {
            children.push(
                WidgetNode::container(vec![WidgetNode::text("B")])
                    .with_style(fixed_box(20.0, 20.0)),
            );
        }
        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                gap: 6.0,
                ..FlexLayout::row()
            })),
            width: Some(self.width),
            height: Some(30.0),
            ..Style::empty()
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
            .map(|spec| {
                WidgetNode::keyed_component(
                    spec.key,
                    ItemCard {
                        label: spec.label,
                        width: spec.width,
                        has_sub_badge: spec.has_sub_badge,
                    },
                )
            })
            .collect();

        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 10.0,
                ..FlexLayout::column()
            })),
            ..Style::empty()
        })
    }
}

#[test]
fn incremental_sync_changes_adds_removes_reorders_and_updates_without_leaks() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let items = signal(vec![
        ItemSpec {
            key: "a",
            label: "A".into(),
            width: 100.0,
            has_sub_badge: true,
        },
        ItemSpec {
            key: "b",
            label: "BB".into(),
            width: 140.0,
            has_sub_badge: false,
        },
    ]);

    let mut rt = Runtime::new();
    let root_id = rt.mount(DynamicListApp {
        items: items.clone(),
    });

    let last_changes: Rc<RefCell<Option<WidgetChanges>>> = Rc::new(RefCell::new(None));
    let cb_changes = Rc::clone(&last_changes);
    let _sub = rt.subscribe_changes(move |changes| {
        *cb_changes.borrow_mut() = Some(changes.clone());
    });

    let mut layout = LayoutTree::new();
    // Initial sync: root(1) + itemA(1 + text + badge_box + badge_text = 4) + itemB(1 + text = 2) = 7
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    assert_eq!(layout.len(), 7);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let initial_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (a_id, b_id) = (initial_children[0], initial_children[1]);
    assert_rect_approx(
        layout.geometry(a_id).unwrap().rect,
        Rect::new(0.0, 0.0, 100.0, 30.0),
        "initial A",
    );
    assert_rect_approx(
        layout.geometry(b_id).unwrap().rect,
        Rect::new(0.0, 40.0, 140.0, 30.0),
        "initial B",
    );

    // 1. Add item "c" (with sub-badge -> +4 concrete nodes => 11 total)
    items.set(vec![
        ItemSpec {
            key: "a",
            label: "A".into(),
            width: 100.0,
            has_sub_badge: true,
        },
        ItemSpec {
            key: "b",
            label: "BB".into(),
            width: 140.0,
            has_sub_badge: false,
        },
        ItemSpec {
            key: "c",
            label: "CCC".into(),
            width: 180.0,
            has_sub_badge: true,
        },
    ]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("add changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 11);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let c_id = rt.get_widget(root_id).unwrap().children()[2];
    let c_children = rt.get_widget(c_id).unwrap().children().to_vec();
    let c_text_id = c_children[0];
    let c_badge_id = c_children[1];
    let c_badge_text_id = rt.get_widget(c_badge_id).unwrap().children()[0];
    assert_rect_approx(
        layout.geometry(c_id).unwrap().rect,
        Rect::new(0.0, 80.0, 180.0, 30.0),
        "added C",
    );

    // 2. Reorder keyed siblings -> ["c", "a", "b"] preserving WidgetIds
    items.set(vec![
        ItemSpec {
            key: "c",
            label: "CCC".into(),
            width: 180.0,
            has_sub_badge: true,
        },
        ItemSpec {
            key: "a",
            label: "A".into(),
            width: 100.0,
            has_sub_badge: true,
        },
        ItemSpec {
            key: "b",
            label: "BB".into(),
            width: 140.0,
            has_sub_badge: false,
        },
    ]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("reorder changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 11);
    assert_eq!(
        rt.get_widget(root_id).unwrap().children(),
        &[c_id, a_id, b_id]
    );
    layout.compute(Size::new(300.0, 200.0), &measurer);

    assert_rect_approx(
        layout.geometry(c_id).unwrap().rect,
        Rect::new(0.0, 0.0, 180.0, 30.0),
        "reordered C first",
    );
    assert_rect_approx(
        layout.geometry(a_id).unwrap().rect,
        Rect::new(0.0, 40.0, 100.0, 30.0),
        "reordered A second",
    );
    assert_rect_approx(
        layout.geometry(b_id).unwrap().rect,
        Rect::new(0.0, 80.0, 140.0, 30.0),
        "reordered B third",
    );

    // 3. Update A's text and style width in-place
    items.set(vec![
        ItemSpec {
            key: "c",
            label: "CCC".into(),
            width: 180.0,
            has_sub_badge: true,
        },
        ItemSpec {
            key: "a",
            label: "AAAA".into(),
            width: 220.0,
            has_sub_badge: true,
        },
        ItemSpec {
            key: "b",
            label: "BB".into(),
            width: 140.0,
            has_sub_badge: false,
        },
    ]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("update changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 11);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let a_text_id = rt.get_widget(a_id).unwrap().children()[0];
    assert_rect_approx(
        layout.geometry(a_id).unwrap().rect,
        Rect::new(0.0, 40.0, 220.0, 30.0),
        "updated A width",
    );
    assert_rect_approx(
        layout.geometry(a_text_id).unwrap().rect,
        Rect::new(0.0, 40.0, 40.0, 20.0),
        "updated A text length",
    );

    // 4. Remove branch "c" (4 concrete nodes) -> zero leaked nodes!
    items.set(vec![
        ItemSpec {
            key: "a",
            label: "AAAA".into(),
            width: 220.0,
            has_sub_badge: true,
        },
        ItemSpec {
            key: "b",
            label: "BB".into(),
            width: 140.0,
            has_sub_badge: false,
        },
    ]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("remove changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 7);
    assert_eq!(layout.geometry(c_id), None);
    assert_eq!(layout.geometry(c_text_id), None);
    assert_eq!(layout.geometry(c_badge_id), None);
    assert_eq!(layout.geometry(c_badge_text_id), None);

    layout.compute(Size::new(300.0, 200.0), &measurer);
    assert_rect_approx(
        layout.geometry(a_id).unwrap().rect,
        Rect::new(0.0, 0.0, 220.0, 30.0),
        "A shifted up after removing C",
    );
    assert_rect_approx(
        layout.geometry(b_id).unwrap().rect,
        Rect::new(0.0, 40.0, 140.0, 30.0),
        "B shifted up after removing C",
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotMode {
    Hidden,
    Text,
    WrappedBox,
}

struct ToggleTarget {
    mode: Signal<SlotMode>,
}

impl Component for ToggleTarget {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        match self.mode.get() {
            SlotMode::Hidden => WidgetNode::empty(),
            SlotMode::Text => WidgetNode::text("Middle"),
            SlotMode::WrappedBox => WidgetNode::component(InnerConcreteBox),
        }
    }
}

struct MiddleSlotWrapper {
    mode: Signal<SlotMode>,
}

impl Component for MiddleSlotWrapper {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(ToggleTarget {
            mode: self.mode.clone(),
        })
    }
}

struct ToggleHost {
    mode: Signal<SlotMode>,
}

impl Component for ToggleHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("Top"),
            WidgetNode::component(MiddleSlotWrapper {
                mode: self.mode.clone(),
            }),
            WidgetNode::text("Bottom"),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 10.0,
                ..FlexLayout::column()
            })),
            ..Style::empty()
        })
    }
}

#[test]
fn incremental_sync_changes_toggles_empty_and_wrapper_targets_cleanly() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mode = signal(SlotMode::Hidden);

    let mut rt = Runtime::new();
    let root_id = rt.mount(ToggleHost { mode: mode.clone() });

    let last_changes: Rc<RefCell<Option<WidgetChanges>>> = Rc::new(RefCell::new(None));
    let cb_changes = Rc::clone(&last_changes);
    let _sub = rt.subscribe_changes(move |changes| {
        *cb_changes.borrow_mut() = Some(changes.clone());
    });

    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (top_id, wrapper_id, bottom_id) = (root_children[0], root_children[1], root_children[2]);
    let toggle_id = rt.get_widget(wrapper_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    // Calling sync_changes on an empty LayoutTree cleanly falls back to full sync
    layout.sync_changes(rt.widget_tree().unwrap(), &WidgetChanges::default());
    assert_eq!(layout.len(), 3); // root + Top + Bottom
    layout.compute(Size::new(200.0, 200.0), &measurer);
    assert_rect_approx(
        layout.geometry(top_id).unwrap().rect,
        Rect::new(0.0, 0.0, 30.0, 20.0),
        "top",
    );
    assert_rect_approx(
        layout.geometry(bottom_id).unwrap().rect,
        Rect::new(0.0, 30.0, 60.0, 20.0),
        "bottom with hidden middle (1 gap)",
    );
    assert_eq!(layout.geometry(wrapper_id), None);
    assert_eq!(layout.geometry(toggle_id), None);

    // Hidden -> Text (only toggle_id is in changes.rebuilt; wrapper & root are NOT!)
    mode.set(SlotMode::Text);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("hidden->text");
    assert!(changes.rebuilt.contains(&toggle_id));
    assert!(!changes.rebuilt.contains(&root_id));
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 4);
    layout.compute(Size::new(200.0, 200.0), &measurer);

    assert_rect_approx(
        layout.geometry(toggle_id).unwrap().rect,
        Rect::new(0.0, 30.0, 60.0, 20.0),
        "middle text appears at y=30",
    );
    assert_eq!(layout.geometry(wrapper_id), layout.geometry(toggle_id));
    assert_rect_approx(
        layout.geometry(bottom_id).unwrap().rect,
        Rect::new(0.0, 60.0, 60.0, 20.0),
        "bottom pushed down to y=60",
    );

    // Text -> WrappedBox (toggle_id turns from concrete Text into transparent Component!)
    mode.set(SlotMode::WrappedBox);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("text->wrapped_box");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    // Concrete nodes: root, Top, inner_box, inner_label, Bottom (toggle_id's old Taffy node removed!)
    assert_eq!(layout.len(), 5);
    layout.compute(Size::new(200.0, 200.0), &measurer);

    let inner_box_id = rt.get_widget(toggle_id).unwrap().children()[0];
    let inner_label_id = rt.get_widget(inner_box_id).unwrap().children()[0];
    assert_rect_approx(
        layout.geometry(inner_box_id).unwrap().rect,
        Rect::new(0.0, 30.0, 50.0, 60.0),
        "wrapped inner box",
    );
    assert_eq!(layout.geometry(wrapper_id), layout.geometry(inner_box_id));
    assert_eq!(layout.geometry(toggle_id), layout.geometry(inner_box_id));
    assert_rect_approx(
        layout.geometry(inner_label_id).unwrap().rect,
        Rect::new(5.0, 35.0, 40.0, 20.0),
        "wrapped inner label",
    );
    assert_rect_approx(
        layout.geometry(bottom_id).unwrap().rect,
        Rect::new(0.0, 100.0, 60.0, 20.0),
        "bottom pushed below 60px wrapped box",
    );

    // WrappedBox -> Hidden (all intermediate concrete nodes cleaned up, zero leaks)
    mode.set(SlotMode::Hidden);
    rt.update();
    let changes = last_changes
        .borrow_mut()
        .take()
        .expect("wrapped_box->hidden");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 3);
    assert_eq!(layout.geometry(inner_box_id), None);
    assert_eq!(layout.geometry(inner_label_id), None);
    assert_eq!(layout.geometry(toggle_id), None);
    assert_eq!(layout.geometry(wrapper_id), None);

    layout.compute(Size::new(200.0, 200.0), &measurer);
    assert_rect_approx(
        layout.geometry(bottom_id).unwrap().rect,
        Rect::new(0.0, 30.0, 60.0, 20.0),
        "bottom snaps back to y=30",
    );

    // Root toggling between Empty -> Text -> Empty via sync_changes
    let root_mode = signal(SlotMode::Hidden);
    let root_toggle_id = rt.mount(ToggleTarget {
        mode: root_mode.clone(),
    });
    let mut root_layout = LayoutTree::new();
    root_layout.sync_widget_tree(rt.widget_tree().unwrap());
    assert!(root_layout.is_empty());

    root_mode.set(SlotMode::Text);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("root empty->text");
    root_layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(root_layout.len(), 1);
    root_layout.compute(Size::new(100.0, 40.0), &measurer);
    assert_rect_approx(
        root_layout.geometry(root_toggle_id).unwrap().rect,
        Rect::new(0.0, 0.0, 100.0, 40.0),
        "root recovered from Empty",
    );

    root_mode.set(SlotMode::Hidden);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("root text->empty");
    root_layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert!(root_layout.is_empty());
    assert_eq!(root_layout.root(), None);
    assert_eq!(root_layout.geometry(root_toggle_id), None);
}

// ============================================================================
// Slice 4: hit_test — 嵌套 Flex、半开边界、Stack 层叠优先、Overflow::Clip 剪枝与 Visible 溢出
// ============================================================================

struct AdjacentFlexRow;

impl Component for AdjacentFlexRow {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(fixed_box(100.0, 50.0)),
            WidgetNode::container(vec![]).with_style(fixed_box(0.0, 50.0)),
            WidgetNode::container(vec![]).with_style(fixed_box(100.0, 50.0)),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::row())),
            width: Some(220.0),
            height: Some(80.0),
            padding: Some(Insets::new(10.0, 10.0, 20.0, 10.0)),
            ..Style::empty()
        })
    }
}

#[test]
fn hit_test_nested_flex_half_open_boundaries_zero_area_and_empty_viewport() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut rt = Runtime::new();
    let root_id = rt.mount(AdjacentFlexRow);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root_id).unwrap().children();
    let (left_id, zero_id, right_id) = (children[0], children[1], children[2]);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);

    // Before compute(), hit_test safely returns None
    assert_eq!(layout.hit_test(tree, Point::new(20.0, 20.0)), None);

    layout.compute(Constraints::loose(), &measurer);

    // Root rect = [0, 220) x [0, 80)
    // Left child = [10, 110) x [10, 60)
    // Zero child = [110, 110) x [10, 60) (0-width, never hittable)
    // Right child = [110, 210) x [10, 60)
    assert_eq!(layout.hit_test(tree, Point::new(5.0, 5.0)), Some(root_id));
    assert_eq!(layout.hit_test(tree, Point::new(10.0, 10.0)), Some(left_id));
    assert_eq!(
        layout.hit_test(tree, Point::new(109.9, 30.0)),
        Some(left_id)
    );
    // Exact boundary x=110 transitions to right_id, skipping 0-width sibling
    assert_ne!(
        layout.hit_test(tree, Point::new(110.0, 30.0)),
        Some(zero_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(110.0, 30.0)),
        Some(right_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(209.9, 59.9)),
        Some(right_id)
    );
    // Right padding inside root
    assert_eq!(
        layout.hit_test(tree, Point::new(210.0, 30.0)),
        Some(root_id)
    );
    // Half-open exclusive root edges & empty viewport return None
    assert_eq!(layout.hit_test(tree, Point::new(220.0, 30.0)), None);
    assert_eq!(layout.hit_test(tree, Point::new(50.0, 80.0)), None);
    assert_eq!(layout.hit_test(tree, Point::new(-1.0, 20.0)), None);
    assert_eq!(layout.hit_test(tree, Point::new(300.0, 300.0)), None);
    assert_eq!(layout.hit_test(tree, Point::new(f32::NAN, 20.0)), None);

    // Empty root returns None
    rt.mount(WrappedEmptyComponent);
    let empty_tree = rt.widget_tree().expect("empty tree");
    layout.sync_widget_tree(empty_tree);
    layout.compute(Size::new(200.0, 200.0), &measurer);
    assert_eq!(layout.hit_test(empty_tree, Point::new(0.0, 0.0)), None);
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
            layout: Some(LayoutMode::Stack(StackLayout {
                align: StackAlign::Center,
            })),
            width: Some(200.0),
            height: Some(120.0),
            ..Style::empty()
        })
    }
}

#[test]
fn hit_test_stack_overlapping_siblings_hits_topmost_and_skips_empty_overlay() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut rt = Runtime::new();
    let root_id = rt.mount(OverlappingStackPage);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root_id).unwrap().children();
    let bottom_id = children[0];
    let middle_id = children[1];
    let badge_wrapper_id = children[2];
    let badge_concrete_id = tree.get(badge_wrapper_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Constraints::loose(), &measurer);

    // Center (100, 60) overlaps Bottom, Middle, and TopBadge (wrapped), with Empty declared last -> hits TopBadge!
    assert_eq!(
        layout.hit_test(tree, Point::new(100.0, 60.0)),
        Some(badge_concrete_id)
    );
    // Inside Middle (40..160, 20..100) but outside TopBadge (80..120, 40..80) -> hits Middle
    assert_eq!(
        layout.hit_test(tree, Point::new(50.0, 30.0)),
        Some(middle_id)
    );
    // Inside Bottom (0..200, 0..120) but outside Middle -> hits Bottom
    assert_eq!(
        layout.hit_test(tree, Point::new(10.0, 10.0)),
        Some(bottom_id)
    );
    // Outside Stack -> None
    assert_eq!(layout.hit_test(tree, Point::new(205.0, 60.0)), None);
}

struct OverflowHitTestPage;

impl Component for OverflowHitTestPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        // Outer Clip container (100x60) -> Inner Clip container offset by margin_left=50 (100x100) -> Deep child (100x100)
        let clipped_branch = WidgetNode::container(vec![
            WidgetNode::container(vec![WidgetNode::container(vec![]).with_style(Style {
                width: Some(100.0),
                height: Some(100.0),
                flex_shrink: Some(0.0),
                ..Style::empty()
            })])
            .with_style(Style {
                width: Some(100.0),
                height: Some(100.0),
                flex_shrink: Some(0.0),
                margin: Some(Insets::new(0.0, 0.0, 0.0, 50.0)),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            width: Some(100.0),
            height: Some(60.0),
            overflow: Some(Overflow::Clip),
            ..Style::empty()
        });

        // Visible container (60x40) with oversized child (120x90)
        let visible_branch =
            WidgetNode::container(vec![WidgetNode::container(vec![]).with_style(Style {
                width: Some(120.0),
                height: Some(90.0),
                flex_shrink: Some(0.0),
                ..Style::empty()
            })])
            .with_style(Style {
                width: Some(60.0),
                height: Some(40.0),
                overflow: Some(Overflow::Visible),
                ..Style::empty()
            });

        WidgetNode::container(vec![clipped_branch, visible_branch]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                gap: 60.0,
                ..FlexLayout::row()
            })),
            width: Some(300.0),
            height: Some(120.0),
            ..Style::empty()
        })
    }
}

#[test]
fn hit_test_overflow_clip_prunes_outside_descendants_while_visible_allows_overflow() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut rt = Runtime::new();
    let root_id = rt.mount(OverflowHitTestPage);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root_id).unwrap().children();
    let outer_clip_id = children[0];
    let inner_clip_id = tree.get(outer_clip_id).unwrap().children()[0];
    let deep_clipped_child_id = tree.get(inner_clip_id).unwrap().children()[0];

    let visible_box_id = children[1];
    let overflowing_child_id = tree.get(visible_box_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Constraints::loose(), &measurer);

    // Sanity check geometries: deep_clipped_child actually extends to x=150, y=100
    assert_rect_approx(
        layout.geometry(outer_clip_id).unwrap().rect,
        Rect::new(0.0, 0.0, 100.0, 60.0),
        "outer clip",
    );
    assert_rect_approx(
        layout.geometry(deep_clipped_child_id).unwrap().rect,
        Rect::new(50.0, 0.0, 100.0, 100.0),
        "deep clipped child raw geometry extends beyond outer clip",
    );
    assert_rect_approx(
        layout.geometry(visible_box_id).unwrap().rect,
        Rect::new(160.0, 0.0, 60.0, 40.0),
        "visible container",
    );
    assert_rect_approx(
        layout.geometry(overflowing_child_id).unwrap().rect,
        Rect::new(160.0, 0.0, 120.0, 90.0),
        "overflowing child extends beyond visible container",
    );

    // 1. Inside intersection of outer_clip ([0, 100) x [0, 60)) and deep_clipped_child ([50, 150) x [0, 100))
    assert_eq!(
        layout.hit_test(tree, Point::new(75.0, 30.0)),
        Some(deep_clipped_child_id)
    );
    // Inside outer_clip left margin (0..50) -> hits outer_clip_id
    assert_eq!(
        layout.hit_test(tree, Point::new(20.0, 30.0)),
        Some(outer_clip_id)
    );
    // 2. Inside deep_clipped_child's own rect (x=120, y=30) but OUTSIDE outer_clip -> pruned! Falls through to root_id
    assert_eq!(
        layout.hit_test(tree, Point::new(120.0, 30.0)),
        Some(root_id)
    );
    // Inside deep_clipped_child's own rect (x=75, y=80) but below outer_clip (y >= 60) -> pruned! Falls through to root_id
    assert_eq!(layout.hit_test(tree, Point::new(75.0, 80.0)), Some(root_id));

    // 3. Overflow::Visible: inside visible_box -> hits overflowing_child
    assert_eq!(
        layout.hit_test(tree, Point::new(180.0, 20.0)),
        Some(overflowing_child_id)
    );
    // Overflow::Visible: OUTSIDE visible_box (x=250 >= 220, y=70 >= 40) but inside overflowing_child -> STILL hits!
    assert_eq!(
        layout.hit_test(tree, Point::new(250.0, 70.0)),
        Some(overflowing_child_id)
    );
}

// ============================================================================
// Slice 5: 端到端闭环 — 坐标点击 -> hit_test -> dispatch_event 冒泡写 Signal -> update -> sync_changes -> 重算与二次 hit_test
// ============================================================================

struct ActionButtonBody {
    label: &'static str,
}

impl Component for ActionButtonBody {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::text(self.label)]).with_style(Style {
            width: Some(100.0),
            height: Some(36.0),
            padding: Some(Insets::all(8.0)),
            ..Style::empty()
        })
    }
}

struct ActionButtonWrapper {
    count: Signal<u32>,
    expanded: Signal<bool>,
}

impl Component for ActionButtonWrapper {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let count = self.count.clone();
        let expanded = self.expanded.clone();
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

        WidgetNode::component(ActionButtonBody { label: "Toggle" })
    }
}

struct ExpandablePanel {
    expanded: Signal<bool>,
}

impl Component for ExpandablePanel {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        if self.expanded.get() {
            WidgetNode::container(vec![WidgetNode::text("Details")]).with_style(Style {
                width: Some(200.0),
                height: Some(60.0),
                padding: Some(Insets::all(8.0)),
                ..Style::empty()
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
                count: self.count.clone(),
                expanded: self.expanded.clone(),
            }),
            WidgetNode::component(ExpandablePanel {
                expanded: self.expanded.clone(),
            }),
            WidgetNode::container(vec![WidgetNode::text("Footer")])
                .with_style(fixed_box(120.0, 30.0)),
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

#[test]
fn end_to_end_click_hit_test_bubbles_through_wrapper_writes_signal_and_updates_layout() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let viewport = Size::new(300.0, 240.0);

    let count = signal(0_u32);
    let expanded = signal(false);

    let mut rt = Runtime::new();
    let root_id = rt.mount(InteractiveCounterPage {
        count: count.clone(),
        expanded: expanded.clone(),
    });

    let pending_changes: Rc<RefCell<Option<WidgetChanges>>> = Rc::new(RefCell::new(None));
    let cb_changes = Rc::clone(&pending_changes);
    let _sub = rt.subscribe_changes(move |changes| {
        *cb_changes.borrow_mut() = Some(changes.clone());
    });

    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let status_id = root_children[0];
    let button_wrapper_id = root_children[1];
    let panel_id = root_children[2];
    let footer_id = root_children[3];

    let button_body_id = rt.get_widget(button_wrapper_id).unwrap().children()[0];
    let button_label_id = rt.get_widget(button_body_id).unwrap().children()[0];
    let footer_label_id = rt.get_widget(footer_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    let collapsed_node_count = layout.len();
    // root + status + button_body + button_label + footer + footer_label = 6 (wrapper & empty panel omitted)
    assert_eq!(collapsed_node_count, 6);
    layout.compute(viewport, &measurer);

    // 初始布局检查
    assert_rect_approx(
        layout.geometry(status_id).unwrap().rect,
        Rect::new(10.0, 10.0, 80.0, 20.0), // "Count: 1" = 8 chars
        "initial status",
    );
    assert_rect_approx(
        layout.geometry(button_body_id).unwrap().rect,
        Rect::new(10.0, 40.0, 100.0, 36.0),
        "initial button body",
    );
    assert_eq!(
        layout.geometry(button_wrapper_id),
        layout.geometry(button_body_id)
    );
    assert_eq!(layout.geometry(panel_id), None);
    assert_rect_approx(
        layout.geometry(footer_id).unwrap().rect,
        Rect::new(10.0, 86.0, 120.0, 30.0),
        "initial footer",
    );

    // 1. 首次点击按钮文案位置 (30, 55) -> hit_test 命中按钮内部 Text
    let first_click = Point::new(30.0, 55.0);
    let hit_id = layout
        .hit_test(rt.widget_tree().unwrap(), first_click)
        .expect("should hit button label");
    assert_eq!(hit_id, button_label_id);
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 100.0)),
        Some(footer_label_id)
    );

    // 投递事件 -> 经 button_body 冒泡至透明包装 ActionButtonWrapper 写入 Signal
    rt.dispatch_event(Event::Pointer(PointerEvent {
        widget_id: hit_id,
        position: (first_click.x, first_click.y),
        button: PointerButton::Left,
    }))
    .unwrap();
    assert_eq!(count.get(), 1);
    assert!(expanded.get());

    // 刷新 Runtime -> WidgetChanges 增量同步 LayoutTree 并重算
    rt.update();
    let changes = pending_changes
        .borrow_mut()
        .take()
        .expect("first click changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    // panel container + "Details" text = +2 concrete nodes
    assert_eq!(layout.len(), collapsed_node_count + 2);
    layout.compute(viewport, &measurer);

    let panel_details_id = rt.get_widget(panel_id).unwrap().children()[0];
    assert_rect_approx(
        layout.geometry(status_id).unwrap().rect,
        Rect::new(10.0, 10.0, 90.0, 20.0), // "Count: 10" = 9 chars
        "status width grew after click",
    );
    assert_rect_approx(
        layout.geometry(panel_id).unwrap().rect,
        Rect::new(10.0, 86.0, 200.0, 60.0),
        "expanded panel appeared",
    );
    assert_rect_approx(
        layout.geometry(footer_id).unwrap().rect,
        Rect::new(10.0, 156.0, 120.0, 30.0),
        "footer shifted below expanded panel",
    );

    // 二次 hit_test 验证新布局：原 (50, 100) 现命中展开面板内文案，(50, 170) 命中下移后的 Footer
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 100.0)),
        Some(panel_details_id)
    );
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 170.0)),
        Some(footer_label_id)
    );

    // 2. 再次点击按钮右侧内边距区域 (95, 55) -> 命中 button_body -> 冒泡关闭面板并递增计数
    let second_click = Point::new(95.0, 55.0);
    let second_hit = layout
        .hit_test(rt.widget_tree().unwrap(), second_click)
        .expect("should hit button body padding");
    assert_eq!(second_hit, button_body_id);

    rt.dispatch_event(Event::Pointer(PointerEvent {
        widget_id: second_hit,
        position: (second_click.x, second_click.y),
        button: PointerButton::Left,
    }))
    .unwrap();
    rt.update();

    let changes = pending_changes
        .borrow_mut()
        .take()
        .expect("second click changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), collapsed_node_count);
    assert_eq!(layout.geometry(panel_id), None);
    assert_eq!(layout.geometry(panel_details_id), None);

    layout.compute(viewport, &measurer);
    assert_rect_approx(
        layout.geometry(status_id).unwrap().rect,
        Rect::new(10.0, 10.0, 100.0, 20.0), // "Count: 100" = 10 chars
        "status width grew again",
    );
    assert_rect_approx(
        layout.geometry(footer_id).unwrap().rect,
        Rect::new(10.0, 86.0, 120.0, 30.0),
        "footer returned to original y=86",
    );
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 100.0)),
        Some(footer_label_id)
    );
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 170.0)),
        Some(root_id)
    );
}
