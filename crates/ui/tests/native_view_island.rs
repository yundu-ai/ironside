use std::cell::Cell;
use std::ptr::NonNull;
use std::rc::Rc;

use ironside_platform::native_island::linux::{
    FakeX11Backend, FakeX11Op, LinuxDisplayServer, WaylandFallbackHost, X11HostCore, X11KeyInput,
    detect_display_server, extract_x11_parent_window,
};
use ironside_platform::native_island::macos::{
    FakeMacOsBackend, MacOsHostCore, logical_to_cocoa_rect,
};
use ironside_platform::native_island::windows::{
    FakeWin32Backend, FakeWin32Op, Win32HostCore, logical_to_win32_rect,
};
use ironside_platform::{
    NativeCustomViewState, NativeIslandCapability, NativeIslandError,
    NativeIslandUnsupportedReason, NativeViewHost, NativeViewKind,
};
use ironside_ui::{
    BuildContext, Color, Component, DesktopApp, Event, EventPropagation, FlexLayout, Insets, Key,
    KeyModifiers, LayoutMode, MockNativeViewHost, NativeHostCall, NativeIslandManager,
    NativeTextInputState, PointerButton, PointerEventKind, Rect, Signal, Size, Style, WidgetId,
    WidgetKind, WidgetNode, signal,
};
use winit::raw_window_handle::{RawWindowHandle, WaylandWindowHandle};

struct HybridIslandDemo {
    text: Signal<String>,
    show_input: Signal<bool>,
    hits: Rc<Cell<usize>>,
    clicks: Rc<Cell<usize>>,
}

impl Component for HybridIslandDemo {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let hits = Rc::clone(&self.hits);
        ctx.on_event(move |event| {
            if let Event::Keyboard(kb) = event
                && kb.key == Key::Backspace
            {
                hits.set(hits.get() + 1);
                return EventPropagation::Stop;
            }
            EventPropagation::Continue
        });
        let island = if self.show_input.get() {
            WidgetNode::placeholder("native-input").with_style(Style {
                height: Some(36.0),
                ..Style::empty()
            })
        } else {
            WidgetNode::Empty
        };
        let layout = LayoutMode::Flex(FlexLayout {
            cross_align: ironside_ui::FlexAlign::Stretch,
            gap: 12.0,
            ..FlexLayout::column()
        });
        WidgetNode::container(vec![
            WidgetNode::text(format!("GPU 预览: {}", self.text.get())),
            island,
            WidgetNode::component(ClearGpuButton {
                text: self.text,
                clicks: Rc::clone(&self.clicks),
            }),
        ])
        .with_style(Style {
            layout: Some(layout),
            padding: Some(Insets::all(16.0)),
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
        let (text, clicks) = (self.text, Rc::clone(&self.clicks));
        ctx.on_event(move |event| {
            if matches!(event, Event::Pointer(p) if p.kind == PointerEventKind::Up) {
                clicks.set(clicks.get() + 1);
                text.set(String::new());
                return EventPropagation::Stop;
            }
            EventPropagation::Continue
        });
        WidgetNode::text("清空输入框").with_style(Style {
            height: Some(32.0),
            color: Some(Color::white()),
            ..Style::empty()
        })
    }
}

struct Harness {
    app: DesktopApp,
    text: Signal<String>,
    show_input: Signal<bool>,
    hits: Rc<Cell<usize>>,
    clicks: Rc<Cell<usize>>,
}

impl Harness {
    fn new(initial: &str) -> Self {
        let (text, show_input) = (signal(initial.to_string()), signal(true));
        let (hits, clicks) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let mut app = DesktopApp::new(
            HybridIslandDemo {
                text,
                show_input,
                hits: Rc::clone(&hits),
                clicks: Rc::clone(&clicks),
            },
            Size::new(400.0, 300.0),
            1.0,
        );
        app.focus_next();
        Self {
            app,
            text,
            show_input,
            hits,
            clicks,
        }
    }

