use std::sync::atomic::{AtomicU32, Ordering};

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, Modifiers as KeyModifiers, OverlaySpec,
    PointerButton, PointerEventKind, PointerType, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::style::{FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_core::text::TextEditor;
use ironside_core::widget::WidgetKind;
use ironside_reactivity::Signal;
use ironside_widget::{Button, TextInput};

use super::*;

/// A window with a focusable control behind a modal dialog that holds a text input.
struct DialogOverButton {
    editor: Signal<TextEditor>,
    clicks: std::sync::Arc<AtomicU32>,
}

impl Component for DialogOverButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        // The content behind the dialog must be focusable, otherwise a click that falls
        // through the overlay has nothing to steal focus with.
        let clicks = self.clicks.clone();
        ctx.on_event(move |event| {
            if matches!(event, Event::Focus(f) if f.focused) {
                clicks.fetch_add(1, Ordering::Relaxed);
            }
            EventPropagation::Continue
        });
        ctx.set_focusable(true);

        let behind = WidgetNode::component(Button::new("behind").on_click(|| {}));
        let input = WidgetNode::component(
            TextInput::new(self.editor)
                .placeholder("type here")
                .width(200.0)
                .height(36.0),
        );
        let panel = WidgetNode::container(vec![input]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 8.0,
                ..FlexLayout::default()
            })),
            width: Some(240.0),
            ..Style::default()
        });
        WidgetNode::container(vec![
            behind,
            WidgetNode::overlay(OverlaySpec::modal(), panel),
        ])
    }
}

/// Physical-pixel center of the laid-out widget showing `needle`.
fn center_of(app: &DesktopApp, needle: &str) -> (f64, f64) {
    let tree = app.runtime().widget_tree().expect("tree");
    let scale = f64::from(app.scale_factor());
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let widget = tree.get(id).expect("widget");
        if let WidgetKind::Text(text) = widget.kind()
            && text.contains(needle)
            && let Some(rect) = widget
                .parent()
                .and_then(|p| app.layout().geometry(p))
                .map(|g| g.rect)
                .filter(|r| r.width > 0.0 && r.height > 0.0)
        {
            return (
                f64::from(rect.x + rect.width * 0.5) * scale,
                f64::from(rect.y + rect.height * 0.5) * scale,
            );
        }
        stack.extend(widget.children().iter().rev().copied());
    }
    panic!("no widget text contains {needle:?}");
}

#[test]
fn click_inside_modal_dialog_focuses_its_input_and_accepts_typing() {
    let editor = Signal::new(TextEditor::new());
    let clicks = std::sync::Arc::new(AtomicU32::new(0));
    let mut app = DesktopApp::new(
        DialogOverButton {
            editor,
            clicks: clicks.clone(),
        },
        Size::new(800.0, 600.0),
        2.0,
    );

    let (x, y) = center_of(&app, "type here");
    app.handle_physical_pointer(
        PointerEventKind::Down,
        x,
        y,
        PointerButton::Left,
        PointerType::Mouse,
        KeyModifiers::default(),
    );
    app.handle_physical_pointer(
        PointerEventKind::Up,
        x,
        y,
        PointerButton::Left,
        PointerType::Mouse,
        KeyModifiers::default(),
    );

    // The click must not fall through the modal overlay onto the content behind it.
    assert_eq!(
        clicks.load(Ordering::Relaxed),
        0,
        "click fell through the modal dialog"
    );
    assert!(
        app.runtime().focused_widget().is_some(),
        "dialog input did not take focus"
    );

    app.handle_keyboard(Key::Character("a".into()), KeyModifiers::default());
    assert_eq!(editor.get().text, "a");
}

struct ViewportLabel {
    size: ironside_reactivity::ReadSignal<Size<f32>>,
}

impl Component for ViewportLabel {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let s = self.size.get();
        WidgetNode::text(format!("{}x{}", s.width as u32, s.height as u32))
    }
}

#[test]
fn handle_resize_updates_viewport_size_signal_and_rebuilds_subscribers() {
    let mut app = DesktopApp::new(
        ironside_core::component::VoidComponent,
        Size::new(800.0, 600.0),
        1.0,
    );
    let viewport = app.viewport_size_signal();
    assert_eq!(viewport.get(), Size::new(800.0, 600.0));

    // Mount a component subscribed directly to `viewport_size_signal`.
    app.runtime_mut().mount(ViewportLabel { size: viewport });
    assert!(app.handle_resize(1600, 1000, 2.0));
    assert_eq!(viewport.get(), Size::new(800.0, 500.0));

    let scene = app.take_scene_if_needed().expect("resized scene");
    let texts: Vec<String> = scene
        .draw_calls
        .into_iter()
        .filter_map(|dc| match dc {
            ironside_core::scene::DrawCall::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|t| t == "800x500"), "texts={texts:?}");

    // Minimized 0x0 resize preserves the last non-zero viewport signal value.
    assert!(app.handle_resize(0, 0, 2.0));
    assert_eq!(viewport.get(), Size::new(800.0, 500.0));
}

