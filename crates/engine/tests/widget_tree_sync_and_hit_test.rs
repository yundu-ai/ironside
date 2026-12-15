mod common;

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

fn capture_changes(rt: &Runtime) -> (Rc<RefCell<Option<WidgetChanges>>>, ChangeSubscription) {
    let slot: Rc<RefCell<Option<WidgetChanges>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&slot);
    let sub = rt.subscribe_changes(move |c| *sink.borrow_mut() = Some(c.clone()));
    (slot, sub)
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

    let measurer = measurer_10x20();
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    assert_eq!(layout.len(), 7);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    assert_geom(&layout, root_id, (0.0, 0.0, 300.0, 200.0), "root");
    assert_geom(&layout, header_id, (10.0, 10.0, 280.0, 40.0), "header row");
    assert_geom(&layout, icon_id, (10.0, 10.0, 40.0, 40.0), "icon");
    assert_geom(&layout, title_id, (62.0, 10.0, 156.0, 20.0), "title");
    assert_geom(&layout, badge_id, (230.0, 10.0, 60.0, 40.0), "badge");
    assert_geom(
        &layout,
        body_id,
        (10.0, 58.0, 280.0, 132.0),
        "body container",
    );
    assert_geom(&layout, body_text_id, (16.0, 64.0, 50.0, 20.0), "body text");
    assert_eq!(layout.geometry(WidgetId::new(999_999)), None);

    let new_root = rt.mount(SimpleLeafComponent("fresh"));
    let new_tree = rt.widget_tree().expect("new mounted tree");
    layout.sync_widget_tree(new_tree);
    assert_eq!(layout.len(), 1);
    assert_eq!(layout.geometry(root_id), None);
    assert_eq!(layout.geometry(title_id), None);

    layout.compute(Size::new(120.0, 40.0), &measurer);
    assert_geom(
        &layout,
        new_root,
        (0.0, 0.0, 120.0, 40.0),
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

#[test]
fn transparent_component_wrappers_preserve_flex_grow_stack_and_alias_geometry() {
    let measurer = measurer_10x20();

    let mut rt = Runtime::new();
    let root_id = rt.mount(RowWithNestedWrapper);
    let tree = rt.widget_tree().expect("tree");

    let row_children = tree.get(root_id).unwrap().children();
    let (left_id, outer_wrapper_id, right_id) = (row_children[0], row_children[1], row_children[2]);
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
    assert_eq!(layout.len(), 5);
    layout.compute(Size::new(300.0, 60.0), &measurer);

    assert_geom(&layout, left_id, (0.0, 0.0, 80.0, 60.0), "left box");
    assert_geom(
        &layout,
        concrete_box_id,
        (90.0, 0.0, 150.0, 60.0),
        "concrete inner box",
    );
    assert_eq!(
        layout.geometry(outer_wrapper_id),
        layout.geometry(concrete_box_id)
    );
    assert_eq!(
        layout.geometry(inner_wrapper_id),
        layout.geometry(concrete_box_id)
    );
    assert_geom(
        &layout,
        label_id,
        (95.0, 5.0, 40.0, 20.0),
        "label inside wrapped box",
    );
    assert_geom(&layout, right_id, (250.0, 0.0, 50.0, 60.0), "right box");

    // Transparent wrapper chain as root
    let wrapper_root = rt.mount(OuterTransparentWrapper);
    let tree = rt.widget_tree().expect("wrapper root tree");
    let mid_wrapper = tree.get(wrapper_root).unwrap().children()[0];
    let root_concrete = tree.get(mid_wrapper).unwrap().children()[0];
    let root_label = tree.get(root_concrete).unwrap().children()[0];

    layout.sync_widget_tree(tree);
    assert_eq!(layout.len(), 2);
    assert_eq!(layout.root(), Some(root_concrete));
    layout.compute(Size::new(200.0, 100.0), &measurer);

    assert_geom(
        &layout,
        root_concrete,
        (0.0, 0.0, 200.0, 100.0),
        "concrete root",
    );
    assert_eq!(
        layout.geometry(wrapper_root),
        layout.geometry(root_concrete)
    );
    assert_eq!(layout.geometry(mid_wrapper), layout.geometry(root_concrete));
    assert_geom(
        &layout,
        root_label,
        (5.0, 5.0, 40.0, 20.0),
        "label inside root wrapper",
    );

    // Transparent wrapper inside StackLayout
    let stack_root = rt.mount(StackWithTransparentWrapper);
    let tree = rt.widget_tree().expect("stack tree");
    let stack_wrapper = tree.get(stack_root).unwrap().children()[1];
    let stack_mid = tree.get(stack_wrapper).unwrap().children()[0];
    let stack_concrete = tree.get(stack_mid).unwrap().children()[0];

    layout.sync_widget_tree(tree);
    layout.compute(Size::new(160.0, 80.0), &measurer);
    assert_geom(
        &layout,
        stack_concrete,
        (120.0, 60.0, 40.0, 20.0),
        "wrapped child in Stack",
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
        .with_style(flex_col(10.0))
    }
}

#[test]
fn empty_widget_omits_phantom_gap_and_empty_root_has_no_geometry() {
    let measurer = measurer_10x20();
    let mut rt = Runtime::new();
    let root_id = rt.mount(ColumnWithEmptyBranches);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root_id).unwrap().children();
    let (a_id, inline_empty_id, wrapped_empty_id, b_id) =
        (children[0], children[1], children[2], children[3]);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    assert_eq!(layout.len(), 3);
    layout.compute(Size::new(100.0, 100.0), &measurer);

    assert_geom(&layout, a_id, (0.0, 0.0, 10.0, 20.0), "A");
    assert_geom(
        &layout,
        b_id,
        (0.0, 30.0, 10.0, 20.0),
        "B positioned after single gap",
    );
    assert_eq!(layout.geometry(inline_empty_id), None);
    assert_eq!(layout.geometry(wrapped_empty_id), None);

    let empty_root = rt.mount(WrappedEmptyComponent);
    layout.sync_widget_tree(rt.widget_tree().expect("empty tree"));
    assert!(layout.is_empty());
    assert_eq!(layout.root(), None);
    layout.compute(Size::new(200.0, 100.0), &measurer);
    assert_eq!(layout.geometry(empty_root), None);
}

