use std::cell::Cell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, Key, KeyboardEvent, Modifiers, WidgetNode,
};
use ironside_core::semantic::SemanticKey;
use ironside_core::style::Color;
use ironside_engine::runtime::Runtime;
use ironside_reactivity::{Signal, on_cleanup};
use ironside_widget::controls::{ColorPicker, ComboBox, DatePicker, SelectOption, SimpleDate};

struct RebuildHost {
    tick: Signal<u32>,
    show_child: Signal<bool>,
    selected_opt: Signal<String>,
    selected_date: Signal<SimpleDate>,
    color: Signal<Color>,
    cleanup_hits: Rc<Cell<usize>>,
}

struct ScopedTracker {
    cleanup_hits: Rc<Cell<usize>>,
}

impl Component for ScopedTracker {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let hits = Rc::clone(&self.cleanup_hits);
        let counter = ctx.use_state("counter", || {
            on_cleanup(move || hits.set(hits.get() + 1));
            Signal::new(42u32)
        });
        WidgetNode::text(format!("count={}", counter.get()))
    }
}

impl Component for RebuildHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tick = self.tick.get();
        let mut children = vec![
            WidgetNode::text(format!("tick={tick}")),
            WidgetNode::keyed_component(
                "combo",
                ComboBox::new(
                    vec![
                        SelectOption::new("a", "Alpha"),
                        SelectOption::new("b", "Beta"),
                        SelectOption::new("c", "Gamma"),
                    ],
                    self.selected_opt,
                )
                .semantic_key(SemanticKey::new("host/combo").unwrap()),
            ),
            WidgetNode::keyed_component(
                "date",
                DatePicker::new(self.selected_date)
                    .semantic_key(SemanticKey::new("host/date").unwrap()),
            ),
            WidgetNode::keyed_component(
                "color",
                ColorPicker::new(self.color).semantic_key(SemanticKey::new("host/color").unwrap()),
            ),
        ];
        if self.show_child.get() {
            children.push(WidgetNode::keyed_component(
                "scoped",
                ScopedTracker {
                    cleanup_hits: Rc::clone(&self.cleanup_hits),
                },
            ));
        }
        WidgetNode::container(children)
    }
}

fn find_widget_by_semantic_key(rt: &Runtime, key: &str) -> ironside_core::types::WidgetId {
    let tree = rt.widget_tree().unwrap();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        if let Some(w) = tree.get(id) {
            if w.semantics().is_some_and(|s| s.key.as_str() == key) {
                return id;
            }
            stack.extend_from_slice(w.children());
        }
    }
    panic!("widget with semantic key `{key}` not found");
}

#[test]
fn retained_local_state_survives_parent_rebuild_and_cleans_up_scope_on_unmount() {
    let tick = Signal::new(0u32);
    let show_child = Signal::new(true);
    let selected_opt = Signal::new(String::new());
    let selected_date = Signal::new(SimpleDate::new(2026, 6, 15));
    let color = Signal::new(Color::rgb(10, 20, 30));
    let cleanup_hits = Rc::new(Cell::new(0usize));

    let mut rt = Runtime::new();
    let _root = rt.mount(RebuildHost {
        tick,
        show_child,
        selected_opt,
        selected_date,
        color,
        cleanup_hits: Rc::clone(&cleanup_hits),
    });

    // Open DatePicker via keyboard activation on its widget.
    let date_id = find_widget_by_semantic_key(&rt, "host/date");
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: date_id,
        key: Key::Enter,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(
        rt.overlay_stack().len(),
        1,
        "date picker overlay should open"
    );

    // Open ComboBox and move highlight down once (0 -> 1).
    let combo_id = find_widget_by_semantic_key(&rt, "host/combo");
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: combo_id,
        key: Key::ArrowDown,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(
        rt.overlay_stack().len(),
        2,
        "both date picker and combobox overlays should be open"
    );

    // Trigger repeated parent rebuilds: child local state must NOT reset!
    for next_tick in 1..=3 {
        tick.set(next_tick);
        rt.update();
        assert_eq!(
            rt.overlay_stack().len(),
            2,
            "overlays must survive parent rebuild tick {next_tick}"
        );
    }

    // Pressing Enter on ComboBox selects index 1 ("b") proving highlight survived rebuilds.
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: combo_id,
        key: Key::Enter,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(selected_opt.get(), "b");

    // External color change updates ColorPicker via Effect without writing in build().
    color.set(Color::rgb(200, 100, 50));
    rt.update();
    let color_id = find_widget_by_semantic_key(&rt, "host/color");
    let color_val = rt
        .get_widget(color_id)
        .and_then(|w| w.semantics())
        .and_then(|s| s.value.clone());
    assert_eq!(color_val.as_deref(), Some("#C86432"));

    // Unmounting ScopedTracker disposes its reactive Scope exactly once.
    assert_eq!(cleanup_hits.get(), 0);
    show_child.set(false);
    rt.update();
    assert_eq!(cleanup_hits.get(), 1);
}
