use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::types::{Error, WidgetId};
use ironside_core::widget::WidgetKind;
use ironside_engine::runtime::{
    Event, EventPropagation, FocusEvent, Key, KeyboardEvent, Modifiers, PointerButton,
    PointerEvent, Runtime, WidgetChanges, WindowEvent,
};
use ironside_reactivity::{ReadSignal, Signal, WriteSignal, signal, split_signal};

fn pointer_click(widget_id: WidgetId) -> Event {
    Event::Pointer(PointerEvent {
        widget_id,
        position: (12.0, 24.0),
        button: PointerButton::Left,
    })
}

fn key_enter(widget_id: WidgetId) -> Event {
    Event::Keyboard(KeyboardEvent {
        widget_id,
        key: Key::Enter,
        modifiers: Modifiers::default(),
    })
}

fn focus_gained(widget_id: WidgetId) -> Event {
    Event::Focus(FocusEvent {
        widget_id,
        focused: true,
    })
}

struct EventLogger {
    label: &'static str,
    log: Rc<RefCell<Vec<String>>>,
    propagation: EventPropagation,
}

impl Component for EventLogger {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let label = self.label;
        let log = Rc::clone(&self.log);
        let propagation = self.propagation;
        ctx.on_event(move |event| {
            let kind = match event {
                Event::Pointer(_) => "pointer",
                Event::Keyboard(_) => "keyboard",
                Event::Focus(_) => "focus",
                Event::Window(_) => "window",
            };
            log.borrow_mut().push(format!("{label}:{kind}"));
            propagation
        });
        WidgetNode::text(self.label)
    }
}

#[test]
fn dispatches_pointer_keyboard_and_focus_events_to_target_widget() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(EventLogger {
        label: "target",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
    });

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    rt.dispatch_event(key_enter(root_id)).unwrap();
    rt.dispatch_event(focus_gained(root_id)).unwrap();

    assert_eq!(
        *log.borrow(),
        vec!["target:pointer", "target:keyboard", "target:focus"]
    );
}

#[test]
fn dispatching_to_nonexistent_or_empty_runtime_widget_returns_widget_error() {
    let mut rt = Runtime::new();
    let missing_id = WidgetId::new(9999);

    // Empty Runtime (nothing mounted yet).
    assert!(matches!(
        rt.dispatch_event(pointer_click(missing_id)),
        Err(Error::WidgetError(_))
    ));
    assert!(matches!(
        rt.dispatch_event(key_enter(missing_id)),
        Err(Error::WidgetError(_))
    ));
    assert!(matches!(
        rt.dispatch_event(focus_gained(missing_id)),
        Err(Error::WidgetError(_))
    ));

    // Mounted Runtime, non-existent WidgetId.
    let log = Rc::new(RefCell::new(Vec::new()));
    let root_id = rt.mount(EventLogger {
        label: "root",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
    });
    assert_ne!(root_id, missing_id);
    assert!(matches!(
        rt.dispatch_event(pointer_click(missing_id)),
        Err(Error::WidgetError(_))
    ));
    assert!(log.borrow().is_empty());

    // After explicit unmount, dispatching to previous WidgetId returns WidgetError.
    rt.unmount();
    assert!(matches!(
        rt.dispatch_event(pointer_click(root_id)),
        Err(Error::WidgetError(_))
    ));
    assert!(log.borrow().is_empty());
}

#[test]
fn window_event_does_not_participate_in_widget_bubbling_and_returns_ok() {
    let mut rt = Runtime::new();

    // WindowEvent on empty Runtime succeeds with no error.
    assert_eq!(rt.dispatch_event(Event::Window(WindowEvent::Close)), Ok(()));

    let log = Rc::new(RefCell::new(Vec::new()));
    let _root_id = rt.mount(EventLogger {
        label: "root",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
    });

    assert_eq!(
        rt.dispatch_event(Event::Window(WindowEvent::Resize(800, 600))),
        Ok(())
    );
    assert_eq!(rt.dispatch_event(Event::Window(WindowEvent::Focus)), Ok(()));
    assert_eq!(rt.dispatch_event(Event::Window(WindowEvent::Blur)), Ok(()));
    assert_eq!(rt.dispatch_event(Event::Window(WindowEvent::Close)), Ok(()));
    assert!(log.borrow().is_empty());
}