// ============================================================================
// Slice 3: 基于 WidgetChanges 的增量同步 sync_changes
// ============================================================================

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

#[test]
fn incremental_sync_changes_adds_removes_reorders_and_updates_without_leaks() {
    let measurer = measurer_10x20();
    let item_a = ItemSpec::new("a", "A", 100.0, true);
    let item_b = ItemSpec::new("b", "BB", 140.0, false);
    let item_c = ItemSpec::new("c", "CCC", 180.0, true);
    let item_a2 = ItemSpec::new("a", "AAAA", 220.0, true);

    let items = signal(vec![item_a.clone(), item_b.clone()]);
    let mut rt = Runtime::new();
    let root_id = rt.mount(DynamicListApp {
        items: items.clone(),
    });
    let (last_changes, _sub) = capture_changes(&rt);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    assert_eq!(layout.len(), 7);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let initial_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (a_id, b_id) = (initial_children[0], initial_children[1]);
    assert_geom(&layout, a_id, (0.0, 0.0, 100.0, 30.0), "initial A");
    assert_geom(&layout, b_id, (0.0, 40.0, 140.0, 30.0), "initial B");

    // 1. Add item "c" (+4 concrete nodes => 11)
    items.set(vec![item_a.clone(), item_b.clone(), item_c.clone()]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("add changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 11);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let c_id = rt.get_widget(root_id).unwrap().children()[2];
    let c_children = rt.get_widget(c_id).unwrap().children().to_vec();
    let (c_text_id, c_badge_id) = (c_children[0], c_children[1]);
    let c_badge_text_id = rt.get_widget(c_badge_id).unwrap().children()[0];
    assert_geom(&layout, c_id, (0.0, 80.0, 180.0, 30.0), "added C");

    // 2. Reorder keyed siblings -> ["c", "a", "b"]
    items.set(vec![item_c.clone(), item_a.clone(), item_b.clone()]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("reorder changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 11);
    assert_eq!(
        rt.get_widget(root_id).unwrap().children(),
        &[c_id, a_id, b_id]
    );
    layout.compute(Size::new(300.0, 200.0), &measurer);

    assert_geom(&layout, c_id, (0.0, 0.0, 180.0, 30.0), "reordered C first");
    assert_geom(
        &layout,
        a_id,
        (0.0, 40.0, 100.0, 30.0),
        "reordered A second",
    );
    assert_geom(&layout, b_id, (0.0, 80.0, 140.0, 30.0), "reordered B third");

    // 3. Update A's text and width in-place
    items.set(vec![item_c, item_a2.clone(), item_b.clone()]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("update changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 11);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let a_text_id = rt.get_widget(a_id).unwrap().children()[0];
    assert_geom(&layout, a_id, (0.0, 40.0, 220.0, 30.0), "updated A width");
    assert_geom(
        &layout,
        a_text_id,
        (0.0, 40.0, 40.0, 20.0),
        "updated A text length",
    );

    // 4. Remove branch "c" (4 concrete nodes) -> zero leaked nodes
    items.set(vec![item_a2, item_b]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("remove changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 7);
    for removed in [c_id, c_text_id, c_badge_id, c_badge_text_id] {
        assert_eq!(layout.geometry(removed), None);
    }

    layout.compute(Size::new(300.0, 200.0), &measurer);
    assert_geom(&layout, a_id, (0.0, 0.0, 220.0, 30.0), "A shifted up");
    assert_geom(&layout, b_id, (0.0, 40.0, 140.0, 30.0), "B shifted up");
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
        WidgetNode::component(ToggleTarget(self.0.clone()))
    }
}

struct ToggleHost(Signal<SlotMode>);
impl Component for ToggleHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("Top"),
            WidgetNode::component(MiddleSlotWrapper(self.0.clone())),
            WidgetNode::text("Bottom"),
        ])
        .with_style(flex_col(10.0))
    }
}

#[test]
fn incremental_sync_changes_toggles_empty_and_wrapper_targets_cleanly() {
    let measurer = measurer_10x20();
    let mode = signal(SlotMode::Hidden);
    let mut rt = Runtime::new();
    let root_id = rt.mount(ToggleHost(mode.clone()));
    let (last_changes, _sub) = capture_changes(&rt);

    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (top_id, wrapper_id, bottom_id) = (root_children[0], root_children[1], root_children[2]);
    let toggle_id = rt.get_widget(wrapper_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_changes(rt.widget_tree().unwrap(), &WidgetChanges::default());
    assert_eq!(layout.len(), 3);
    layout.compute(Size::new(200.0, 200.0), &measurer);
    assert_geom(&layout, top_id, (0.0, 0.0, 30.0, 20.0), "top");
    assert_geom(
        &layout,
        bottom_id,
        (0.0, 30.0, 60.0, 20.0),
        "bottom hidden middle",
    );
    assert_eq!(layout.geometry(wrapper_id), None);
    assert_eq!(layout.geometry(toggle_id), None);

    // Hidden -> Text
    mode.set(SlotMode::Text);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("hidden->text");
    assert!(changes.rebuilt.contains(&toggle_id));
    assert!(!changes.rebuilt.contains(&root_id));
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 4);
    layout.compute(Size::new(200.0, 200.0), &measurer);
    assert_geom(&layout, toggle_id, (0.0, 30.0, 60.0, 20.0), "middle text");
    assert_eq!(layout.geometry(wrapper_id), layout.geometry(toggle_id));
    assert_geom(
        &layout,
        bottom_id,
        (0.0, 60.0, 60.0, 20.0),
        "bottom pushed to y=60",
    );

    // Text -> WrappedBox
    mode.set(SlotMode::WrappedBox);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("text->wrapped_box");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 5);
    layout.compute(Size::new(200.0, 200.0), &measurer);

    let inner_box_id = rt.get_widget(toggle_id).unwrap().children()[0];
    let inner_label_id = rt.get_widget(inner_box_id).unwrap().children()[0];
    assert_geom(
        &layout,
        inner_box_id,
        (0.0, 30.0, 50.0, 60.0),
        "wrapped inner box",
    );
    assert_eq!(layout.geometry(wrapper_id), layout.geometry(inner_box_id));
    assert_eq!(layout.geometry(toggle_id), layout.geometry(inner_box_id));
    assert_geom(
        &layout,
        inner_label_id,
        (5.0, 35.0, 40.0, 20.0),
        "wrapped inner label",
    );
    assert_geom(
        &layout,
        bottom_id,
        (0.0, 100.0, 60.0, 20.0),
        "bottom pushed to y=100",
    );

    // WrappedBox -> Hidden
    mode.set(SlotMode::Hidden);
    rt.update();
    let changes = last_changes
        .borrow_mut()
        .take()
        .expect("wrapped_box->hidden");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 3);
    for gone in [inner_box_id, inner_label_id, toggle_id, wrapper_id] {
        assert_eq!(layout.geometry(gone), None);
    }
    layout.compute(Size::new(200.0, 200.0), &measurer);
    assert_geom(
        &layout,
        bottom_id,
        (0.0, 30.0, 60.0, 20.0),
        "bottom snaps back",
    );

    // Root toggling Empty -> Text -> Empty
    let root_mode = signal(SlotMode::Hidden);
    let root_toggle_id = rt.mount(ToggleTarget(root_mode.clone()));
    let mut root_layout = LayoutTree::new();
    root_layout.sync_widget_tree(rt.widget_tree().unwrap());
    assert!(root_layout.is_empty());

    root_mode.set(SlotMode::Text);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("root empty->text");
    root_layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(root_layout.len(), 1);
    root_layout.compute(Size::new(100.0, 40.0), &measurer);
    assert_geom(
        &root_layout,
        root_toggle_id,
        (0.0, 0.0, 100.0, 40.0),
        "root recovered",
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
// Slice 4: hit_test — 半开边界、Stack 层叠优先、Overflow::Clip 剪枝与 Visible 溢出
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
            width: Some(220.0),
            height: Some(80.0),
            padding: Some(Insets::new(10.0, 10.0, 20.0, 10.0)),
            ..flex_row(0.0)
        })
    }
}

