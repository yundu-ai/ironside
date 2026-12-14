//! POC-4 #01 & #02 集成测试：Native View Island 生命周期联动、几何同步、双向防回环与焦点独占边界。

use std::cell::Cell;
use std::rc::Rc;

use ironside_ui::{
    Border, BorderStyle, BuildContext, Color, Component, DesktopApp, Event, EventPropagation,
    FlexLayout, Insets, Key, KeyModifiers, LayoutMode, MockNativeViewHost, NativeHostCall,
    NativeIslandManager, NativeTextInputState, PointerButton, Signal, Size, Style, WidgetKind,
    WidgetNode, signal,
};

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

    // 1. 首次同步创建原生输入框并精确匹配 ComputedGeometry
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

    // 2. 窗口缩放时自动同步最新 frame，且不会重复回写未变文本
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

    // 3. 原生输入框获焦：独占键盘（Backspace 不应路由到 Rust Runtime 快捷键）
    islands.on_native_focus(island_id);
    assert!(!islands.should_route_keyboard_to_runtime());
    if islands.should_route_keyboard_to_runtime() {
        app.handle_keyboard(Key::Backspace, KeyModifiers::default());
    }
    assert_eq!(shortcut_hits.get(), 0);

    // 4. 原生输入中文回流到 Signal -> GPU 侧刷新；再次 sync 不发生回环回写
    if let Some(updated) = islands.on_native_text_changed(island_id, "你好 Ironside".to_string())
    {
        text.set(updated);
    }
    app.handle_resize(600, 300, 1.0); // flush signal & layout
    let after_native_input = collect_islands(&app, &text);
    islands.sync(&after_native_input);
    assert!(
        islands.host().calls().is_empty(),
        "loop-free sync must not echo back native text update"
    );

    // 5. 点击 GPU 侧「清空输入框」按钮：先令原生框失焦，再派发点击清空 Signal 并单向回写原生框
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

    // 原生失焦后，键盘 Backspace 恢复正常路由至 Rust Runtime
    assert!(
        app.handle_keyboard(Key::Backspace, KeyModifiers::default()) || shortcut_hits.get() == 1
    );
    assert_eq!(shortcut_hits.get(), 1);

    // 6. 条件隐藏卸载原生控件岛：聚焦状态下也能自动清焦并销毁原生视图，忽略后续残留回调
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