#[derive(Clone)]
struct BubbleBranch {
    label: &'static str,
    log: Rc<RefCell<Vec<String>>>,
    propagation: EventPropagation,
    child: Option<Box<BubbleBranch>>,
    inline_leaf: Option<&'static str>,
}

impl Component for BubbleBranch {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let label = self.label;
        let log = Rc::clone(&self.log);
        let propagation = self.propagation;
        ctx.on_event(move |event| {
            log.borrow_mut()
                .push(format!("{label}:{:?}", event.target_widget_id()));
            propagation
        });

        if let Some(inline_text) = self.inline_leaf {
            WidgetNode::container(vec![WidgetNode::text(inline_text)])
        } else if let Some(child) = &self.child {
            WidgetNode::component((**child).clone())
        } else {
            WidgetNode::text(self.label)
        }
    }
}

#[test]
fn event_bubbles_from_deep_target_and_inline_node_up_to_root() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));

    // Hierarchy: root -> grandparent -> parent -> leaf (container with inline text)
    let root_id = rt.mount(BubbleBranch {
        label: "root",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
        inline_leaf: None,
        child: Some(Box::new(BubbleBranch {
            label: "grandparent",
            log: Rc::clone(&log),
            propagation: EventPropagation::Continue,
            inline_leaf: None,
            child: Some(Box::new(BubbleBranch {
                label: "parent",
                log: Rc::clone(&log),
                propagation: EventPropagation::Continue,
                inline_leaf: None,
                child: Some(Box::new(BubbleBranch {
                    label: "leaf",
                    log: Rc::clone(&log),
                    propagation: EventPropagation::Continue,
                    inline_leaf: Some("inline-text"),
                    child: None,
                })),
            })),
        })),
    });

    let grandparent_id = rt.get_widget(root_id).unwrap().children()[0];
    let parent_id = rt.get_widget(grandparent_id).unwrap().children()[0];
    let leaf_id = rt.get_widget(parent_id).unwrap().children()[0];
    let inline_text_id = rt.get_widget(leaf_id).unwrap().children()[0];

    // Dispatching directly to leaf bubbles: leaf -> parent -> grandparent -> root.
    rt.dispatch_event(pointer_click(leaf_id)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec![
            format!("leaf:Some({leaf_id:?})"),
            format!("parent:Some({leaf_id:?})"),
            format!("grandparent:Some({leaf_id:?})"),
            format!("root:Some({leaf_id:?})"),
        ]
    );

    // Dispatching to an inline primitive node inside leaf bubbles up through leaf -> parent -> grandparent -> root
    // while keeping inline_text_id as event.target_widget_id().
    log.borrow_mut().clear();
    rt.dispatch_event(key_enter(inline_text_id)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec![
            format!("leaf:Some({inline_text_id:?})"),
            format!("parent:Some({inline_text_id:?})"),
            format!("grandparent:Some({inline_text_id:?})"),
            format!("root:Some({inline_text_id:?})"),
        ]
    );

    // Focus event also bubbles up the ancestor chain.
    log.borrow_mut().clear();
    rt.dispatch_event(focus_gained(parent_id)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec![
            format!("parent:Some({parent_id:?})"),
            format!("grandparent:Some({parent_id:?})"),
            format!("root:Some({parent_id:?})"),
        ]
    );
}

#[test]
fn stop_propagation_at_target_or_middle_ancestor_prevents_higher_ancestors() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));

    // Stop at target.
    let root_id = rt.mount(BubbleBranch {
        label: "root",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
        inline_leaf: None,
        child: Some(Box::new(BubbleBranch {
            label: "middle",
            log: Rc::clone(&log),
            propagation: EventPropagation::Continue,
            inline_leaf: None,
            child: Some(Box::new(BubbleBranch {
                label: "target",
                log: Rc::clone(&log),
                propagation: EventPropagation::Stop,
                inline_leaf: None,
                child: None,
            })),
        })),
    });
    let middle_id = rt.get_widget(root_id).unwrap().children()[0];
    let target_id = rt.get_widget(middle_id).unwrap().children()[0];

    rt.dispatch_event(pointer_click(target_id)).unwrap();
    assert_eq!(*log.borrow(), vec![format!("target:Some({target_id:?})")]);

    // Stop at middle ancestor: target and middle receive event, root does not.
    log.borrow_mut().clear();
    let root_id = rt.mount(BubbleBranch {
        label: "root",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
        inline_leaf: None,
        child: Some(Box::new(BubbleBranch {
            label: "middle",
            log: Rc::clone(&log),
            propagation: EventPropagation::Stop,
            inline_leaf: None,
            child: Some(Box::new(BubbleBranch {
                label: "target",
                log: Rc::clone(&log),
                propagation: EventPropagation::Continue,
                inline_leaf: None,
                child: None,
            })),
        })),
    });
    let middle_id = rt.get_widget(root_id).unwrap().children()[0];
    let target_id = rt.get_widget(middle_id).unwrap().children()[0];

    rt.dispatch_event(pointer_click(target_id)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec![
            format!("target:Some({target_id:?})"),
            format!("middle:Some({target_id:?})"),
        ]
    );
}

