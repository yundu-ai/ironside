use std::path::PathBuf;
use std::time::Duration;

use ironside_core::component::{
    BuildContext, Component, DropPayload, DroppedFile, Event, EventPropagation, ExternalDropKind,
    PointerEventKind, WidgetNode,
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
        let count = self.count;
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
            WindowConfig::new("Main", 400, 300),
            CounterWindow { count: c1 },
            1.0,
        )
        .unwrap();
    let w2 = reg
        .create_window(
            WindowConfig::new("Progress", 300, 120).with_resizable(false),
            CounterWindow { count: c2 },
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

struct DropCollector {
    dropped: Signal<Vec<String>>,
}

impl Component for DropCollector {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let dropped = self.dropped;
        ctx.on_event(move |ev| {
            if let Event::ExternalDrop(drop) = ev
                && let ExternalDropKind::Drop {
                    payload: DropPayload::Files(files),
                    ..
                } = &drop.kind
            {
                let mut next = dropped.get();
                next.extend(files.iter().map(|f| f.name.clone()));
                dropped.set(next);
                return EventPropagation::Stop;
            }
            EventPropagation::Continue
        });
        WidgetNode::text(format!("Dropped: {}", self.dropped.get().len())).with_style(Style {
            width: Some(200.0),
            height: Some(120.0),
            ..Style::default()
        })
    }
}

#[test]
fn window_registry_isolates_external_drops_titles_flushes_and_deadlines() {
    let main_drops = signal(Vec::<String>::new());
    let target_drops = signal(Vec::<String>::new());

    let mut reg = WindowRegistry::new(true);
    let main_win = reg
        .create_window(
            WindowConfig::new("Main", 800, 600),
            DropCollector {
                dropped: main_drops,
            },
            1.0,
        )
        .unwrap();
    let drop_win = reg
        .create_window(
            WindowConfig::new("Drop Target", 220, 156)
                .with_always_on_top(true)
                .with_decorations(false)
                .with_resizable(false),
            DropCollector {
                dropped: target_drops,
            },
            1.0,
        )
        .unwrap();

    let drop_kind = ExternalDropKind::Drop {
        payload: DropPayload::Files(vec![DroppedFile {
            name: "archive.zip".into(),
            path: Some(PathBuf::from("/tmp/archive.zip")),
            size: None,
            handle: 1,
        }]),
        position: (40.0, 40.0),
    };
    assert!(
        reg.route_external_drop(drop_win, 40.0, 40.0, drop_kind)
            .unwrap()
    );
    assert!(main_drops.get().is_empty());
    assert_eq!(target_drops.get(), vec!["archive.zip".to_string()]);

    reg.set_window_title(drop_win, "Drop Target (1)").unwrap();
    assert_eq!(reg.get(drop_win).unwrap().config.title, "Drop Target (1)");

    // Earliest timer deadline across all open windows is reported.
    reg.get_mut(main_win)
        .unwrap()
        .app
        .runtime_mut()
        .schedule_timer(Duration::from_millis(500), || {});
    reg.get_mut(drop_win)
        .unwrap()
        .app
        .runtime_mut()
        .schedule_timer(Duration::from_millis(120), || {});
    assert_eq!(reg.next_deadline(), Some(Duration::from_millis(120)));

    // Shared external signal updates flush across all affected windows.
    main_drops.set(vec!["manual.iso".into()]);
    let redrawn = reg.flush_all();
    assert_eq!(redrawn, vec![main_win]);
}
