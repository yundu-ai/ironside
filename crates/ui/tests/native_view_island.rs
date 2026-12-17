use std::cell::Cell;
use std::ptr::NonNull;
use std::rc::Rc;

use ironside_platform::native_island::linux::{
    FakeX11Backend, FakeX11Op, LinuxDisplayServer, WaylandFallbackHost, X11HostCore, X11KeyInput,
    detect_display_server, extract_x11_parent_window,
};
use ironside_platform::native_island::windows::{
    FakeWin32Backend, FakeWin32Op, Win32HostCore, logical_to_win32_rect,
};
use ironside_platform::{NativeIslandCapability, NativeIslandError, NativeIslandUnsupportedReason};
use ironside_ui::{
    Border, BorderStyle, BuildContext, Color, Component, DesktopApp, Event, EventPropagation,
    FlexLayout, Insets, Key, KeyModifiers, LayoutMode, MockNativeViewHost, NativeHostCall,
    NativeIslandManager, NativeTextInputState, PointerButton, Signal, Size, Style, WidgetKind,
    WidgetNode, signal,
};
use winit::raw_window_handle::{RawWindowHandle, WaylandWindowHandle};

struct HybridIslandDemo {
    text: Signal<String>,
    show_input: Signal<bool>,
    shortcut_hits: Rc<Cell<usize>>,
    clear_clicks: Rc<Cell<usize>>,
}

impl Component for HybridIslandDemo {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let shortcut_hits = Rc::clone(&self.shortcut_hits);
        ctx.on_event(move |event| {
            if let Event::Keyboard(kb) = event {
                if kb.key == Key::Backspace {
                    shortcut_hits.set(shortcut_hits.get() + 1);
                    return EventPropagation::Stop;
                }
            }
            EventPropagation::Continue
        });