#[test]
fn hit_test_nested_flex_half_open_boundaries_zero_area_and_empty_viewport() {
    let measurer = measurer_10x20();
    let mut rt = Runtime::new();
    let root_id = rt.mount(AdjacentFlexRow);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root_id).unwrap().children();
    let (left_id, zero_id, right_id) = (children[0], children[1], children[2]);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    assert_eq!(layout.hit_test(tree, Point::new(20.0, 20.0)), None);

    layout.compute(Constraints::loose(), &measurer);

    assert_eq!(layout.hit_test(tree, Point::new(5.0, 5.0)), Some(root_id));
    assert_eq!(layout.hit_test(tree, Point::new(10.0, 10.0)), Some(left_id));
    assert_eq!(
        layout.hit_test(tree, Point::new(109.9, 30.0)),
        Some(left_id)
    );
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
    assert_eq!(
        layout.hit_test(tree, Point::new(210.0, 30.0)),
        Some(root_id)
    );
    for miss in [
        Point::new(220.0, 30.0),
        Point::new(50.0, 80.0),
        Point::new(-1.0, 20.0),
        Point::new(300.0, 300.0),
        Point::new(f32::NAN, 20.0),
    ] {
        assert_eq!(layout.hit_test(tree, miss), None);
    }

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
            width: Some(200.0),
            height: Some(120.0),
            ..stack_style(StackAlign::Center)
        })
    }
}

