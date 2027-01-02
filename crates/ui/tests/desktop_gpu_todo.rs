use ironside_ui::todo_app::{TodoApp, TodoMetrics, TodoState};
use ironside_ui::{DesktopApp, GpuRenderer, Key, KeyModifiers, PointerButton, Size, WidgetKind};

fn find_widget_center_physical(app: &DesktopApp, text_contains: &str) -> Option<(f64, f64)> {
    let tree = app.runtime().widget_tree()?;
    let scale = app.scale_factor();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let widget = tree.get(id)?;
        if let WidgetKind::Text(t) = widget.kind() {
            if t.contains(text_contains) {
                let rect = app.layout().geometry(id)?.rect;
                return Some((
                    f64::from((rect.x + rect.width * 0.5) * scale),
                    f64::from((rect.y + rect.height * 0.5) * scale),
                ));
            }
        }
        for &child in widget.children().iter().rev() {
            stack.push(child);
        }
    }
    None
}

#[test]
fn desktop_app_on_demand_redraw_hidpi_click_and_headless_gpu_todo_loop() {
    let state = TodoState::new();
    let logical = Size::new(640.0, 420.0);
    let scale = 2.0_f32;
    let mut app = DesktopApp::new(
        TodoApp::with_state(state.clone()).with_metrics(TodoMetrics::desktop()),
        logical,
        scale,
    );
    app.focus_next();

    let first_scene = app.take_scene_if_needed().expect("initial frame needed");
    assert!(app.take_scene_if_needed().is_none(), "no idle redraw");

    let mut gpu = GpuRenderer::new_headless().expect("headless GPU");
    let frame_before = gpu
        .render_to_rgba(&first_scene, logical, scale)
        .expect("initial GPU render");
    assert_eq!((frame_before.width, frame_before.height), (1280, 840));

    for ch in "GPU 买牛奶".chars() {
        assert!(app.handle_keyboard(Key::Character(ch.to_string()), KeyModifiers::default()));
    }
    assert!(app.needs_redraw());

    let (add_px, add_py) =
        find_widget_center_physical(&app, "[+ 添加]").expect("add button geometry");
    assert!(app.handle_physical_click(add_px, add_py, PointerButton::Left));
    assert_eq!(state.items().len(), 1);
    assert_eq!(state.items()[0].title, "GPU 买牛奶");

    let second_scene = app.take_scene_if_needed().expect("updated frame needed");
    let frame_after_add = gpu
        .render_to_rgba(&second_scene, logical, scale)
        .expect("updated GPU render");
    assert_ne!(
        frame_before.pixels, frame_after_add.pixels,
        "GPU framebuffer must visually change after adding todo"
    );

    let (item_px, item_py) =
        find_widget_center_physical(&app, "GPU 买牛奶").expect("todo item geometry");
    assert!(app.handle_physical_click(item_px, item_py, PointerButton::Left));
    assert!(state.items()[0].completed);

    let third_scene = app.take_scene_if_needed().expect("toggled frame needed");
    let frame_after_toggle = gpu
        .render_to_rgba(&third_scene, logical, scale)
        .expect("toggled GPU render");
    assert_ne!(frame_after_add.pixels, frame_after_toggle.pixels);

    assert!(app.handle_resize(1000, 700, 2.0));
    assert_eq!(app.logical_size(), Size::new(500.0, 350.0));
    let resized_scene = app.take_scene_if_needed().expect("resize triggers redraw");
    let frame_resized = gpu
        .render_to_rgba(&resized_scene, app.logical_size(), 2.0)
        .expect("resized GPU render");
    assert_eq!((frame_resized.width, frame_resized.height), (1000, 700));
}

#[test]
fn single_line_text_input_placeholder_never_wraps_to_second_line_on_gpu() {
    use ironside_core::text::TextEditor;
    use ironside_ui::{BuildContext, Component, Signal, WidgetNode, signal};
    use ironside_widget::TextInput;

    struct SearchBarHost {
        editor: Signal<TextEditor>,
    }
    impl Component for SearchBarHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::component(
                TextInput::new(self.editor)
                    .width(145.0)
                    .placeholder("搜索文件名、链接、分类… (Ctrl/⌘+F)"),
            )
        }
    }

    let logical = Size::new(200.0, 60.0);
    let mut app = DesktopApp::new(
        SearchBarHost {
            editor: signal(TextEditor::new()),
        },
        logical,
        1.0,
    );
    app.focus_next();
    let scene = app.take_scene_if_needed().expect("focused scene");
    let mut gpu = GpuRenderer::new_headless().expect("headless GPU");
    let frame = gpu
        .render_to_rgba(&scene, logical, 1.0)
        .expect("GPU render");

    let px = |x: u32, y: u32| -> [u8; 4] {
        let i = ((y * frame.width + x) * 4) as usize;
        [
            frame.pixels[i],
            frame.pixels[i + 1],
            frame.pixels[i + 2],
            frame.pixels[i + 3],
        ]
    };
    let bg = px(138, 30);

    let first_line_ink = (20..135)
        .flat_map(|x| (10..22).map(move |y| px(x, y)))
        .filter(|&c| c != bg)
        .count();
    assert!(
        first_line_ink > 0,
        "first line of placeholder must render visible glyphs"
    );

    let second_line_ink = (20..135)
        .flat_map(|x| (29..34).map(move |y| px(x, y)))
        .filter(|&c| c != bg)
        .count();
    assert_eq!(
        second_line_ink, 0,
        "single-line TextInput placeholder must never wrap glyphs onto a second clipped line"
    );
}
