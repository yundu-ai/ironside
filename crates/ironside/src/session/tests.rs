use crate::prelude::*;

struct CounterView(Signal<usize>);

impl Component for CounterView {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.0;
        rsx! {
            <Col surface p={16} gap={10}>
                <Row items-center gap={12}>
                    <Text title_md>"Count: " {count.get()}</Text>
                    <Spacer />
                    <PrimaryButton on_click={count.updater(|n| *n += 1)}>
                        "Increment"
                    </PrimaryButton>
                </Row>
            </Col>
        }
    }
}

#[test]
fn desktop_session_renders_and_updates_count_on_real_pointer_click() {
    let mut session = DesktopSession::new(CounterView(signal(0)), 420, 180);
    assert!(session.contains_text("Count: 0"));
    let scene = session.build_scene().expect("initial RenderScene");
    assert!(!scene.draw_calls.is_empty());

    assert!(session.click_text("Increment"));
    assert!(session.contains_text("Count: 1"));
    assert!(!session.contains_text("Count: 0"));
}

#[cfg(feature = "desktop")]
#[test]
fn desktop_session_exports_default_accesskit_tree_and_handles_at_click() {
    use ironside_platform::a11y::accesskit;

    let mut session = DesktopSession::new(CounterView(signal(0)), 420, 180);
    let ak = session
        .export_accesskit_update(true)
        .expect("default AccessKit tree update");
    assert_eq!(
        ak.tree.as_ref().and_then(|t| t.toolkit_name.as_deref()),
        Some("Ironside")
    );

    let (btn_id, _) = ak
        .nodes
        .iter()
        .find(|(_, node)| {
            node.role() == accesskit::Role::Button && node.label() == Some("Increment")
        })
        .expect("AccessKit tree must expose Increment button by default");

    let click = accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: *btn_id,
        data: None,
    };
    assert!(session.dispatch_accesskit_action(&click));
    assert!(session.contains_text("Count: 1"));

    let delta = session
        .export_accesskit_update(false)
        .expect("incremental AccessKit update after state change");
    assert!(delta.tree.is_none());
    assert!(
        delta
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Count: 1")),
        "incremental AccessKit update must reflect updated Count: 1 text"
    );
}

#[test]
fn non_dismissible_modal_backdrop_click_preserves_inner_focus() {
    use ironside_core::component::{DismissPolicy, OverlaySpec};

    struct ModalHost;
    impl Component for ModalHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![WidgetNode::overlay(
                OverlaySpec::modal().with_dismiss(DismissPolicy {
                    outside_pointer: false,
                    escape: false,
                }),
                WidgetNode::container(vec![WidgetNode::component(Button::new("ModalAction"))])
                    .with_style(Style::default().width(140.0).height(44.0)),
            )])
            .with_style(Style::default().width(400.0).height(300.0))
        }
    }

    let mut session = DesktopSession::new(ModalHost, 400, 300);
    session.focus_next();
    let focused_before = session.runtime().focused_widget();
    assert!(
        focused_before.is_some(),
        "modal auto-focus should focus ModalAction"
    );

    // Click outside the 140x44 modal content (on the backdrop) where outside_pointer == false.
    session.click_logical(350.0, 260.0);
    assert_eq!(
        session.runtime().focused_widget(),
        focused_before,
        "clicking backdrop of non-dismissible modal must preserve focus inside modal"
    );
}

