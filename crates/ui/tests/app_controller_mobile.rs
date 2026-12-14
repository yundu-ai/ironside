//! POC-5 集成测试：`AppController` 7 动作生命周期、单指触摸共享 `TodoApp` 闭环、后台释放与恢复、
//! 乱序回调防御、以及 iOS C-FFI 与 Android / HarmonyOS 动作码契约测试。

use ironside_ui::mobile_bridge::{
    decode_special_key, decode_touch_phase, ironside_app_attach_headless, ironside_app_create_todo,
    ironside_app_destroy, ironside_app_detach_surface, ironside_app_on_key_special,
    ironside_app_on_key_utf8, ironside_app_on_touch, ironside_app_render_frame,
    ironside_app_resize, ironside_app_resume_headless, ironside_app_state,
    map_android_motion_action, map_harmony_touch_type,
};
use ironside_ui::todo_app::{TodoApp, TodoMetrics, TodoState};
use ironside_ui::{AppController, AppLifecycleState, Key, KeyModifiers, TouchPhase, WidgetKind};

fn find_widget_center_physical(controller: &AppController, needle: &str) -> Option<(f32, f32)> {
    let app = controller.app()?;
    let tree = app.runtime().widget_tree()?;
    let scale = app.scale_factor();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let w = tree.get(id)?;
        if let WidgetKind::Text(text) = w.kind() {
            if text.contains(needle) {
                let rect = app.layout().geometry(id)?.rect;
                return Some((
                    (rect.x + rect.width * 0.5) * scale,
                    (rect.y + rect.height * 0.5) * scale,
                ));
            }
        }
        for &child in w.children().iter().rev() {
            stack.push(child);
        }
    }
    None
}

#[test]
fn app_controller_handles_out_of_order_calls_and_mobile_todo_background_resume_loop() {
    let mut ctrl = AppController::new();
    assert_eq!(ctrl.state(), AppLifecycleState::Uninitialized);

    // 乱序调用防御：未 start 前 render/touch/key/detach 均安全返回不 panic
    assert!(ctrl.render_frame().expect("safe uninit render").is_none());
    assert!(!ctrl.on_touch(TouchPhase::Down, 10.0, 10.0));
    assert!(!ctrl.on_key(Key::Enter, KeyModifiers::default()));
    ctrl.detach_surface();
    assert!(ctrl.attach_headless_surface(390, 844, 3.0).is_err());

    // 1. start 挂载零改动共享 TodoApp（进入 StartedNoSurface）
    let state = TodoState::new();
    ctrl.start(TodoApp::with_state(state.clone()).with_metrics(TodoMetrics::desktop()));
    assert_eq!(ctrl.state(), AppLifecycleState::StartedNoSurface);
    assert!(ctrl.render_frame().expect("no surface yet").is_none());

    // 2. 绑定 3x 手机竖屏无头画布并完成首帧渲染
    ctrl.attach_headless_surface(1170, 2532, 3.0)
        .expect("attach 3x portrait headless surface");
    assert_eq!(ctrl.state(), AppLifecycleState::Active);
    let first_frame = ctrl
        .render_frame()
        .expect("first frame")
        .expect("initial frame produced");
    assert_eq!((first_frame.width, first_frame.height), (1170, 2532));

    // 3. 软键盘输入中文待办并按 Enter 添加
    for ch in "手机买牛奶".chars() {
        assert!(ctrl.on_key(Key::Character(ch.to_string()), KeyModifiers::default()));
    }
    assert!(ctrl.on_key(Key::Enter, KeyModifiers::default()));
    assert_eq!(state.items().len(), 1);
    assert_eq!(state.items()[0].title, "手机买牛奶");

    let after_add = ctrl
        .render_frame()
        .expect("render after add")
        .expect("updated pixels");
    assert_ne!(first_frame.pixels, after_add.pixels);

    // 4. 单指触摸（3x 物理坐标）勾选待办，并测试 Cancel 安全收尾
    let (item_x, item_y) =
        find_widget_center_physical(&ctrl, "手机买牛奶").expect("todo item coords");
    assert!(ctrl.on_touch(TouchPhase::Down, item_x, item_y));
    assert!(!ctrl.on_touch(TouchPhase::Move, item_x + 2.0, item_y));
    assert!(!ctrl.on_touch(TouchPhase::Up, item_x + 2.0, item_y));
    assert!(state.items()[0].completed);
    assert!(!ctrl.on_touch(TouchPhase::Cancel, 0.0, 0.0));

    // 5. 横屏旋转 resize 重算布局
    ctrl.resize(1200, 600, 2.0);
    let landscape = ctrl
        .render_frame()
        .expect("landscape render")
        .expect("landscape pixels");
    assert_eq!((landscape.width, landscape.height), (1200, 600));

    // 6. 切后台释放 Surface：进入 Paused，render_frame 安全跳过，Signal 状态完整保留
    ctrl.detach_surface();
    assert_eq!(ctrl.state(), AppLifecycleState::Paused);
    assert!(ctrl.render_frame().expect("paused render skip").is_none());
    assert!(!ctrl.on_touch(TouchPhase::Down, 10.0, 10.0));
    assert_eq!(state.items().len(), 1);
    assert!(state.items()[0].completed);

    // 7. 切前台恢复新 Surface：立即全量重绘且业务状态毫发无损
    ctrl.resume_headless_surface(800, 1200, 2.0)
        .expect("resume surface");
    assert_eq!(ctrl.state(), AppLifecycleState::Active);
    let resumed = ctrl
        .render_frame()
        .expect("resumed render")
        .expect("resumed pixels");
    assert_eq!((resumed.width, resumed.height), (800, 1200));
    assert_eq!(state.items()[0].title, "手机买牛奶");
    assert!(state.items()[0].completed);
}

