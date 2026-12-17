use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ironside_core::component::{
    BuildContext, Event, Modifiers, ScrollDelta, WheelEvent, WidgetNode,
};
use ironside_core::types::WidgetId;
use ironside_core::widget::{WidgetKind, WidgetTree};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::Signal;
use ironside_widget::{VirtualList, VirtualListSource, visible_row_range};

struct TenThousandRows {
    rows: Vec<Signal<String>>,
    row_builds: Vec<AtomicUsize>,
}

impl TenThousandRows {
    fn new(count: usize) -> Self {
        let mut rows = Vec::with_capacity(count);
        let mut row_builds = Vec::with_capacity(count);
        for i in 0..count {
            rows.push(Signal::new(format!("Item #{i}")));
            row_builds.push(AtomicUsize::new(0));
        }
        Self { rows, row_builds }
    }
}

impl VirtualListSource for TenThousandRows {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn row_key(&self, index: usize) -> String {
        format!("row-{index}")
    }

    fn build_row(&self, index: usize, _ctx: &mut BuildContext) -> WidgetNode {
        self.row_builds[index].fetch_add(1, Ordering::Relaxed);
        WidgetNode::text(self.rows[index].get())
    }
}

fn collect_texts(tree: &WidgetTree) -> Vec<String> {
    fn walk(tree: &WidgetTree, id: WidgetId, out: &mut Vec<String>) {
        let Some(widget) = tree.get(id) else {
            return;
        };
        if let WidgetKind::Text(text) = widget.kind() {
            out.push(text.clone());
        }
        for &child in widget.children() {
            walk(tree, child, out);
        }
    }
    let mut out = Vec::new();
    walk(tree, tree.root().id(), &mut out);
    out
}

#[test]
fn visible_range_handles_boundaries_and_overscan() {
    assert_eq!(visible_row_range(10_000, 30.0, 300.0, 0.0, 2), 0..12);
    assert_eq!(visible_row_range(10_000, 30.0, 300.0, 3000.0, 2), 98..112);
    assert_eq!(
        visible_row_range(10_000, 30.0, 300.0, 999_999.0, 2),
        9988..10_000
    );
    assert_eq!(visible_row_range(0, 30.0, 300.0, 0.0, 2), 0..0);
}

#[test]
fn virtual_list_mounts_only_visible_rows_for_ten_thousand_items() {
    let source = Rc::new(TenThousandRows::new(10_000));
    let scroll_y = Signal::new(0.0_f32);
    let list = VirtualList::new(Rc::clone(&source), 30.0, 300.0, scroll_y.clone())
        .width(400.0)
        .overscan(2);

    let mut rt = Runtime::new();
    let root = rt.mount(list);

    let tree = rt.widget_tree().expect("widget tree");
    let texts = collect_texts(tree);
    assert_eq!(texts.len(), 12);
    assert_eq!(texts.first().map(String::as_str), Some("Item #0"));
    assert_eq!(texts.last().map(String::as_str), Some("Item #11"));
    // Total widgets in tree stay O(visible rows), nowhere near 10,000.
    assert!(tree.len() < 40, "expected compact tree, got {}", tree.len());

    // Remember the WidgetId of row #5 before scrolling slightly.
    let root_children_before = tree.get(root).expect("root").children().to_vec();
    let row5_id_before = root_children_before[5];

    // Scroll by 2 rows (60px): range becomes 0..14 (first visible = 2, overscan = 2).
    scroll_y.set(60.0);
    rt.update();
    let tree = rt.widget_tree().expect("widget tree");
    let root_children_after = tree.get(root).expect("root").children().to_vec();
    assert_eq!(root_children_after.len(), 14);
    assert_eq!(
        root_children_after[5], row5_id_before,
        "row #5 widget must be preserved by stable key"
    );

    // Jump deep into the 10,000-row list.
    scroll_y.set(150_000.0); // row 5000 at top
    rt.update();
    let tree = rt.widget_tree().expect("widget tree");
    let texts = collect_texts(tree);
    assert_eq!(texts.len(), 14);
    assert_eq!(texts.first().map(String::as_str), Some("Item #4998"));
    assert_eq!(texts.last().map(String::as_str), Some("Item #5011"));
    assert!(tree.len() < 50);

    // Wheel event advances scroll_y.
    rt.dispatch_event(Event::Wheel(WheelEvent {
        widget_id: root,
        delta: ScrollDelta::Lines(0.0, 5.0),
        position: (10.0, 10.0),
        modifiers: Modifiers::default(),
    }))
    .expect("dispatch wheel");
    rt.update();
    let texts = collect_texts(rt.widget_tree().expect("tree"));
    assert_eq!(texts.first().map(String::as_str), Some("Item #5003"));
}

#[test]
fn updating_single_row_signal_rebuilds_only_that_row() {
    let source = Rc::new(TenThousandRows::new(1_000));
    let scroll_y = Signal::new(0.0_f32);
    let list = VirtualList::new(Rc::clone(&source), 30.0, 150.0, scroll_y).overscan(1);

    let mut rt = Runtime::new();
    rt.mount(list);

    let row2_before = source.row_builds[2].load(Ordering::Relaxed);
    let row3_before = source.row_builds[3].load(Ordering::Relaxed);
    assert_eq!(row2_before, 1);
    assert_eq!(row3_before, 1);

    // Mutate only row #2's signal.
    source.rows[2].set("Item #2 (updated)".to_string());
    rt.update();

    assert_eq!(source.row_builds[2].load(Ordering::Relaxed), 2);
    assert_eq!(
        source.row_builds[3].load(Ordering::Relaxed),
        1,
        "unrelated rows must not rebuild when only row #2 changes"
    );
    let texts = collect_texts(rt.widget_tree().expect("tree"));
    assert!(texts.iter().any(|t| t == "Item #2 (updated)"));
}