#[test]
fn hit_test_stack_overlapping_siblings_hits_topmost_and_skips_empty_overlay() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(OverlappingStackPage);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root_id).unwrap().children();
    let (bottom_id, middle_id, badge_wrapper_id) = (children[0], children[1], children[2]);
    let badge_concrete_id = tree.get(badge_wrapper_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Constraints::loose(), &measurer_10x20());

    assert_eq!(
        layout.hit_test(tree, Point::new(100.0, 60.0)),
        Some(badge_concrete_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(50.0, 30.0)),
        Some(middle_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(10.0, 10.0)),
        Some(bottom_id)
    );
    assert_eq!(layout.hit_test(tree, Point::new(205.0, 60.0)), None);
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

#[test]
fn hit_test_overflow_clip_prunes_outside_descendants_while_visible_allows_overflow() {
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
    layout.compute(Constraints::loose(), &measurer_10x20());

    assert_geom(
        &layout,
        outer_clip_id,
        (0.0, 0.0, 100.0, 60.0),
        "outer clip",
    );
    assert_geom(
        &layout,
        deep_clipped_child_id,
        (50.0, 0.0, 100.0, 100.0),
        "deep clipped",
    );
    assert_geom(
        &layout,
        visible_box_id,
        (160.0, 0.0, 60.0, 40.0),
        "visible box",
    );
    assert_geom(
        &layout,
        overflowing_child_id,
        (160.0, 0.0, 120.0, 90.0),
        "overflowing child",
    );

    assert_eq!(
        layout.hit_test(tree, Point::new(75.0, 30.0)),
        Some(deep_clipped_child_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(20.0, 30.0)),
        Some(outer_clip_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(120.0, 30.0)),
        Some(root_id)
    );
    assert_eq!(layout.hit_test(tree, Point::new(75.0, 80.0)), Some(root_id));
    assert_eq!(
        layout.hit_test(tree, Point::new(180.0, 20.0)),
        Some(overflowing_child_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(250.0, 70.0)),
        Some(overflowing_child_id)
    );
}