    fn islands(&self) -> Vec<NativeTextInputState> {
        let Some(tree) = self.app.runtime().widget_tree() else {
            return Vec::new();
        };
        let (mut out, mut stack) = (Vec::new(), vec![tree.root_id()]);
        while let Some(id) = stack.pop() {
            let Some(w) = tree.get(id) else { continue };
            if let WidgetKind::Placeholder { key } = w.kind()
                && key == "native-input"
                && let Some(geom) = self.app.layout().geometry(id)
            {
                out.push(NativeTextInputState::new(
                    id,
                    geom.rect,
                    self.text.get(),
                    "输入",
                ));
            }
            stack.extend(w.children().iter().rev().copied());
        }
        out
    }

    fn click_clear<H: NativeViewHost>(&mut self, islands: &mut NativeIslandManager<H>) {
        let tree = self.app.runtime().widget_tree().unwrap();
        let clear_id = tree.get(tree.root_id()).unwrap().children()[2];
        let r = self.app.layout().geometry(clear_id).unwrap().rect;
        islands.on_gpu_pointer_down(Some(clear_id));
        assert!(islands.should_route_keyboard_to_runtime());
        let (x, y) = (f64::from(r.x + 10.0), f64::from(r.y + 10.0));
        assert!(self.app.handle_physical_click(x, y, PointerButton::Left));
    }