struct MultiHandlerChild {
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for MultiHandlerChild {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let log1 = Rc::clone(&self.log);
        ctx.on_event(move |_| {
            log1.borrow_mut().push("child:h1".into());
            EventPropagation::Stop
        });

        let log2 = Rc::clone(&self.log);
        ctx.on_event(move |_| {
            log2.borrow_mut().push("child:h2".into());
            EventPropagation::Continue
        });

        WidgetNode::text("multi")
    }
}

struct MultiHandlerParent {
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for MultiHandlerParent {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let log = Rc::clone(&self.log);
        ctx.on_event(move |_| {
            log.borrow_mut().push("parent".into());
            EventPropagation::Continue
        });
        WidgetNode::component(MultiHandlerChild {
            log: Rc::clone(&self.log),
        })
    }
}

#[test]
fn multiple_handlers_on_same_widget_all_run_before_stopping_ancestors() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(MultiHandlerParent {
        log: Rc::clone(&log),
    });
    let child_id = rt.get_widget(root_id).unwrap().children()[0];

    rt.dispatch_event(pointer_click(child_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["child:h1", "child:h2"]);
}

struct DynamicHandlerComponent {
    mode: Signal<Option<&'static str>>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for DynamicHandlerComponent {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        if let Some(tag) = self.mode.get() {
            let log = Rc::clone(&self.log);
            ctx.on_event(move |_| {
                log.borrow_mut().push(tag.to_string());
                EventPropagation::Continue
            });
        }
        WidgetNode::text("dynamic")
    }
}

#[test]
fn rebuild_replaces_old_event_handlers_and_clears_when_none_registered() {
    let mut rt = Runtime::new();
    let mode = signal(Some("v1"));
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(DynamicHandlerComponent {
        mode: mode.clone(),
        log: Rc::clone(&log),
    });

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["v1"]);

    // Rebuild with a new handler: old handler must not fire.
    log.borrow_mut().clear();
    mode.set(Some("v2"));
    rt.update();

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["v2"]);

    // Rebuild registering zero handlers: previous handler is cleared.
    log.borrow_mut().clear();
    mode.set(None);
    rt.update();

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert!(log.borrow().is_empty());
}

struct MatchedChildWithTag {
    tag: Option<&'static str>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for MatchedChildWithTag {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        if let Some(tag) = self.tag {
            let log = Rc::clone(&self.log);
            ctx.on_event(move |_| {
                log.borrow_mut().push(tag.to_string());
                EventPropagation::Continue
            });
        }
        WidgetNode::text("matched-child")
    }
}

struct ParentReplacingChildHandler {
    child_tag: Signal<Option<&'static str>>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for ParentReplacingChildHandler {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(MatchedChildWithTag {
            tag: self.child_tag.get(),
            log: Rc::clone(&self.log),
        })
    }
}