#[test]
fn f12_toggles_visual_inspector_and_shift_f12_toggles_debug_overlay() {
    let mut app = DesktopApp::new(Button::new("Hello"), Size::new(640.0, 480.0), 1.0);
    let baseline_calls = app.build_scene().expect("baseline scene").draw_calls;
    assert!(!app.inspector_overlay_enabled());
    assert!(!app.debug_overlay_enabled());

    // F12 toggles the global pure-native visual InspectorOverlay.
    assert!(app.handle_keyboard(Key::F(12), KeyModifiers::default()));
    assert!(app.inspector_overlay_enabled());
    assert!(!app.debug_overlay_enabled());

    let inspector_scene = app.take_scene_if_needed().expect("visual inspector scene");
    assert!(inspector_scene.draw_calls.iter().any(|dc| matches!(
        dc,
        ironside_core::scene::DrawCall::Text { text, .. } if text.contains("IRONSIDE VISUAL INSPECTOR")
    )));

    // Pressing F12 again closes the visual Inspector with zero residual DrawCalls.
    assert!(app.handle_keyboard(Key::F(12), KeyModifiers::default()));
    assert!(!app.inspector_overlay_enabled());
    let closed_scene = app.take_scene_if_needed().expect("closed inspector scene");
    assert_eq!(closed_scene.draw_calls, baseline_calls);

    // Shift+F12 toggles the compact debug overlay HUD.
    let shift = KeyModifiers {
        shift: true,
        ..KeyModifiers::default()
    };
    assert!(app.handle_keyboard(Key::F(12), shift));
    assert!(app.debug_overlay_enabled());
    let debug_scene = app.take_scene_if_needed().expect("debug overlay scene");
    assert!(debug_scene.draw_calls.iter().any(|dc| matches!(
        dc,
        ironside_core::scene::DrawCall::Text { text, .. } if text.contains("IRONSIDE INSPECTOR (F12)")
    )));
    assert!(app.handle_keyboard(Key::F(12), shift));
    assert!(!app.debug_overlay_enabled());
}

#[test]
fn ime_cursor_area_includes_combobox_role_and_excludes_button() {
    use ironside_core::component::WidgetSemantics;
    use ironside_core::semantic::{SemanticKey, SemanticRole};

    struct ComboProbe;
    impl Component for ComboProbe {
        fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
            ctx.set_focusable(true);
            WidgetNode::container(vec![WidgetNode::text("Pick")])
                .semantics(
                    WidgetSemantics::new(
                        SemanticKey::new("form/combo").unwrap(),
                        SemanticRole::Combobox,
                    )
                    .with_label("Country"),
                )
                .with_style(Style {
                    width: Some(180.0),
                    height: Some(32.0),
                    ..Style::default()
                })
        }
    }

    let mut combo_app = DesktopApp::new(ComboProbe, Size::new(400.0, 200.0), 1.0);
    assert!(combo_app.focus_next().is_some());
    let rect = combo_app
        .ime_cursor_area()
        .expect("focused Combobox must report IME cursor area");
    assert!(rect.width >= 180.0 && rect.height >= 32.0);

    let mut btn_app = DesktopApp::new(Button::new("Save"), Size::new(400.0, 200.0), 1.0);
    assert!(btn_app.focus_next().is_some());
    assert_eq!(btn_app.ime_cursor_area(), None);
}

#[test]
fn desktop_app_clamps_scroll_offset_when_shared_container_content_shrinks() {
    use ironside_core::scene::DrawCall;
    use ironside_core::style::{Color, FlexLayout, LayoutMode, Overflow};
    use ironside_engine::runtime::ScrollDelta;
    use ironside_reactivity::Signal;

    struct SharedTabScroll {
        short_tab: Signal<bool>,
    }

    impl Component for SharedTabScroll {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let children: Vec<WidgetNode> = if self.short_tab.get() {
                vec![WidgetNode::container(vec![]).with_style(Style {
                    width: Some(180.0),
                    height: Some(50.0),
                    flex_shrink: Some(0.0),
                    background_color: Some(Color::rgb(220, 80, 40)),
                    ..Style::default()
                })]
            } else {
                (0..10)
                    .map(|_| {
                        WidgetNode::container(vec![]).with_style(Style {
                            width: Some(180.0),
                            height: Some(50.0),
                            flex_shrink: Some(0.0),
                            background_color: Some(Color::rgb(40, 120, 200)),
                            ..Style::default()
                        })
                    })
                    .collect()
            };
            WidgetNode::container(children).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                width: Some(200.0),
                height: Some(120.0),
                overflow_y: Some(Overflow::Auto),
                ..Style::default()
            })
        }
    }

    let short_tab = Signal::new(false);
    let mut app = DesktopApp::new(SharedTabScroll { short_tab }, Size::new(200.0, 120.0), 1.0);
    let root_id = app.runtime().widget_tree().unwrap().root_id();

    assert!(app.handle_physical_wheel(
        50.0,
        50.0,
        ScrollDelta::Pixels(0.0, 300.0),
        KeyModifiers::default(),
    ));
    assert!(app.runtime().scroll_offset(root_id).y > 200.0);

    // Switch to a shorter tab inside the exact same scroll container WidgetId.
    short_tab.set(true);
    assert!(app.flush_external_updates());
    assert_eq!(app.runtime().scroll_offset(root_id).y, 0.0);

    let scene = app.build_scene().expect("scene");
    assert!(scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Rectangle { rect, color, .. }
            if *color == Color::rgb(220, 80, 40) && (rect.y - 0.0).abs() < 1e-4
    )));
}