#[test]
fn external_drop_dispatches_enter_hover_leave_drop_and_cancel_across_targets() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use ironside_core::component::{DropPayload, ExternalDropKind};
    use ironside_core::style::{FlexLayout, LayoutMode};

    struct DropZone {
        name: &'static str,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Component for DropZone {
        fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
            let name = self.name;
            let log = Rc::clone(&self.log);
            ctx.on_event(move |event| {
                if let Event::ExternalDrop(ev) = event {
                    let entry = match &ev.kind {
                        ExternalDropKind::Enter { .. } => format!("{name}:Enter"),
                        ExternalDropKind::Hover { .. } => format!("{name}:Hover"),
                        ExternalDropKind::Leave => format!("{name}:Leave"),
                        ExternalDropKind::Drop { .. } => format!("{name}:Drop"),
                        ExternalDropKind::Cancel => format!("{name}:Cancel"),
                        _ => format!("{name}:Other"),
                    };
                    log.borrow_mut().push(entry);
                    EventPropagation::Stop
                } else {
                    EventPropagation::Continue
                }
            });
            WidgetNode::container(vec![]).with_style(Style::default().width(100.0).height(100.0))
        }
    }

    struct TwoZones(Rc<RefCell<Vec<String>>>);
    impl Component for TwoZones {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::keyed_component(
                    "a",
                    DropZone {
                        name: "a",
                        log: Rc::clone(&self.0),
                    },
                ),
                WidgetNode::keyed_component(
                    "b",
                    DropZone {
                        name: "b",
                        log: Rc::clone(&self.0),
                    },
                ),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::row())),
                width: Some(200.0),
                height: Some(100.0),
                ..Style::default()
            })
        }
    }

    let log = Rc::new(RefCell::new(Vec::new()));
    let mut session = DesktopSession::new(TwoZones(Rc::clone(&log)), 200, 100);
    let payload = DropPayload::Text("hello".into());

    // Hover on zone A twice -> Enter once, Hover twice.
    session.handle_external_drop(
        40.0,
        40.0,
        ExternalDropKind::Hover {
            payload: payload.clone(),
            position: (40.0, 40.0),
        },
    );
    session.handle_external_drop(
        50.0,
        40.0,
        ExternalDropKind::Hover {
            payload: payload.clone(),
            position: (50.0, 40.0),
        },
    );
    // Move hover to zone B -> Leave(A), Enter(B), Hover(B).
    session.handle_external_drop(
        150.0,
        40.0,
        ExternalDropKind::Hover {
            payload: payload.clone(),
            position: (150.0, 40.0),
        },
    );
    // Drop on zone B -> Drop(B).
    session.handle_external_drop(
        150.0,
        40.0,
        ExternalDropKind::Drop {
            payload: payload.clone(),
            position: (150.0, 40.0),
        },
    );

    assert_eq!(
        *log.borrow(),
        vec![
            "a:Enter", "a:Hover", "a:Hover", "a:Leave", "b:Enter", "b:Hover", "b:Drop",
        ]
    );

    // Hover on zone A then Cancel -> Enter(A), Hover(A), Leave(A), Cancel(A).
    log.borrow_mut().clear();
    session.handle_external_drop(
        40.0,
        40.0,
        ExternalDropKind::Hover {
            payload,
            position: (40.0, 40.0),
        },
    );
    session.handle_external_drop(40.0, 40.0, ExternalDropKind::Cancel);
    assert_eq!(
        *log.borrow(),
        vec!["a:Enter", "a:Hover", "a:Leave", "a:Cancel"]
    );
}

#[test]
fn fullscreen_changed_event_and_unhandled_escape_detection() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use ironside_core::component::{EventPropagation, Key, Modifiers, WindowEvent};

    struct FullscreenListener {
        received: Rc<RefCell<Vec<bool>>>,
    }

    impl Component for FullscreenListener {
        fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
            let received = Rc::clone(&self.received);
            ctx.on_event(move |event| {
                if let Event::Window(WindowEvent::FullscreenChanged(is_fs)) = event {
                    received.borrow_mut().push(*is_fs);
                }
                EventPropagation::Continue
            });
            WidgetNode::text("fullscreen-host")
        }
    }

    let received = Rc::new(RefCell::new(Vec::new()));
    let mut session = DesktopSession::new(
        FullscreenListener {
            received: Rc::clone(&received),
        },
        420,
        180,
    );

    // FullscreenChanged must be delivered to mounted component listeners.
    let _ = session.handle_fullscreen_changed(true);
    let _ = session.handle_fullscreen_changed(false);
    assert_eq!(
        *received.borrow(),
        vec![true, false],
        "FullscreenChanged window events must be delivered to component listeners"
    );

    // Unhandled Escape returns handled == false so the host can exit fullscreen.
    let (_dirty, handled) = session.handle_keyboard_with_handled(Key::Escape, Modifiers::default());
    assert!(
        !handled,
        "plain view with no overlay should not handle Escape"
    );
}