#[test]
fn parent_rebuild_replaces_event_handlers_on_matched_child_preserving_widget_id() {
    let mut rt = Runtime::new();
    let child_tag = signal(Some("child-v1"));
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(ParentReplacingChildHandler {
        child_tag: child_tag.clone(),
        log: Rc::clone(&log),
    });
    let child_id = rt.get_widget(root_id).unwrap().children()[0];

    rt.dispatch_event(pointer_click(child_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["child-v1"]);

    // Parent rebuilds, child keeps WidgetId but gets updated handler.
    log.borrow_mut().clear();
    child_tag.set(Some("child-v2"));
    rt.update();
    assert_eq!(rt.get_widget(root_id).unwrap().children(), &[child_id]);

    rt.dispatch_event(pointer_click(child_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["child-v2"]);

    // Parent rebuilds, child registers no handler.
    log.borrow_mut().clear();
    child_tag.set(None);
    rt.update();
    assert_eq!(rt.get_widget(root_id).unwrap().children(), &[child_id]);

    rt.dispatch_event(pointer_click(child_id)).unwrap();
    assert!(log.borrow().is_empty());
}

struct PanicSafeHandlerComponent {
    should_panic: Signal<bool>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for PanicSafeHandlerComponent {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        if self.should_panic.get() {
            let log = Rc::clone(&self.log);
            ctx.on_event(move |_| {
                log.borrow_mut().push("aborted".into());
                EventPropagation::Continue
            });
            panic!("intentional rebuild panic");
        }
        let log = Rc::clone(&self.log);
        ctx.on_event(move |_| {
            log.borrow_mut().push("survived".into());
            EventPropagation::Continue
        });
        WidgetNode::text("ok")
    }
}

#[test]
fn panic_during_rebuild_preserves_previous_event_handlers() {
    let mut rt = Runtime::new();
    let should_panic = signal(false);
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(PanicSafeHandlerComponent {
        should_panic: should_panic.clone(),
        log: Rc::clone(&log),
    });

    should_panic.set(true);
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        rt.update();
    }));
    assert!(res.is_err());

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["survived"]);
}

struct ConditionalChildParent {
    show_child: Signal<bool>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for ConditionalChildParent {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let log = Rc::clone(&self.log);
        ctx.on_event(move |_| {
            log.borrow_mut().push("parent".into());
            EventPropagation::Continue
        });
        if self.show_child.get() {
            WidgetNode::component(EventLogger {
                label: "child",
                log: Rc::clone(&self.log),
                propagation: EventPropagation::Continue,
            })
        } else {
            WidgetNode::empty()
        }
    }
}

#[test]
fn dispatching_to_unmounted_child_returns_widget_error_without_invoking_handlers() {
    let mut rt = Runtime::new();
    let show_child = signal(true);
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(ConditionalChildParent {
        show_child: show_child.clone(),
        log: Rc::clone(&log),
    });
    let child_id = rt.get_widget(root_id).unwrap().children()[0];

    rt.dispatch_event(pointer_click(child_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["child:pointer", "parent"]);

    // Unmount child via parent rebuild.
    log.borrow_mut().clear();
    show_child.set(false);
    rt.update();

    assert!(matches!(
        rt.dispatch_event(pointer_click(child_id)),
        Err(Error::WidgetError(_))
    ));
    assert!(log.borrow().is_empty());

    // Parent itself is still mounted and receives events normally.
    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["parent"]);
}

struct ClickCounter {
    count: Signal<i32>,
    builds: Rc<Cell<usize>>,
}

impl Component for ClickCounter {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.builds.set(self.builds.get() + 1);
        let count = self.count.clone();
        ctx.on_event(move |event| {
            if matches!(
                event,
                Event::Pointer(PointerEvent {
                    button: PointerButton::Left,
                    ..
                })
            ) {
                count.set(count.get() + 1);
            }
            EventPropagation::Continue
        });
        WidgetNode::text(format!("Count: {}", self.count.get()))
    }
}

#[test]
fn interaction_writes_signal_and_updates_widget_tree_and_change_subscribers_on_update() {
    let mut rt = Runtime::new();
    let count = signal(0);
    let builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(ClickCounter {
        count: count.clone(),
        builds: Rc::clone(&builds),
    });

    let changes_log: Rc<RefCell<Vec<WidgetChanges>>> = Rc::new(RefCell::new(Vec::new()));
    let changes_log_cb = Rc::clone(&changes_log);
    let _sub = rt.subscribe_changes(move |changes| {
        changes_log_cb.borrow_mut().push(changes.clone());
    });

    assert_eq!(builds.get(), 1);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("Count: 0".into())
    );

    // Dispatching click mutates Signal immediately, but does NOT rebuild before update().
    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(count.get(), 1);
    assert_eq!(builds.get(), 1);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("Count: 0".into())
    );
    assert!(changes_log.borrow().is_empty());

    // Explicit update() rebuilds and notifies subscribers.
    rt.update();
    assert_eq!(builds.get(), 2);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("Count: 1".into())
    );
    assert_eq!(changes_log.borrow().len(), 1);
    assert_eq!(changes_log.borrow()[0].rebuilt, HashSet::from([root_id]));
    assert!(changes_log.borrow()[0].added.is_empty());
    assert!(changes_log.borrow()[0].removed.is_empty());

    // Second click + update advances to Count: 2.
    rt.dispatch_event(pointer_click(root_id)).unwrap();
    rt.update();
    assert_eq!(builds.get(), 3);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("Count: 2".into())
    );
    assert_eq!(changes_log.borrow().len(), 2);
    assert_eq!(changes_log.borrow()[1].rebuilt, HashSet::from([root_id]));

    // Multiple events before one update() batch into a single rebuild.
    rt.dispatch_event(pointer_click(root_id)).unwrap();
    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(builds.get(), 3);
    rt.update();
    assert_eq!(builds.get(), 4);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("Count: 4".into())
    );
}

