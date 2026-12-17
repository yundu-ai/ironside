//! macOS GPU + native `NSView` / `NSTextField` hybrid rendering example.
//!
//! Run: `cargo run -p ironside-ui --example native-island-macos --locked`

#[cfg(target_os = "macos")]
fn main() -> Result<(), ironside_ui::Error> {
    use std::sync::Arc;

    use ironside_platform::native_island::macos::MacOsNativeViewHost;
    use ironside_ui::{
        Border, BorderStyle, BuildContext, Color, Component, DesktopApp, Event, EventPropagation,
        FlexLayout, GpuRenderer, Insets, LayoutMode, NativeIslandManager, NativeTextInputState,
        PointerButton, Signal, Size, Style, WidgetKind, WidgetNode, signal,
    };
    use winit::application::ApplicationHandler;
    use winit::dpi::LogicalSize;
    use winit::event::{ElementState, MouseButton, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::{Window, WindowId};

    struct MacHybridApp {
        text: Signal<String>,
    }

    impl Component for MacHybridApp {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::text("Ironside POC-4: macOS GPU + 原生 NSTextField 混排").with_style(
                    Style {
                        color: Some(Color::rgb(96, 210, 255)),
                        font_size: Some(18.0),
                        ..Style::empty()
                    },
                ),
                WidgetNode::text(format!("GPU 实时同步预览: {}", self.text.get())).with_style(
                    Style {
                        color: Some(Color::white()),
                        font_size: Some(16.0),
                        ..Style::empty()
                    },
                ),
                WidgetNode::placeholder("native-input").with_style(Style {
                    height: Some(36.0),
                    border: Some(Border {
                        width: 1.0,
                        color: Color::rgb(96, 210, 255),
                        style: BorderStyle::Solid,
                    }),
                    ..Style::empty()
                }),
                WidgetNode::component(ClearBtn {
                    text: self.text.clone(),
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    cross_align: ironside_ui::FlexAlign::Stretch,
                    gap: 12.0,
                    ..FlexLayout::column()
                })),
                padding: Some(Insets::all(20.0)),
                background_color: Some(Color::rgb(18, 22, 30)),
                ..Style::empty()
            })
        }
    }

    struct ClearBtn {
        text: Signal<String>,
    }

    impl Component for ClearBtn {
        fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
            ctx.set_focusable(true);
            let text = self.text.clone();
            ctx.on_event(move |ev| {
                if matches!(ev, Event::Pointer(_)) {
                    text.set(String::new());
                    EventPropagation::Stop
                } else {
                    EventPropagation::Continue
                }
            });
            WidgetNode::text("[点击清空原生输入框]").with_style(Style {
                height: Some(32.0),
                padding: Some(Insets::all(6.0)),
                background_color: Some(Color::rgb(190, 60, 60)),
                color: Some(Color::white()),
                corner_radius: Some(6.0),
                ..Style::empty()
            })
        }
    }

    struct Runner {
        text: Signal<String>,
        // Drop native subviews before the GPU surface and parent window.
        islands: Option<NativeIslandManager<MacOsNativeViewHost>>,
        gpu: Option<GpuRenderer>,
        app: Option<DesktopApp>,
        window: Option<Arc<Window>>,
        cursor: (f64, f64),
    }

    impl Runner {
        fn sync_islands(&mut self) {
            let (Some(app), Some(islands)) = (self.app.as_ref(), self.islands.as_mut()) else {
                return;
            };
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
                                    placeholder: "在此输入中文/英文...".to_string(),
                                    visible: true,
                                });
                            }
                        }
                    }
                    for &c in w.children().iter().rev() {
                        stack.push(c);
                    }
                }
            }
            app.sync_native_islands(islands, &desired);
        }
    }

    impl ApplicationHandler for Runner {
        #[allow(unsafe_code)]
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            let attrs = Window::default_attributes()
                .with_title("Ironside POC-4 Native Island (macOS)")
                .with_inner_size(LogicalSize::new(640.0, 360.0));
            let window = Arc::new(event_loop.create_window(attrs).expect("window"));
            let scale = window.scale_factor() as f32;
            let phys = window.inner_size();
            let logical = Size::new(phys.width as f32 / scale, phys.height as f32 / scale);

            let gpu = GpuRenderer::new_with_surface(Arc::clone(&window), logical, scale)
                .expect("gpu surface");
            let app = DesktopApp::new(
                MacHybridApp {
                    text: self.text.clone(),
                },
                logical,
                scale,
            );

            if let Ok(handle) = window.window_handle() {
                if let RawWindowHandle::AppKit(appkit) = handle.as_raw() {
                    let host = unsafe {
                        MacOsNativeViewHost::new(appkit.ns_view.as_ptr(), logical.height)
                    };
                    self.islands = Some(NativeIslandManager::new(host));
                }
            }
            self.gpu = Some(gpu);
            self.app = Some(app);
            self.sync_islands();
            window.request_redraw();
            self.window = Some(window);
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            match event {
                WindowEvent::CloseRequested => {
                    self.islands = None;
                    event_loop.exit();
                }
                WindowEvent::CursorMoved { position, .. } => {
                    self.cursor = (position.x, position.y);
                }
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    button: MouseButton::Left,
                    ..
                } => {
                    let clicked = if let (Some(app), Some(islands)) =
                        (self.app.as_mut(), self.islands.as_mut())
                    {
                        islands.on_gpu_pointer_down(None);
                        app.handle_physical_click(self.cursor.0, self.cursor.1, PointerButton::Left)
                    } else {
                        false
                    };
                    if clicked {
                        self.sync_islands();
                        if let Some(window) = self.window.as_ref() {
                            window.request_redraw();
                        }
                    }
                }
                WindowEvent::Resized(new_size) => {
                    let scale = self.window.as_ref().map(|w| w.scale_factor() as f32);
                    let new_height = if let (Some(app), Some(gpu), Some(scale)) =
                        (self.app.as_mut(), self.gpu.as_mut(), scale)
                    {
                        app.handle_resize(new_size.width, new_size.height, scale);
                        gpu.resize(app.logical_size(), scale);
                        Some(app.logical_size().height)
                    } else {
                        None
                    };
                    if let Some(h) = new_height {
                        if let Some(islands) = self.islands.as_mut() {
                            islands.host_mut().set_content_height(h);
                        }
                        self.sync_islands();
                        if let Some(window) = self.window.as_ref() {
                            window.request_redraw();
                        }
                    }
                }
                WindowEvent::RedrawRequested => {
                    if let Some(islands) = self.islands.as_mut() {
                        let polled = islands.host().poll_texts();
                        let mut changed = false;
                        for (id, val) in polled {
                            if islands.host().is_field_focused(id) {
                                islands.on_native_focus(id);
                            }
                            if let Some(updated) = islands.on_native_text_changed(id, val) {
                                self.text.set(updated);
                                changed = true;
                            }
                        }
                        if changed {
                            if let Some(app) = self.app.as_mut() {
                                app.request_redraw();
                            }
                        }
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

    let event_loop = EventLoop::new()
        .map_err(|e| ironside_ui::Error::PlatformError(format!("event loop error: {e}")))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut runner = Runner {
        text: signal("你好 macOS".to_string()),
        window: None,
        gpu: None,
        app: None,
        islands: None,
        cursor: (0.0, 0.0),
    };
    event_loop
        .run_app(&mut runner)
        .map_err(|e| ironside_ui::Error::PlatformError(format!("run error: {e}")))
}

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("native-island-macos 示例仅在 macOS 上运行。");
}
