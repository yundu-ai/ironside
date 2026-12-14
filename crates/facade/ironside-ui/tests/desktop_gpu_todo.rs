//! POC-3 #04 集成测试：桌面 `DesktopApp` 按需重绘、HiDPI 物理坐标换算点击与共享 `TodoApp` GPU 无头像素闭环。

use ironside_ui::todo_app::{TodoApp, TodoMetrics, TodoState};
use ironside_ui::{DesktopApp, GpuRenderer, Key, KeyModifiers, PointerButton, Size, WidgetKind};

fn find_widget_center_physical(app: &DesktopApp, text_contains: &str) -> Option<(f64, f64)> {
    let tree = app.runtime().widget_tree()?;
    let scale = app.scale_factor();
    // 按前序查找包含目标文案的 Text Widget 中心物理坐标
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

    // 首帧需要重绘；取走后进入静止零空转状态
    let first_scene = app.take_scene_if_needed().expect("initial frame needed");
    assert!(app.take_scene_if_needed().is_none(), "no idle redraw");

    let mut gpu = GpuRenderer::new_headless().expect("headless GPU");
    let frame_before = gpu
        .render_to_rgba(&first_scene, logical, scale)
        .expect("initial GPU render");
    assert_eq!((frame_before.width, frame_before.height), (1280, 840));

    // 键盘输入中文与英文待办
    for ch in "GPU 买牛奶".chars() {
        assert!(app.handle_keyboard(Key::Character(ch.to_string()), KeyModifiers::default()));
    }
    assert!(app.needs_redraw());

    // 在 2x 高分屏下用物理坐标点击「[+ 添加]」按钮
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

    // 点击待办项完成勾选
    let (item_px, item_py) =
        find_widget_center_physical(&app, "GPU 买牛奶").expect("todo item geometry");
    assert!(app.handle_physical_click(item_px, item_py, PointerButton::Left));
    assert!(state.items()[0].completed);

    let third_scene = app.take_scene_if_needed().expect("toggled frame needed");
    let frame_after_toggle = gpu
        .render_to_rgba(&third_scene, logical, scale)
        .expect("toggled GPU render");
    assert_ne!(frame_after_add.pixels, frame_after_toggle.pixels);

    // 窗口缩放更新逻辑尺寸并标记重绘
    assert!(app.handle_resize(1000, 700, 2.0));
    assert_eq!(app.logical_size(), Size::new(500.0, 350.0));
    let resized_scene = app.take_scene_if_needed().expect("resize triggers redraw");
    let frame_resized = gpu
        .render_to_rgba(&resized_scene, app.logical_size(), 2.0)
        .expect("resized GPU render");
    assert_eq!((frame_resized.width, frame_resized.height), (1000, 700));
}
