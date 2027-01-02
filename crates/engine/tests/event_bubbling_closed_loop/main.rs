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

mod part_1;
mod part_2;

fn pointer_click(widget_id: WidgetId) -> Event {
    Event::Pointer(PointerEvent::down(
        widget_id,
        (12.0, 24.0),
        PointerButton::Left,
    ))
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
                Event::Wheel(_) => "wheel",
                Event::Keyboard(_) => "keyboard",
                Event::Ime(_) => "ime",
                Event::ExternalDrop(_) => "external_drop",
                Event::Focus(_) => "focus",
                Event::Window(_) => "window",
                _ => "other",
            };
            log.borrow_mut().push(format!("{label}:{kind}"));
            propagation
        });
        WidgetNode::text(self.label)
    }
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

#[cfg(panic = "unwind")]
struct PanicSafeHandlerComponent {
    should_panic: Signal<bool>,
    log: Rc<RefCell<Vec<String>>>,
}

#[cfg(panic = "unwind")]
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

struct ClickCounter {
    count: Signal<i32>,
    builds: Rc<Cell<usize>>,
}

impl Component for ClickCounter {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.builds.set(self.builds.get() + 1);
        let count = self.count;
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
        let total_for_cb = self.total;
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

struct WriteSignalChild {
    write_status: WriteSignal<String>,
}

impl Component for WriteSignalChild {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let write_status = self.write_status;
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
                write_status: self.write_status,
            }),
        ])
    }
}