        let preview = format!("GPU 预览: {}", self.text.get());
        let island = if self.show_input.get() {
            WidgetNode::placeholder("native-input").with_style(Style {
                height: Some(36.0),
                border: Some(Border {
                    width: 1.0,
                    color: Color::rgb(96, 210, 255),
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            })
        } else {
            WidgetNode::Empty
        };

        WidgetNode::container(vec![
            WidgetNode::text(preview).with_style(Style {
                color: Some(Color::white()),
                font_size: Some(16.0),
                ..Style::empty()
            }),
            island,
            WidgetNode::component(ClearGpuButton {
                text: self.text.clone(),
                clicks: Rc::clone(&self.clear_clicks),
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                cross_align: ironside_ui::FlexAlign::Stretch,
                gap: 12.0,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::all(16.0)),
            background_color: Some(Color::rgb(20, 24, 34)),
            ..Style::empty()
        })
    }
}

struct ClearGpuButton {
    text: Signal<String>,
    clicks: Rc<Cell<usize>>,
}

impl Component for ClearGpuButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let text = self.text.clone();
        let clicks = Rc::clone(&self.clicks);
        ctx.on_event(move |event| {
            if matches!(event, Event::Pointer(_)) {
                clicks.set(clicks.get() + 1);
                text.set(String::new());
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        WidgetNode::text("清空输入框").with_style(Style {
            height: Some(32.0),
            background_color: Some(Color::rgb(200, 60, 60)),
            color: Some(Color::white()),
            ..Style::empty()
        })
    }
}

fn collect_islands(app: &DesktopApp, text: &Signal<String>) -> Vec<NativeTextInputState> {
    let Some(tree) = app.runtime().widget_tree() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(w) = tree.get(id) else { continue };
        if let WidgetKind::Placeholder { key } = w.kind() {
            if key == "native-input" {
                if let Some(geom) = app.layout().geometry(id) {
                    out.push(NativeTextInputState {
                        id,
                        frame: geom.rect,
                        value: text.get(),
                        placeholder: "输入中文或英文...".to_string(),
                        visible: true,
                    });
                }
            }
        }
        for &c in w.children().iter().rev() {
            stack.push(c);
        }
    }
    out
}

#[test]
fn native_view_island_lifecycle_sync_loop_free_binding_and_focus_exclusivity() {
    let text = signal("初始文本".to_string());
    let show_input = signal(true);
    let shortcut_hits = Rc::new(Cell::new(0));
    let clear_clicks = Rc::new(Cell::new(0));

    let mut app = DesktopApp::new(
        HybridIslandDemo {
            text: text.clone(),
            show_input: show_input.clone(),
            shortcut_hits: Rc::clone(&shortcut_hits),
            clear_clicks: Rc::clone(&clear_clicks),
        },
        Size::new(400.0, 300.0),
        1.0,
    );
    app.focus_next();

    let mut islands = NativeIslandManager::new(MockNativeViewHost::new());
    let desired = collect_islands(&app, &text);
    assert_eq!(desired.len(), 1);
    let island_id = desired[0].id;
    let initial_frame = desired[0].frame;

    islands.sync(&desired);
    assert_eq!(islands.live_count(), 1);
    assert_eq!(
        islands.host().calls(),
        &[NativeHostCall::Create {
            id: island_id,
            frame: initial_frame,
            value: "初始文本".to_string(),
            placeholder: "输入中文或英文...".to_string(),
        }]
    );
    islands.host_mut().clear_calls();

    app.handle_resize(600, 300, 1.0);
    let resized = collect_islands(&app, &text);
    assert!(resized[0].frame.width > initial_frame.width);
    islands.sync(&resized);
    assert_eq!(
        islands.host().calls(),
        &[NativeHostCall::UpdateFrame {
            id: island_id,
            frame: resized[0].frame,
        }]
    );
    islands.host_mut().clear_calls();

    islands.on_native_focus(island_id);
    assert!(!islands.should_route_keyboard_to_runtime());
    if islands.should_route_keyboard_to_runtime() {
        app.handle_keyboard(Key::Backspace, KeyModifiers::default());
    }
    assert_eq!(shortcut_hits.get(), 0);

    if let Some(updated) = islands.on_native_text_changed(island_id, "你好 Ironside".to_string())
    {
        text.set(updated);
    }
    app.handle_resize(600, 300, 1.0);
    let after_native_input = collect_islands(&app, &text);
    islands.sync(&after_native_input);
    assert!(
        islands.host().calls().is_empty(),
        "loop-free sync must not echo back native text update"
    );

    let tree = app.runtime().widget_tree().unwrap();
    let clear_id = tree.get(tree.root_id()).unwrap().children()[2];
    let clear_rect = app.layout().geometry(clear_id).unwrap().rect;
    islands.on_gpu_pointer_down(Some(clear_id));
    assert!(islands.should_route_keyboard_to_runtime());
    assert!(app.handle_physical_click(
        f64::from(clear_rect.x + 10.0),
        f64::from(clear_rect.y + 10.0),
        PointerButton::Left,
    ));
    assert_eq!(clear_clicks.get(), 1);
    assert_eq!(text.get(), "");

    let after_clear = collect_islands(&app, &text);
    islands.sync(&after_clear);
    assert_eq!(
        islands.host().calls(),
        &[
            NativeHostCall::Blur { id: island_id },
            NativeHostCall::UpdateText {
                id: island_id,
                value: String::new(),
            },
        ]
    );
    islands.host_mut().clear_calls();

    assert!(
        app.handle_keyboard(Key::Backspace, KeyModifiers::default()) || shortcut_hits.get() == 1
    );
    assert_eq!(shortcut_hits.get(), 1);

    islands.on_native_focus(island_id);
    show_input.set(false);
    app.handle_resize(600, 300, 1.0);
    let after_hide = collect_islands(&app, &text);
    assert!(after_hide.is_empty());
    islands.sync(&after_hide);
    assert_eq!(islands.live_count(), 0);
    assert!(islands.should_route_keyboard_to_runtime());
    assert_eq!(
        islands.host().calls(),
        &[NativeHostCall::Destroy { id: island_id }]
    );
    assert!(
        islands
            .on_native_text_changed(island_id, "stale".into())
            .is_none()
    );
}

type DemoAppHarness = (DesktopApp, Signal<String>, Rc<Cell<usize>>, Rc<Cell<usize>>);

fn build_demo_app(initial: &str) -> DemoAppHarness {
    let text = signal(initial.to_string());
    let show_input = signal(true);
    let shortcut_hits = Rc::new(Cell::new(0));
    let clear_clicks = Rc::new(Cell::new(0));
    let mut app = DesktopApp::new(
        HybridIslandDemo {
            text: text.clone(),
            show_input,
            shortcut_hits: Rc::clone(&shortcut_hits),
            clear_clicks: Rc::clone(&clear_clicks),
        },
        Size::new(400.0, 300.0),
        1.0,
    );
    app.focus_next();
    (app, text, shortcut_hits, clear_clicks)
}

#[test]
fn win32_host_core_e2e_hidpi_utf16_echo_suppression_focus_and_dual_teardown() {
    let (mut app, text, shortcut_hits, clear_clicks) = build_demo_app("初始Win32");
    let backend = FakeWin32Backend::new();
    let state = backend.state();
    let mut islands = NativeIslandManager::new(Win32HostCore::new(backend.clone(), 1.0).unwrap());

    assert_eq!(islands.capability(), NativeIslandCapability::full_native());
    assert!(state.borrow().clip_children_enabled);
    assert_eq!(state.borrow().subclass_install_count, 1);

    let desired = collect_islands(&app, &text);
    let frame = desired[0].frame;
    islands.sync(&desired);
    assert_eq!(state.borrow().edits.len(), 1);
    assert_eq!(state.borrow().suppressed_echo_count, 1);

    // ScaleFactorChanged (1.0 -> 1.5 -> 2.0) with unchanged logical Rect reflows physical pixels.
    islands.update_viewport(app.logical_size(), 1.5);
    assert_eq!(
        state.borrow().edits[&1].rect,
        logical_to_win32_rect(frame, 1.5)
    );
    islands.update_viewport(app.logical_size(), 2.0);
    assert_eq!(
        state.borrow().edits[&1].rect,
        logical_to_win32_rect(frame, 2.0)
    );

    // Native focus blocks Runtime Backspace shortcut; CJK + emoji UTF-16 input syncs loop-free.
    backend.simulate_focus(1);
    assert!(islands.process_host_events().is_empty());
    assert!(!islands.should_route_keyboard_to_runtime());
    if islands.should_route_keyboard_to_runtime() {
        app.handle_keyboard(Key::Backspace, KeyModifiers::default());
    }
    assert_eq!(shortcut_hits.get(), 0);

    backend.simulate_user_text(1, "微软拼音🦀Win32");
    let updates = islands.process_host_events();
    assert_eq!(updates.len(), 1);
    text.set(updates[0].1.clone());
    app.flush_external_updates();
    state.borrow_mut().ops.clear();
    islands.sync(&collect_islands(&app, &text));
    assert!(
        !state
            .borrow()
            .ops
            .iter()
            .any(|op| matches!(op, FakeWin32Op::SetText(_))),
        "loop-free sync must not write back native Win32 text update"
    );

    // Clicking GPU Clear button blurs EDIT back to parent HWND and suppresses SetWindowTextW echo.
    let tree = app.runtime().widget_tree().unwrap();
    let clear_id = tree.get(tree.root_id()).unwrap().children()[2];
    let clear_rect = app.layout().geometry(clear_id).unwrap().rect;
    islands.on_gpu_pointer_down(Some(clear_id));
    assert!(islands.should_route_keyboard_to_runtime());
    assert_eq!(state.borrow().parent_focus_calls, 1);
    assert!(app.handle_physical_click(
        f64::from(clear_rect.x + 10.0),
        f64::from(clear_rect.y + 10.0),
        PointerButton::Left,
    ));
    assert_eq!(clear_clicks.get(), 1);
    assert_eq!(text.get(), "");
    islands.sync(&collect_islands(&app, &text));
    assert!(islands.process_host_events().is_empty());
    assert_eq!(state.borrow().suppressed_echo_count, 2);

    assert!(
        app.handle_keyboard(Key::Backspace, KeyModifiers::default()) || shortcut_hits.get() == 1
    );
    assert_eq!(shortcut_hits.get(), 1);

    // Path A: Normal Drop blurs, destroys EDIT, removes subclass, and reclaims dwRefData once.
    backend.simulate_focus(1);
    let _ = islands.process_host_events();
    state.borrow_mut().ops.clear();
    drop(islands);
    {
        let s = state.borrow();
        assert!(s.edits.is_empty());
        assert!(!s.subclass_installed);
        assert_eq!(s.ref_data_allocated, 1);
        assert_eq!(s.ref_data_reclaimed, 1);
        assert_eq!(
            s.ops,
            vec![
                FakeWin32Op::FocusParent,
                FakeWin32Op::DestroyEdit(1),
                FakeWin32Op::RemoveSubclass,
                FakeWin32Op::ReclaimRefData,
            ]
        );
    }

    // Path B: Parent WM_NCDESTROY before Drop leaves zero double-destroy or double-reclaim.
    let backend2 = FakeWin32Backend::new();
    let state2 = backend2.state();
    {
        let mut islands2 =
            NativeIslandManager::new(Win32HostCore::new(backend2.clone(), 1.0).unwrap());
        islands2.sync(&collect_islands(&app, &text));
        backend2.simulate_focus(1);
        let _ = islands2.process_host_events();
        state2.borrow_mut().ops.clear();
        backend2.simulate_parent_ncdestroy();
    }
    let s2 = state2.borrow();
    assert!(!s2.parent_alive);
    assert!(s2.edits.is_empty());
    assert_eq!(s2.subclass_remove_count, 1);
    assert_eq!(s2.ref_data_reclaimed, 1);
    assert_eq!(
        s2.ops,
        vec![FakeWin32Op::RemoveSubclass, FakeWin32Op::ReclaimRefData]
    );
}

#[test]
fn linux_x11_host_core_e2e_clamp_utf8_editing_focus_and_dual_teardown() {
    let (mut app, text, shortcut_hits, clear_clicks) = build_demo_app("X11");
    let backend = FakeX11Backend::new();
    let state = backend.state();
    let mut islands = NativeIslandManager::new(X11HostCore::new(backend.clone(), 1.0));

    assert_eq!(
        islands.capability(),
        NativeIslandCapability::x11_child_window()
    );
    assert!(!islands.capability().native_ime);

    // Zero-extent layout still clamps X11 child window width and height to >= 1.
    let mut zero_spec = collect_islands(&app, &text);
    zero_spec[0].frame.width = 0.0;
    zero_spec[0].frame.height = 0.0;
    islands.sync(&zero_spec);
    assert_eq!(state.borrow().windows[&100].rect.2, 1);
    assert_eq!(state.borrow().windows[&100].rect.3, 1);

    // Normal layout + HiDPI scale factor update reconfigures child window.
    let normal = collect_islands(&app, &text);
    islands.sync(&normal);
    islands.update_viewport(app.logical_size(), 2.0);
    assert!(state.borrow().windows[&100].rect.2 > 100);

    // ButtonPress focuses X11 child window and shields Runtime shortcuts.
    backend.simulate_button_press(100);
    assert!(islands.process_host_events().is_empty());
    assert!(!islands.should_route_keyboard_to_runtime());
    if islands.should_route_keyboard_to_runtime() {
        app.handle_keyboard(Key::Backspace, KeyModifiers::default());
    }
    assert_eq!(shortcut_hits.get(), 0);

    // UTF-8 KeyPress editing updates Signal without echoing back on next sync.
    backend.simulate_key_press(100, X11KeyInput::Text("中文!".into()));
    backend.simulate_key_press(100, X11KeyInput::Backspace);
    let updates = islands.process_host_events();
    assert_eq!(updates.last().unwrap().1, "X11中文");
    text.set(updates.last().unwrap().1.clone());
    app.flush_external_updates();
    state.borrow_mut().ops.clear();
    islands.sync(&collect_islands(&app, &text));
    assert!(state.borrow().ops.is_empty());

    // Clicking GPU Clear button returns X11 focus to parent and resumes Runtime keyboard routing.
    let tree = app.runtime().widget_tree().unwrap();
    let clear_id = tree.get(tree.root_id()).unwrap().children()[2];
    let clear_rect = app.layout().geometry(clear_id).unwrap().rect;
    islands.on_gpu_pointer_down(Some(clear_id));
    assert!(islands.should_route_keyboard_to_runtime());
    assert_eq!(state.borrow().parent_focus_calls, 1);
    assert!(app.handle_physical_click(
        f64::from(clear_rect.x + 10.0),
        f64::from(clear_rect.y + 10.0),
        PointerButton::Left,
    ));
    assert_eq!(clear_clicks.get(), 1);
    assert!(
        app.handle_keyboard(Key::Backspace, KeyModifiers::default()) || shortcut_hits.get() == 1
    );
    assert_eq!(shortcut_hits.get(), 1);

    // Normal Drop leaves zero orphan windows.
    state.borrow_mut().ops.clear();
    drop(islands);
    assert!(state.borrow().windows.is_empty());
    assert!(state.borrow().ops.contains(&FakeX11Op::DestroyWindow(100)));

    // DestroyNotify / ParentDestroyed path issues zero duplicate destroys.
    let backend2 = FakeX11Backend::new();
    let state2 = backend2.state();
    {
        let mut islands2 = NativeIslandManager::new(X11HostCore::new(backend2.clone(), 1.0));
        islands2.sync(&collect_islands(&app, &text));
        state2.borrow_mut().ops.clear();
        backend2.simulate_parent_destroyed();
    }
    assert!(state2.borrow().windows.is_empty());
    assert!(state2.borrow().ops.is_empty());
}

#[test]
fn linux_wayland_strict_error_and_fallback_e2e_never_focuses() {
    let wayland_handle = RawWindowHandle::Wayland(WaylandWindowHandle::new(NonNull::dangling()));
    assert_eq!(
        detect_display_server(wayland_handle),
        Ok(LinuxDisplayServer::Wayland)
    );
    assert!(matches!(
        extract_x11_parent_window(wayland_handle),
        Err(NativeIslandError::UnsupportedOnWayland { .. })
    ));

    let (mut app, text, shortcut_hits, _) = build_demo_app("Wayland");
    let mut islands = NativeIslandManager::new(WaylandFallbackHost::new());
    assert_eq!(
        islands.capability(),
        NativeIslandCapability::unsupported(
            NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed
        )
    );

    islands.update_viewport(app.logical_size(), 2.0);
    islands.sync(&collect_islands(&app, &text));
    assert!(islands.process_host_events().is_empty());
    assert!(islands.should_route_keyboard_to_runtime());

    // Keyboard input remains unconditionally routed to GPU/Runtime controls on Wayland.
    assert!(
        app.handle_keyboard(Key::Backspace, KeyModifiers::default()) || shortcut_hits.get() == 1
    );
    assert_eq!(shortcut_hits.get(), 1);
    islands.on_gpu_pointer_down(None);
    islands.destroy_all();
    assert!(islands.should_route_keyboard_to_runtime());
}