#[test]
#[allow(unsafe_code)]
fn ios_cffi_handle_and_android_harmony_touch_mappers_satisfy_contract() {
    unsafe {
        // 空指针防御
        assert_eq!(ironside_app_state(std::ptr::null()), -1);
        assert_eq!(
            ironside_app_attach_headless(std::ptr::null_mut(), 100, 100, 1.0),
            -1
        );
        assert_eq!(ironside_app_render_frame(std::ptr::null_mut()), -1);
        ironside_app_destroy(std::ptr::null_mut());

        // 完整 C-FFI 生命周期闭环
        let handle = ironside_app_create_todo();
        assert!(!handle.is_null());
        assert_eq!(ironside_app_state(handle), 1); // StartedNoSurface

        assert_eq!(ironside_app_attach_headless(handle, 750, 1334, 2.0), 0);
        assert_eq!(ironside_app_state(handle), 2); // Active
        assert_eq!(ironside_app_render_frame(handle), 1);
        assert_eq!(ironside_app_render_frame(handle), 0); // 无变化跳过重绘

        let text = "FFI任务";
        assert_eq!(
            ironside_app_on_key_utf8(handle, text.as_ptr(), text.len()),
            1
        );
        assert_eq!(ironside_app_on_key_special(handle, 1), 1); // Enter
        assert_eq!(ironside_app_on_touch(handle, 99, 0.0, 0.0), -1); // 非法阶段码
        assert_eq!(ironside_app_on_touch(handle, 3, 0.0, 0.0), 0); // Cancel
        assert_eq!(ironside_app_render_frame(handle), 1);

        assert_eq!(ironside_app_resize(handle, 1334, 750, 2.0), 0);
        assert_eq!(ironside_app_render_frame(handle), 1);

        assert_eq!(ironside_app_detach_surface(handle), 0);
        assert_eq!(ironside_app_state(handle), 3); // Paused
        assert_eq!(ironside_app_render_frame(handle), 0);

        assert_eq!(ironside_app_resume_headless(handle, 750, 1334, 2.0), 0);
        assert_eq!(ironside_app_state(handle), 2); // Active
        assert_eq!(ironside_app_render_frame(handle), 1);

        ironside_app_destroy(handle);
    }

    // Android MotionEvent 与 HarmonyOS TouchType 动作码映射契约
    assert_eq!(map_android_motion_action(0), Some(TouchPhase::Down));
    assert_eq!(map_android_motion_action(2), Some(TouchPhase::Move));
    assert_eq!(map_android_motion_action(1), Some(TouchPhase::Up));
    assert_eq!(map_android_motion_action(3), Some(TouchPhase::Cancel));
    assert_eq!(map_android_motion_action(99), None);

    assert_eq!(map_harmony_touch_type(0), Some(TouchPhase::Down));
    assert_eq!(map_harmony_touch_type(2), Some(TouchPhase::Move));
    assert_eq!(map_harmony_touch_type(1), Some(TouchPhase::Up));
    assert_eq!(map_harmony_touch_type(3), Some(TouchPhase::Cancel));
    assert_eq!(map_harmony_touch_type(99), None);

    assert_eq!(decode_touch_phase(0), Some(TouchPhase::Down));
    assert_eq!(decode_special_key(1), Some(Key::Enter));
    assert_eq!(decode_special_key(99), None);
}