    fn assert_backspace(&mut self) {
        let before = self.hits.get();
        let handled = self
            .app
            .handle_keyboard(Key::Backspace, KeyModifiers::default());
        assert!(handled || self.hits.get() > before);
        assert_eq!(self.hits.get(), before + 1);
    }
}

fn custom(id: u64, view_type: &str, frame: Rect<f32>) -> NativeCustomViewState {
    let kind = NativeViewKind::Custom {
        view_type: view_type.into(),
    };
    NativeCustomViewState::new(WidgetId::new(id), kind, frame)
}

fn sync_one<H: NativeViewHost>(
    islands: &mut NativeIslandManager<H>,
    view: &NativeCustomViewState,
    modal: bool,
    rects: &[Rect<f32>],
) -> Result<(), NativeIslandError> {
    islands.sync_custom_views(std::slice::from_ref(view), modal, rects)
}

#[test]
fn native_view_island_lifecycle_sync_loop_free_binding_and_focus_exclusivity() {
    let mut h = Harness::new("初始文本");
    let mut islands = NativeIslandManager::new(MockNativeViewHost::new());
    let desired = h.islands();
    let (id, frame) = (desired[0].id, desired[0].frame);

    islands.sync(&desired);
    let create = [NativeHostCall::Create {
        id,
        frame,
        value: "初始文本".into(),
        placeholder: "输入".into(),
    }];
    assert_eq!(
        (islands.live_count(), islands.host().calls()),
        (1, &create[..])
    );
    islands.host_mut().clear_calls();

    h.app.handle_resize(600, 300, 1.0);
    let resized = h.islands();
    assert!(resized[0].frame.width > frame.width);
    islands.sync(&resized);
    let moved = [NativeHostCall::UpdateFrame {
        id,
        frame: resized[0].frame,
    }];
    assert_eq!(islands.host().calls(), &moved);
    islands.host_mut().clear_calls();

    islands.on_native_focus(id);
    assert!(!islands.should_route_keyboard_to_runtime() && h.hits.get() == 0);
    if let Some(updated) = islands.on_native_text_changed(id, "你好 Ironside".into()) {
        h.text.set(updated);
    }
    h.app.handle_resize(600, 300, 1.0);
    islands.sync(&h.islands());
    assert!(islands.host().calls().is_empty());

    h.click_clear(&mut islands);
    assert_eq!((h.clicks.get(), h.text.get().as_str()), (1, ""));
    islands.sync(&h.islands());
    let cleared = [
        NativeHostCall::Blur { id },
        NativeHostCall::UpdateText {
            id,
            value: String::new(),
        },
    ];
    assert_eq!(islands.host().calls(), &cleared);
    islands.host_mut().clear_calls();
    h.assert_backspace();

    islands.on_native_focus(id);
    h.show_input.set(false);
    h.app.handle_resize(600, 300, 1.0);
    islands.sync(&h.islands());
    assert_eq!(islands.live_count(), 0);
    assert!(islands.should_route_keyboard_to_runtime());
    assert_eq!(islands.host().calls(), &[NativeHostCall::Destroy { id }]);
    assert!(islands.on_native_text_changed(id, "stale".into()).is_none());
}

#[test]
fn macos_host_core_e2e_delegate_events_custom_nsview_and_overlay_hide() {
    let mut h = Harness::new("初始macOS");
    let backend = FakeMacOsBackend::new();
    let state = backend.state();
    let mut core = MacOsHostCore::new(backend.clone(), h.app.logical_size().height);
    let wakes = Rc::new(Cell::new(0usize));
    let wcb = Rc::clone(&wakes);
    core.set_wake_callback(move || wcb.set(wcb.get() + 1));

    let mut islands = NativeIslandManager::new(core);
    assert_eq!(islands.capability(), NativeIslandCapability::full_native());
    assert!(islands.capability().custom_views);

    islands.sync(&h.islands());
    assert_eq!((state.borrow().suppressed_echo_count, wakes.get()), (1, 0));

    backend.simulate_delegate_begin_editing(1);
    backend.simulate_delegate_text_change(1, "原生委托🦀");
    assert_eq!(wakes.get(), 2);
    let updates = islands.process_host_events();
    assert_eq!(updates.len(), 1);
    assert!(!islands.should_route_keyboard_to_runtime() && h.hits.get() == 0);
    h.text.set(updates[0].1.clone());
    h.app.flush_external_updates();
    state.borrow_mut().ops.clear();
    islands.sync(&h.islands());
    assert!(state.borrow().ops.is_empty());

    let cframe = Rect::new(20.0, 40.0, 180.0, 90.0);
    let cv = custom(900, "metal-surface", cframe);
    sync_one(&mut islands, &cv, false, &[]).unwrap();
    let ch = islands.host().custom_view_handle(cv.id).unwrap();
    let r300 = logical_to_cocoa_rect(cframe, 300.0);
    assert_eq!(state.borrow().custom_views[&ch].rect, r300);
    islands.update_viewport(Size::new(400.0, 500.0), 2.0);
    let r500 = logical_to_cocoa_rect(cframe, 500.0);
    assert_eq!(state.borrow().custom_views[&ch].rect, r500);

    backend.simulate_custom_focus(ch);
    let _ = islands.process_host_events();
    assert_eq!(islands.native_focused(), Some(cv.id));
    sync_one(&mut islands, &cv, true, &[]).unwrap();
    assert!(islands.native_focused().is_none() && !state.borrow().custom_views[&ch].visible);
    sync_one(&mut islands, &cv, false, &[]).unwrap();
    assert!(state.borrow().custom_views[&ch].visible);
    drop(islands);
    assert!(state.borrow().fields.is_empty() && state.borrow().custom_views.is_empty());
}

#[test]
fn win32_host_core_e2e_hidpi_utf16_custom_container_focus_and_dual_teardown() {
    let mut h = Harness::new("初始Win32");
    let backend = FakeWin32Backend::new();
    let state = backend.state();
    let mut islands = NativeIslandManager::new(Win32HostCore::new(backend.clone(), 1.0).unwrap());

    assert_eq!(islands.capability(), NativeIslandCapability::full_native());
    assert!(islands.capability().custom_views && state.borrow().clip_children_enabled);
    assert_eq!(state.borrow().subclass_install_count, 1);

    let desired = h.islands();
    let frame = desired[0].frame;
    islands.sync(&desired);
    assert_eq!(state.borrow().suppressed_echo_count, 1);

    let cframe = Rect::new(16.0, 96.0, 140.0, 70.0);
    let cv = custom(901, "win32-dcomp", cframe);
    sync_one(&mut islands, &cv, false, &[]).unwrap();
    let ch = islands.host().custom_view_handle(cv.id).unwrap();

    islands.update_viewport(h.app.logical_size(), 1.5);
    let (e15, c15) = (
        logical_to_win32_rect(frame, 1.5),
        logical_to_win32_rect(cframe, 1.5),
    );
    assert_eq!(state.borrow().edits[&1].rect, e15);
    assert_eq!(state.borrow().custom_views[&ch].rect, c15);
    islands.update_viewport(h.app.logical_size(), 2.0);
    let e20 = logical_to_win32_rect(frame, 2.0);
    assert_eq!(state.borrow().edits[&1].rect, e20);

    sync_one(&mut islands, &cv, true, &[]).unwrap();
    assert!(!state.borrow().custom_views[&ch].visible);
    sync_one(&mut islands, &cv, false, &[]).unwrap();
    assert!(state.borrow().custom_views[&ch].visible);

    backend.simulate_focus(1);
    assert!(islands.process_host_events().is_empty());
    assert!(!islands.should_route_keyboard_to_runtime());
    backend.simulate_user_text(1, "微软拼音🦀Win32");
    let updates = islands.process_host_events();
    h.text.set(updates[0].1.clone());
    h.app.flush_external_updates();
    state.borrow_mut().ops.clear();
    islands.sync(&h.islands());
    let has_echo = state
        .borrow()
        .ops
        .iter()
        .any(|op| matches!(op, FakeWin32Op::SetText(_)));
    assert!(!has_echo);

    h.click_clear(&mut islands);
    assert_eq!((state.borrow().parent_focus_calls, h.clicks.get()), (1, 1));
    islands.sync(&h.islands());
    assert_eq!(state.borrow().suppressed_echo_count, 2);
    h.assert_backspace();

    backend.simulate_focus(1);
    let _ = islands.process_host_events();
    state.borrow_mut().ops.clear();
    drop(islands);
    {
        let s = state.borrow();
        assert!(s.edits.is_empty() && s.custom_views.is_empty() && !s.subclass_installed);
        assert_eq!(s.ref_data_reclaimed, 1);
        let expected = vec![
            FakeWin32Op::FocusParent,
            FakeWin32Op::DestroyEdit(1),
            FakeWin32Op::DestroyEdit(ch),
            FakeWin32Op::RemoveSubclass,
            FakeWin32Op::ReclaimRefData,
        ];
        assert_eq!(s.ops, expected);
    }

    let backend2 = FakeWin32Backend::new();
    let state2 = backend2.state();
    {
        let mut islands2 =
            NativeIslandManager::new(Win32HostCore::new(backend2.clone(), 1.0).unwrap());
        islands2.sync(&h.islands());
        sync_one(&mut islands2, &cv, false, &[]).unwrap();
        state2.borrow_mut().ops.clear();
        backend2.simulate_parent_ncdestroy();
    }
    let s2 = state2.borrow();
    assert!(!s2.parent_alive && s2.edits.is_empty() && s2.custom_views.is_empty());
    let tear = vec![FakeWin32Op::RemoveSubclass, FakeWin32Op::ReclaimRefData];
    assert_eq!(s2.ops, tear);
}

#[test]
fn linux_x11_host_core_e2e_clamp_utf8_custom_window_focus_and_dual_teardown() {
    let mut h = Harness::new("X11");
    let backend = FakeX11Backend::new();
    let state = backend.state();
    let mut islands = NativeIslandManager::new(X11HostCore::new(backend.clone(), 1.0));

    let x11_cap = NativeIslandCapability::x11_child_window();
    assert_eq!(islands.capability(), x11_cap);
    assert!(!x11_cap.native_ime && x11_cap.custom_views);

    let mut zero = h.islands();
    (zero[0].frame.width, zero[0].frame.height) = (0.0, 0.0);
    islands.sync(&zero);
    let r100 = state.borrow().windows[&100].rect;
    assert_eq!((r100.2, r100.3), (1, 1));

    let cv0 = custom(902, "xembed-surface", Rect::new(10.0, 90.0, 0.0, 0.0));
    sync_one(&mut islands, &cv0, false, &[]).unwrap();
    let cwin = islands.host().custom_view_window(cv0.id).unwrap();
    assert_eq!(state.borrow().windows[&cwin].rect, (10, 90, 1, 1));

    islands.sync(&h.islands());
    islands.update_viewport(h.app.logical_size(), 2.0);
    assert!(state.borrow().windows[&100].rect.2 > 100);

    let cv = custom(902, "xembed-surface", Rect::new(10.0, 90.0, 100.0, 50.0));
    let ov = [Rect::new(20.0, 100.0, 40.0, 30.0)];
    sync_one(&mut islands, &cv, false, &ov).unwrap();
    assert!(!state.borrow().windows[&cwin].visible);
    sync_one(&mut islands, &cv, false, &[]).unwrap();
    assert!(state.borrow().windows[&cwin].visible);

    backend.simulate_button_press(100);
    assert!(islands.process_host_events().is_empty());
    assert!(!islands.should_route_keyboard_to_runtime());
    backend.simulate_key_press(100, X11KeyInput::Text("中文!".into()));
    backend.simulate_key_press(100, X11KeyInput::Backspace);
    let updates = islands.process_host_events();
    assert_eq!(updates.last().unwrap().1, "X11中文");
    h.text.set(updates.last().unwrap().1.clone());
    h.app.flush_external_updates();
    state.borrow_mut().ops.clear();
    islands.sync(&h.islands());
    assert!(state.borrow().ops.is_empty());

    h.click_clear(&mut islands);
    assert_eq!((state.borrow().parent_focus_calls, h.clicks.get()), (1, 1));
    h.assert_backspace();

    state.borrow_mut().ops.clear();
    drop(islands);
    assert!(state.borrow().windows.is_empty());
    assert!(state.borrow().ops.contains(&FakeX11Op::DestroyWindow(100)));
    assert!(state.borrow().ops.contains(&FakeX11Op::DestroyWindow(cwin)));

    let backend2 = FakeX11Backend::new();
    let state2 = backend2.state();
    {
        let mut islands2 = NativeIslandManager::new(X11HostCore::new(backend2.clone(), 1.0));
        islands2.sync(&h.islands());
        sync_one(&mut islands2, &cv, false, &[]).unwrap();
        state2.borrow_mut().ops.clear();
        backend2.simulate_parent_destroyed();
    }
    assert!(state2.borrow().windows.is_empty() && state2.borrow().ops.is_empty());
}

#[test]
fn linux_wayland_strict_error_and_fallback_e2e_never_focuses() {
    let wl = RawWindowHandle::Wayland(WaylandWindowHandle::new(NonNull::dangling()));
    assert_eq!(detect_display_server(wl), Ok(LinuxDisplayServer::Wayland));
    let x11_err = extract_x11_parent_window(wl);
    assert!(matches!(
        x11_err,
        Err(NativeIslandError::UnsupportedOnWayland { .. })
    ));

    let mut h = Harness::new("Wayland");
    let mut islands = NativeIslandManager::new(WaylandFallbackHost::new());
    let expected = NativeIslandCapability::unsupported(
        NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed,
    );
    assert_eq!(islands.capability(), expected);
    assert!(!islands.capability().custom_views);

    islands.update_viewport(h.app.logical_size(), 2.0);
    islands.sync(&h.islands());
    let cv = custom(903, "wayland-test", Rect::new(0.0, 0.0, 120.0, 80.0));
    let err = sync_one(&mut islands, &cv, false, &[]);
    assert!(matches!(
        err,
        Err(NativeIslandError::UnsupportedOnWayland { .. })
    ));
    assert_eq!(islands.live_custom_count(), 0);
    assert!(islands.process_host_events().is_empty() && islands.should_route_keyboard_to_runtime());
    h.assert_backspace();
    islands.on_gpu_pointer_down(None);
    islands.destroy_all();
    assert!(islands.should_route_keyboard_to_runtime());
}
