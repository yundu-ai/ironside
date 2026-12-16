use std::cell::Cell;

use ironside_core::component::{BuildContext, EventPropagation, WidgetNode};
use ironside_core::style::{Color, Style};
use ironside_engine::memory_renderer::MemoryRenderer;
use ironside_platform::{
    KeyboardEvent as PlatformKeyboardEvent, PointerEvent as PlatformPointerEvent,
};
use ironside_reactivity::{Signal, signal};

use super::*;

struct MockHost {
    size: (u32, u32),
    shown: bool,
    redraw_requests: Cell<usize>,
    events: Vec<PlatformEvent>,
    processed: usize,
}

impl MockHost {
    fn new(size: (u32, u32), events: Vec<PlatformEvent>) -> Self {
        Self {
            size,
            shown: false,
            redraw_requests: Cell::new(0),
            events,
            processed: 0,
        }
    }
}

impl PlatformHost for MockHost {
    fn show_window(&mut self) -> ironside_platform::Result<()> {
        self.shown = true;
        Ok(())
    }

    fn run_event_loop<F>(&mut self, mut callback: F) -> ironside_platform::Result<()>
    where
        F: FnMut(PlatformEvent) -> bool,
    {
        let events = std::mem::take(&mut self.events);
        for event in events {
            self.processed += 1;
            if !callback(event) {
                break;
            }
        }
        Ok(())
    }

    fn window_size(&self) -> (u32, u32) {
        self.size
    }

    fn request_redraw(&self) {
        self.redraw_requests.set(self.redraw_requests.get() + 1);
    }
}

struct InteractiveCounter {
    clicks: Signal<usize>,
    typed: Signal<String>,
}

impl Component for InteractiveCounter {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let clicks = self.clicks.clone();
        let typed = self.typed.clone();
        ctx.set_focusable(true);
        ctx.on_event(move |event| match event {
            Event::Pointer(_) => {
                clicks.set(clicks.get() + 1);
                EventPropagation::Stop
            }
            Event::Keyboard(kb) => {
                if let Key::Character(ch) = &kb.key {
                    let mut next = typed.get();
                    next.push_str(ch);
                    typed.set(next);
                }
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });
        WidgetNode::text(format!(
            "clicks={} text={}",
            self.clicks.get(),
            self.typed.get()
        ))
        .with_style(Style {
            width: Some(160.0),
            height: Some(40.0),
            background_color: Some(Color::rgb(30, 60, 120)),
            ..Style::empty()
        })
    }
}

#[test]
fn application_run_dispatches_pointer_keyboard_resize_and_stops_on_close() {
    let clicks = signal(0usize);
    let typed = signal(String::new());
    let mut host = MockHost::new(
        (320, 200),
        vec![
            PlatformEvent::Input(InputEvent::Pointer(PlatformPointerEvent {
                x: 20.0,
                y: 20.0,
                kind: PointerKind::Down(PlatformPointerButton::Left),
            })),
            PlatformEvent::Input(InputEvent::Keyboard(PlatformKeyboardEvent {
                key: "a".into(),
                pressed: true,
                modifiers: PlatformModifiers::default(),
            })),
            PlatformEvent::Window(PlatformWindowEvent::Resize(400, 300)),
            PlatformEvent::Window(PlatformWindowEvent::CloseRequested),
            // Must not be processed after CloseRequested returns false.
            PlatformEvent::Input(InputEvent::Pointer(PlatformPointerEvent {
                x: 20.0,
                y: 20.0,
                kind: PointerKind::Down(PlatformPointerButton::Left),
            })),
        ],
    );

    let app = Application::new().with_component(InteractiveCounter {
        clicks: clicks.clone(),
        typed: typed.clone(),
    });
    let mut renderer = MemoryRenderer::new(400, 300);
    app.run_with_renderer(&mut host, &mut renderer)
        .expect("application loop completes cleanly");

    assert!(host.shown);
    assert_eq!(host.processed, 4);
    assert_eq!(clicks.get(), 1);
    assert_eq!(typed.get(), "a");
    assert_eq!(host.redraw_requests.get(), 1);
    // Rendered frame contains the counter background color at pixel (20, 20).
    let idx = (20 * 400 + 20) * 4;
    assert_eq!(&renderer.buffer()[idx..idx + 4], &[30, 60, 120, 255]);
}

#[test]
fn application_run_executes_platform_host_loop_until_close() {
    let clicks = signal(0usize);
    let mut host = MockHost::new(
        (200, 100),
        vec![
            PlatformEvent::Input(InputEvent::Pointer(PlatformPointerEvent {
                x: 15.0,
                y: 15.0,
                kind: PointerKind::Down(PlatformPointerButton::Left),
            })),
            PlatformEvent::Window(PlatformWindowEvent::CloseRequested),
        ],
    );
    Application::new()
        .with_component(InteractiveCounter {
            clicks: clicks.clone(),
            typed: signal(String::new()),
        })
        .run(&mut host)
        .expect("run completes cleanly");
    assert!(host.shown);
    assert_eq!(host.redraw_requests.get(), 1);
    assert_eq!(host.processed, 2);
    assert_eq!(clicks.get(), 1);
}

#[test]
fn application_handle_platform_event_reports_redraw_and_close_accurately() {
    let clicks = signal(0usize);
    let typed = signal(String::new());
    let mut app = Application::new().with_component(InteractiveCounter {
        clicks: clicks.clone(),
        typed,
    });

    let step_click = app.handle_platform_event(PlatformEvent::Input(InputEvent::Pointer(
        PlatformPointerEvent {
            x: 10.0,
            y: 10.0,
            kind: PointerKind::Down(PlatformPointerButton::Left),
        },
    )));
    assert!(step_click.keep_running);
    assert!(step_click.needs_redraw);
    assert_eq!(clicks.get(), 1);

    let step_close =
        app.handle_platform_event(PlatformEvent::Window(PlatformWindowEvent::CloseRequested));
    assert!(!step_close.keep_running);
    assert!(!step_close.needs_redraw);
}
