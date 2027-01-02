//! Cross-platform GPU + Native View Island hybrid rendering example (macOS / Windows / Linux).
//!
//! Run: `cargo run -p ironside-ui --example native-island`

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use ironside_platform::{
    DesktopNativeViewHost, NativeIslandCapability, NativeIslandManager, NativeTextInputState,
    map_winit_modifiers,
};
use ironside_ui::desktop_host::map_winit_key_event;
use ironside_ui::{
    BuildContext, Color, Component, DesktopApp, Event, EventPropagation, GpuRenderer, Key,
    KeyModifiers, PointerButton, Signal, Size, TextEditor, WidgetKind, WidgetNode, rsx, signal,
};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IslandWakeEvent {
    NativeHostUpdated,
}

struct HybridIslandApp {
    text: Signal<String>,
    shortcut_hits: Signal<usize>,
    capability: NativeIslandCapability,
    fallback_editor: Rc<RefCell<TextEditor>>,
}

impl Component for HybridIslandApp {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let shortcut_hits = self.shortcut_hits;
        ctx.on_event(move |event| {
            if let Event::Keyboard(kb) = event {
                if kb.key == Key::Backspace {
                    shortcut_hits.set(shortcut_hits.get() + 1);
                    return EventPropagation::Stop;
                }
            }
            EventPropagation::Continue
        });

        let cap_summary = format!(
            "能力: supported={}, always_on_top={}, native_ime={}, reason={:?}",
            self.capability.supported,
            self.capability.z_order_always_on_top,
            self.capability.native_ime,
            self.capability.unsupported_reason
        );

        let input_slot = if self.capability.supported {
            rsx! {
                <Placeholder
                    label="native-input"
                    h={36}
                    border={(1, Color::rgb(96, 210, 255))}
                />
            }
        } else {
            rsx! {
                <FallbackGpuInput
                    text={self.text}
                    editor={Rc::clone(&self.fallback_editor)}
                />
            }
        };

        rsx! {
            <Col items-stretch gap={10} p={20} bg={Color::rgb(18, 22, 30)}>
                <Text color={Color::rgb(96, 210, 255)} font-size={18}>
                    "Ironside Native View Island (macOS / Windows / Linux)"
                </Text>
                <Text color={Color::rgb(170, 190, 215)} font-size={13}>
                    {cap_summary}
                </Text>
                <Text color={Color::white()} font-size={16}>
                    "GPU 实时同步预览: " {self.text.get()}
                </Text>
                <Text color={Color::rgb(255, 210, 120)} font-size={13}>
                    "GPU Backspace 快捷键计数: "
                    {self.shortcut_hits.get()}
                    " (原生输入框聚焦时应保持不变)"
                </Text>
                {(!self.capability.supported).then(|| rsx! {
                    <Text color={Color::rgb(255, 165, 90)} font-size={13}>
                        "当前会话不支持原生子窗口嵌入（如 Wayland），已自动降级至 GPU 自绘输入框。"
                    </Text>
                })}
                {input_slot}
                <ClearButton
                    text={self.text}
                    editor={Rc::clone(&self.fallback_editor)}
                />
            </Col>
        }
    }
}

struct FallbackGpuInput {
    text: Signal<String>,
    editor: Rc<RefCell<TextEditor>>,
}

impl Component for FallbackGpuInput {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let text_sig = self.text;
        let editor = Rc::clone(&self.editor);
        ctx.on_event(move |event| match event {
            Event::Keyboard(kb) => {
                let mut ed = editor.borrow_mut();
                if ed.text != text_sig.get() {
                    ed.text = text_sig.get();
                    ed.cursor_position = ed.text.len();
                    ed.selection_start = ed.cursor_position;
                    ed.selection_end = ed.cursor_position;
                }
                match &kb.key {
                    Key::Character(ch) => {
                        ed.insert(ch);
                        text_sig.set(ed.text.clone());
                        EventPropagation::Stop
                    }
                    Key::Backspace => {
                        if let Some((prev, _)) = ed.text.char_indices().next_back() {
                            ed.text.truncate(prev);
                            ed.cursor_position = ed.text.len();
                            ed.selection_start = ed.cursor_position;
                            ed.selection_end = ed.cursor_position;
                            text_sig.set(ed.text.clone());
                        }
                        EventPropagation::Stop
                    }
                    _ => EventPropagation::Continue,
                }
            }
            _ => EventPropagation::Continue,
        });