// ============================================================================
// Slice 5: 端到端闭环 — 点击 -> hit_test -> 冒泡写 Signal -> update -> sync_changes -> 重算
// ============================================================================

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
                count: self.count.clone(),
                expanded: self.expanded.clone(),
            }),
            WidgetNode::component(ExpandablePanel(self.expanded.clone())),
            WidgetNode::container(vec![WidgetNode::text("Footer")])
                .with_style(fixed_box(120.0, 30.0)),
        ])
        .with_style(Style {
            padding: Some(Insets::all(10.0)),
            ..flex_col(10.0)
        })
    }
}

#[test]
fn end_to_end_click_hit_test_bubbles_through_wrapper_writes_signal_and_updates_layout() {
    let measurer = measurer_10x20();
    let viewport = Size::new(300.0, 240.0);
    let count = signal(0_u32);
    let expanded = signal(false);

    let mut rt = Runtime::new();
    let root_id = rt.mount(InteractiveCounterPage {
        count: count.clone(),
        expanded: expanded.clone(),
    });
    let (pending_changes, _sub) = capture_changes(&rt);

    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (status_id, button_wrapper_id, panel_id, footer_id) = (
        root_children[0],
        root_children[1],
        root_children[2],
        root_children[3],
    );
    let button_body_id = rt.get_widget(button_wrapper_id).unwrap().children()[0];
    let button_label_id = rt.get_widget(button_body_id).unwrap().children()[0];
    let footer_label_id = rt.get_widget(footer_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    let collapsed_node_count = layout.len();
    assert_eq!(collapsed_node_count, 6);
    layout.compute(viewport, &measurer);

    assert_geom(
        &layout,
        status_id,
        (10.0, 10.0, 80.0, 20.0),
        "initial status",
    );
    assert_geom(
        &layout,
        button_body_id,
        (10.0, 40.0, 100.0, 36.0),
        "initial button body",
    );
    assert_eq!(
        layout.geometry(button_wrapper_id),
        layout.geometry(button_body_id)
    );
    assert_eq!(layout.geometry(panel_id), None);
    assert_geom(
        &layout,
        footer_id,
        (10.0, 86.0, 120.0, 30.0),
        "initial footer",
    );

    // 1. First click on button label
    let first_click = Point::new(30.0, 55.0);
    let hit_id = layout
        .hit_test(rt.widget_tree().unwrap(), first_click)
        .expect("hit button label");
    assert_eq!(hit_id, button_label_id);
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 100.0)),
        Some(footer_label_id)
    );

    rt.dispatch_event(Event::Pointer(PointerEvent {
        widget_id: hit_id,
        position: (first_click.x, first_click.y),
        button: PointerButton::Left,
    }))
    .unwrap();
    assert_eq!(count.get(), 1);
    assert!(expanded.get());

    rt.update();
    let changes = pending_changes
        .borrow_mut()
        .take()
        .expect("first click changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), collapsed_node_count + 2);
    layout.compute(viewport, &measurer);

    let panel_details_id = rt.get_widget(panel_id).unwrap().children()[0];
    assert_geom(
        &layout,
        status_id,
        (10.0, 10.0, 90.0, 20.0),
        "status width grew",
    );
    assert_geom(
        &layout,
        panel_id,
        (10.0, 86.0, 200.0, 60.0),
        "expanded panel",
    );
    assert_geom(
        &layout,
        footer_id,
        (10.0, 156.0, 120.0, 30.0),
        "footer shifted down",
    );
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 100.0)),
        Some(panel_details_id)
    );
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 170.0)),
        Some(footer_label_id)
    );

    // 2. Second click on button body padding
    let second_click = Point::new(95.0, 55.0);
    let second_hit = layout
        .hit_test(rt.widget_tree().unwrap(), second_click)
        .expect("hit button body");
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
    assert_geom(
        &layout,
        status_id,
        (10.0, 10.0, 100.0, 20.0),
        "status width grew again",
    );
    assert_geom(
        &layout,
        footer_id,
        (10.0, 86.0, 120.0, 30.0),
        "footer returned",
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
