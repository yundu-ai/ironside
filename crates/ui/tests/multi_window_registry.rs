use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerEventKind, WidgetNode,
};
use ironside_core::style::Style;
use ironside_ui::{
    CloseAction, PointerButton, Signal, WindowConfig, WindowRegistry, WindowRegistryError, signal,
};

struct CounterWindow {
    count: Signal<u32>,
}

impl Component for CounterWindow {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let count = self.count.clone();
        ctx.on_event(move |ev| {
            if let Event::Pointer(p) = ev
                && p.kind == PointerEventKind::Down
            {
                count.set(count.get() + 1);
                return EventPropagation::Stop;
            }
            EventPropagation::Continue
        });
        WidgetNode::text(format!("Count: {}", self.count.get())).with_style(Style {
            width: Some(120.0),
            height: Some(40.0),
            ..Style::default()
        })
    }
}

#[test]
fn window_registry_routes_events_per_window_and_supports_close_to_hide() {
    let c1 = signal(0u32);
    let c2 = signal(0u32);

    let mut reg = WindowRegistry::new(true);
    let w1 = reg
        .create_window(
            WindowConfig {
                title: "Main".into(),
                width: 400,
                height: 300,
                resizable: true,
            },
            CounterWindow { count: c1.clone() },
            1.0,
        )
        .unwrap();
    let w2 = reg
        .create_window(
            WindowConfig {
                title: "Progress".into(),
                width: 300,
                height: 120,
                resizable: false,
            },
            CounterWindow { count: c2.clone() },
            1.0,
        )
        .unwrap();

    assert_eq!(reg.len(), 2);
    assert_eq!(reg.visible_count(), 2);

    reg.route_click(w1, 10.0, 10.0, PointerButton::Left)
        .unwrap();
    assert_eq!(c1.get(), 1);
    assert_eq!(c2.get(), 0);

    reg.route_click(w2, 10.0, 10.0, PointerButton::Left)
        .unwrap();
    assert_eq!(c1.get(), 1);
    assert_eq!(c2.get(), 1);

    // Main window hides on close; Progress window closes on close.
    reg.set_close_policy(move |h| {
        if h == w1 {
            CloseAction::Hide
        } else {
            CloseAction::Close
        }
    });

    assert_eq!(reg.handle_close_requested(w1), Ok(CloseAction::Hide));
    assert_eq!(reg.is_visible(w1), Some(false));
    assert_eq!(reg.len(), 2);
    assert_eq!(c1.get(), 1);

    reg.show_window(w1).unwrap();
    assert_eq!(reg.is_visible(w1), Some(true));

    assert_eq!(reg.handle_close_requested(w2), Ok(CloseAction::Close));
    assert_eq!(reg.len(), 1);
    assert_eq!(
        reg.route_click(w2, 5.0, 5.0, PointerButton::Left),
        Err(WindowRegistryError::UnknownWindow(w2))
    );
}

#[test]
fn single_window_host_rejects_second_window_with_unsupported_error() {
    let mut reg = WindowRegistry::new(false);
    let _w1 = reg
        .create_window(
            WindowConfig::default(),
            CounterWindow { count: signal(0) },
            1.0,
        )
        .unwrap();
    let err = reg
        .create_window(
            WindowConfig::default(),
            CounterWindow { count: signal(0) },
            1.0,
        )
        .unwrap_err();
    assert_eq!(err, WindowRegistryError::MultiWindowUnsupported);
}
