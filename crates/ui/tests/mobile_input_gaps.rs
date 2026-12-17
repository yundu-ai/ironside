use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::style::{Color, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_ui::app_controller::{AppController, SafeAreaInsets, TouchPhase};
use ironside_widget::{TextInput, TextInputMode};

struct ScrollAndInputPage {
    editor: Signal<TextEditor>,
}

impl Component for ScrollAndInputPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut rows = Vec::new();
        for i in 0..20 {
            rows.push(
                WidgetNode::container(vec![WidgetNode::text(format!("Row {i}"))]).with_style(
                    Style {
                        width: Some(300.0),
                        height: Some(30.0),
                        flex_shrink: Some(0.0),
                        background_color: Some(Color::rgb(30, 35, 45)),
                        ..Style::default()
                    },
                ),
            );
        }

        let scroll_box = WidgetNode::container(rows).with_style(Style {
            width: Some(300.0),
            height: Some(150.0),
            overflow: Some(Overflow::Scroll),
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                ..FlexLayout::default()
            })),
            ..Style::default()
        });

        let input = WidgetNode::component(
            TextInput::new(self.editor.clone())
                .mode(TextInputMode::SingleLine)
                .width(280.0),
        );

        WidgetNode::container(vec![scroll_box, input]).with_style(Style {
            width: Some(320.0),
            height: Some(400.0),
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                ..FlexLayout::default()
            })),
            ..Style::default()
        })
    }
}

#[test]
fn mobile_touch_drag_inertia_safe_area_keyboard_avoidance_and_ime_preedit() {
    let editor = Signal::new(TextEditor::new());
    let mut ctrl = AppController::new();
    ctrl.start(ScrollAndInputPage {
        editor: editor.clone(),
    });
    ctrl.attach_headless_surface(640, 800, 2.0)
        .expect("attach headless");

    let kb_events: Arc<Mutex<Vec<bool>>> = Arc::new(Mutex::new(Vec::new()));
    let kb_events_cb = Arc::clone(&kb_events);
    let kb_flag = Arc::new(AtomicBool::new(false));
    let kb_flag_cb = Arc::clone(&kb_flag);
    ctrl.set_soft_keyboard_visibility_callback(move |visible| {
        kb_flag_cb.store(visible, Ordering::SeqCst);
        kb_events_cb.lock().unwrap().push(visible);
    });

    // 1. Touch drag inside scroll container (logical y=100 -> y=40 at 2x scale -> physical 200 -> 80)
    assert!(ctrl.on_touch_at(TouchPhase::Down, 100.0, 200.0, Duration::from_millis(0)));
    assert!(ctrl.on_touch_at(TouchPhase::Move, 100.0, 80.0, Duration::from_millis(30)));
    let _ = ctrl.on_touch_at(TouchPhase::Up, 100.0, 80.0, Duration::from_millis(35));

    // Inertia should be active and produce a frame deadline.
    assert!(ctrl.next_deadline().is_some());
    assert!(ctrl.advance_time(Duration::from_millis(60)));
    // Advancing far enough lets friction decay inertia to zero.
    for step in 1..=60 {
        let _ = ctrl.advance_time(Duration::from_millis(60 + step * 32));
    }
    assert_eq!(ctrl.next_deadline(), None);

    // 2. Focus TextInput -> soft keyboard callback turns visible = true.
    assert!(ctrl.focus_next().is_some());
    assert!(ctrl.soft_keyboard_visible());
    assert!(kb_flag.load(Ordering::SeqCst));

    // 3. Safe area and soft keyboard height compute positive avoidance offset when keyboard
    //    occludes the focused input (located around y=150..186 inside 400px viewport).
    ctrl.set_safe_area_insets(SafeAreaInsets::new(44.0, 0.0, 34.0, 0.0));
    assert_eq!(ctrl.safe_area_insets().bottom, 34.0);
    let avoidance = ctrl.set_soft_keyboard_height(260.0);
    assert!(
        avoidance > 0.0,
        "expected positive keyboard avoidance offset, got {avoidance}"
    );
    assert_eq!(ctrl.keyboard_avoidance_offset(), avoidance);

    // 4. IME composition (preedit) + commit text flows into TextInput.
    assert!(ctrl.on_ime_preedit("nihao", Some((5, 5))));
    assert!(ctrl.on_text_input("你好"));
    assert_eq!(editor.get().text, "你好");

    // 5. Clearing focus hides soft keyboard.
    assert!(ctrl.clear_focus());
    assert!(!ctrl.soft_keyboard_visible());
    assert_eq!(*kb_events.lock().unwrap(), vec![true, false]);
}