        let current = self.text.get();
        let shown = if current.is_empty() {
            "[GPU 回退输入框：点击后直接键入...]".to_string()
        } else {
            format!("{current}|")
        };
        rsx! {
            <Text
                h={36}
                p={8}
                bg={Color::rgb(30, 38, 52)}
                color={Color::white()}
                border={(1, Color::rgb(255, 165, 90))}
                rounded={4}
            >
                {shown}
            </Text>
        }
    }
}

struct ClearButton {
    text: Signal<String>,
    editor: Rc<RefCell<TextEditor>>,
}

impl Component for ClearButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let text = self.text;
        let editor = Rc::clone(&self.editor);
        ctx.on_event(move |ev| {
            if matches!(ev, Event::Pointer(_)) {
                let mut ed = editor.borrow_mut();
                ed.text.clear();
                ed.cursor_position = 0;
                ed.selection_start = 0;
                ed.selection_end = 0;
                text.set(String::new());
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        rsx! {
            <Text
                h={34}
                p={8}
                bg={Color::rgb(190, 60, 60)}
                color={Color::white()}
                rounded={6}
            >
                "[点击清空输入框并归还焦点至 GPU]"
            </Text>
        }
    }
}

struct Runner {
    text: Signal<String>,
    shortcut_hits: Signal<usize>,
    fallback_editor: Rc<RefCell<TextEditor>>,
    proxy: EventLoopProxy<IslandWakeEvent>,
    // Field declaration order governs Drop order: native child views drop before GPU surface and parent window.
    islands: Option<NativeIslandManager<DesktopNativeViewHost>>,
    gpu: Option<GpuRenderer>,
    app: Option<DesktopApp>,
    window: Option<Arc<Window>>,
    cursor: (f64, f64),
    modifiers: KeyModifiers,
}

impl Runner {
    fn sync_islands(&mut self) {
        let (Some(app), Some(islands)) = (self.app.as_ref(), self.islands.as_mut()) else {
            return;
        };
        if !islands.capability().supported {
            return;
        }
        let Some(tree) = app.runtime().widget_tree() else {
            return;
        };
        let mut desired = Vec::new();
        let mut stack = vec![tree.root_id()];
        while let Some(id) = stack.pop() {
            if let Some(w) = tree.get(id) {
                if let WidgetKind::Placeholder { key } = w.kind() {
                    if key == "native-input" {
                        if let Some(geom) = app.layout().geometry(id) {
                            desired.push(NativeTextInputState {
                                id,
                                frame: geom.rect,
                                value: self.text.get(),
                                placeholder: "在此输入文本...".to_string(),
                                visible: true,
                            });
                        }
                    }
                }
                for &child in w.children().iter().rev() {
                    stack.push(child);
                }
            }
        }
        app.sync_native_islands(islands, &desired);
    }

    fn apply_resize(&mut self, physical_width: u32, physical_height: u32, scale: f32) {
        let logical = if let (Some(app), Some(gpu)) = (self.app.as_mut(), self.gpu.as_mut()) {
            app.handle_resize(physical_width, physical_height, scale);
            gpu.resize(app.logical_size(), scale);
            Some(app.logical_size())
        } else {
            None
        };
        if let Some(logical_size) = logical {
            if let Some(islands) = self.islands.as_mut() {
                islands.update_viewport(logical_size, scale);
            }
            self.sync_islands();
            if let Some(window) = self.window.as_ref() {
                window.request_redraw();
            }
        }
    }
}

impl ApplicationHandler<IslandWakeEvent> for Runner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Ironside Native View Island (Cross-Platform)")
            .with_inner_size(LogicalSize::new(680.0, 380.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let scale = window.scale_factor() as f32;
        let phys = window.inner_size();
        let safe_scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let logical = Size::new(
            phys.width as f32 / safe_scale,
            phys.height as f32 / safe_scale,
        );

        let gpu = GpuRenderer::new_with_surface(Arc::clone(&window), logical, safe_scale)
            .expect("create GPU surface");
        let (mut host, capability) = DesktopNativeViewHost::attach_or_fallback(
            window.as_ref(),
            window.as_ref(),
            logical,
            safe_scale,
        );
        let proxy = self.proxy.clone();
        host.set_wake_callback(move || {
            let _ = proxy.send_event(IslandWakeEvent::NativeHostUpdated);
        });

        let mut app = DesktopApp::new(
            HybridIslandApp {
                text: self.text,
                shortcut_hits: self.shortcut_hits,
                capability,
                fallback_editor: Rc::clone(&self.fallback_editor),
            },
            logical,
            safe_scale,
        );
        app.focus_next();

        self.islands = Some(NativeIslandManager::new(host));
        self.gpu = Some(gpu);
        self.app = Some(app);
        self.window = Some(window);
        self.sync_islands();
        if let Some(win) = self.window.as_ref() {
            win.request_redraw();
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: IslandWakeEvent) {
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                // Explicitly destroy all native child views before tearing down the parent window.
                self.islands = None;
                event_loop.exit();
            }
            WindowEvent::ModifiersChanged(mods) => {
                let mapped = map_winit_modifiers(mods.state());
                self.modifiers = KeyModifiers {
                    shift: mapped.shift,
                    ctrl: mapped.ctrl,
                    alt: mapped.alt,
                    meta: mapped.meta,
                };
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x, position.y);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let changed = if let (Some(app), Some(islands)) =
                    (self.app.as_mut(), self.islands.as_mut())
                {
                    islands.on_gpu_pointer_down(None);
                    app.handle_physical_click(self.cursor.0, self.cursor.1, PointerButton::Left)
                } else {
                    false
                };
                if changed {
                    self.sync_islands();
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let route_to_runtime = self
                    .islands
                    .as_ref()
                    .map(NativeIslandManager::should_route_keyboard_to_runtime)
                    .unwrap_or(true);
                if route_to_runtime {
                    if let (Some(key), Some(app), Some(window)) = (
                        map_winit_key_event(&event),
                        self.app.as_mut(),
                        self.window.as_ref(),
                    ) {
                        if app.handle_keyboard(key, self.modifiers) {
                            window.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::Resized(new_size) => {
                if let Some(scale) = self.window.as_ref().map(|w| w.scale_factor() as f32) {
                    self.apply_resize(new_size.width, new_size.height, scale);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(phys) = self.window.as_ref().map(|w| w.inner_size()) {
                    self.apply_resize(phys.width, phys.height, scale_factor as f32);
                }
            }
            WindowEvent::RedrawRequested => {
                let mut text_updated = false;
                if let Some(islands) = self.islands.as_mut() {
                    for (_id, value) in islands.process_host_events() {
                        self.text.set(value);
                        text_updated = true;
                    }
                }
                if text_updated {
                    if let Some(app) = self.app.as_mut() {
                        let _ = app.flush_external_updates();
                        app.request_redraw();
                    }
                    self.sync_islands();
                }
                if let (Some(app), Some(gpu)) = (self.app.as_mut(), self.gpu.as_mut()) {
                    if let Some(scene) = app.take_scene_if_needed() {
                        let _ = gpu.render_to_surface(&scene);
                    }
                }
            }
            _ => {}
        }
    }
}

fn main() -> Result<(), ironside_ui::Error> {
    let event_loop = EventLoop::<IslandWakeEvent>::with_user_event()
        .build()
        .map_err(|e| ironside_ui::Error::PlatformError(format!("event loop error: {e}")))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();

    let initial = "Hello Ironside".to_string();
    let mut editor = TextEditor::new();
    editor.insert(&initial);

    let mut runner = Runner {
        text: signal(initial),
        shortcut_hits: signal(0),
        fallback_editor: Rc::new(RefCell::new(editor)),
        proxy,
        islands: None,
        gpu: None,
        app: None,
        window: None,
        cursor: (0.0, 0.0),
        modifiers: KeyModifiers::default(),
    };

    event_loop
        .run_app(&mut runner)
        .map_err(|e| ironside_ui::Error::PlatformError(format!("run error: {e}")))
}