struct CallbackButton {
    label: &'static str,
    on_click: Rc<dyn Fn()>,
}

impl Component for CallbackButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let on_click = Rc::clone(&self.on_click);
        ctx.on_event(move |event| {
            if matches!(event, Event::Pointer(_)) {
                on_click();
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        WidgetNode::text(self.label)
    }
}

struct CallbackParent {
    total: Signal<i32>,
}

impl Component for CallbackParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let total_for_cb = self.total.clone();
        let on_click: Rc<dyn Fn()> = Rc::new(move || {
            total_for_cb.set(total_for_cb.get() + 1);
        });
        WidgetNode::container(vec![
            WidgetNode::text(format!("Total: {}", self.total.get())),
            WidgetNode::component(CallbackButton {
                label: "Increment",
                on_click,
            }),
        ])
    }
}

#[test]
fn child_notifies_parent_via_callback_prop_to_update_parent_ui() {
    let mut rt = Runtime::new();
    let total = signal(0);

    let root_id = rt.mount(CallbackParent {
        total: total.clone(),
    });
    let children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (label_id, button_id) = (children[0], children[1]);

    assert_eq!(
        rt.get_widget(label_id).unwrap().kind(),
        &WidgetKind::Text("Total: 0".into())
    );

    rt.dispatch_event(pointer_click(button_id)).unwrap();
    assert_eq!(total.get(), 1);
    rt.update();
    assert_eq!(
        rt.get_widget(label_id).unwrap().kind(),
        &WidgetKind::Text("Total: 1".into())
    );

    rt.dispatch_event(pointer_click(button_id)).unwrap();
    rt.update();
    assert_eq!(
        rt.get_widget(label_id).unwrap().kind(),
        &WidgetKind::Text("Total: 2".into())
    );
}

struct WriteSignalChild {
    write_status: WriteSignal<String>,
}

impl Component for WriteSignalChild {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let write_status = self.write_status.clone();
        ctx.on_event(move |event| {
            if let Event::Keyboard(kb) = event {
                match &kb.key {
                    Key::Enter => {
                        write_status.set("submitted".into());
                        return EventPropagation::Stop;
                    }
                    Key::Character(ch) => {
                        write_status.set(format!("typed:{ch}"));
                        return EventPropagation::Stop;
                    }
                    _ => {}
                }
            }
            EventPropagation::Continue
        });
        WidgetNode::text("input")
    }
}

struct WriteSignalParent {
    read_status: ReadSignal<String>,
    write_status: WriteSignal<String>,
}

impl Component for WriteSignalParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text(format!("Status: {}", self.read_status.get())),
            WidgetNode::component(WriteSignalChild {
                write_status: self.write_status.clone(),
            }),
        ])
    }
}

#[test]
fn child_notifies_parent_via_write_signal_prop_to_update_parent_ui() {
    let mut rt = Runtime::new();
    let (read_status, write_status) = split_signal(signal(String::from("idle")));

    let root_id = rt.mount(WriteSignalParent {
        read_status,
        write_status,
    });
    let children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (status_id, child_id) = (children[0], children[1]);

    assert_eq!(
        rt.get_widget(status_id).unwrap().kind(),
        &WidgetKind::Text("Status: idle".into())
    );

    // Child handles Character key and writes parent's WriteSignal.
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: child_id,
        key: Key::Character("x".into()),
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(
        rt.get_widget(status_id).unwrap().kind(),
        &WidgetKind::Text("Status: typed:x".into())
    );

    // Child handles Enter key and writes parent's WriteSignal.
    rt.dispatch_event(key_enter(child_id)).unwrap();
    rt.update();
    assert_eq!(
        rt.get_widget(status_id).unwrap().kind(),
        &WidgetKind::Text("Status: submitted".into())
    );
}
