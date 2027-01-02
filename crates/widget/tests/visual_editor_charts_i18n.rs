use std::sync::Arc;

use ironside_core::component::{
    BuildContext, Component, Event, Key, KeyboardEvent, Modifiers, PointerButton, PointerEvent,
    PointerEventKind, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::i18n::{I18nBundle, LocaleId, MessageCatalog, MessageTemplate, PluralCategory};
use ironside_core::render::Renderer;
use ironside_core::scene::DrawCall;
use ironside_core::semantic::{SemanticKey, SemanticRole, VectorPrimitive};
use ironside_core::style::{BoxShadow, Color, RadialGradient, Style};
use ironside_core::text::TextEditor;
use ironside_engine::memory_renderer::MemoryRenderer;
use ironside_engine::runtime::{Keymap, MemoryClipboard};
use ironside_reactivity::signal;
use ironside_widget::{
    BarChart, ChartSeries, CodeEditor, CodeLanguage, DataPoint, LineChart, Sparkline, TextInput,
    UiTestHarness, current_theme_tokens,
};

fn send_key(h: &mut UiTestHarness, key: Key, modifiers: Modifiers) {
    let target = h.runtime().focused_widget().expect("focused widget");
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: target,
            key,
            modifiers,
        }))
        .expect("dispatch key");
    h.update();
}

#[test]
fn text_input_horizontal_scroll_tracks_caret_across_typing_and_navigation() {
    let editor = signal(TextEditor::new());
    let input = TextInput::new(editor)
        .width(100.0)
        .keymap(Keymap::for_platform(false));
    let scroll_probe = input.clone();

    let mut h = UiTestHarness::mount(input, Size::new(200.0, 80.0));
    let root_id = h.root_id();
    h.runtime_mut().set_focus(Some(root_id)).unwrap();
    h.update();
    assert_eq!(scroll_probe.scroll_x_chars(), 0);

    // Type 20 characters past the ~9-char visible window of a 100px input.
    for ch in "0123456789abcdefghij".chars() {
        send_key(&mut h, Key::Character(ch.to_string()), Modifiers::default());
    }
    assert_eq!(editor.get().text, "0123456789abcdefghij");
    assert!(
        scroll_probe.scroll_x_chars() > 0,
        "typing past visible width must scroll horizontally"
    );

    let tail_joined = h.rendered_texts().concat();
    assert!(
        tail_joined.contains("ghij"),
        "visible window should keep trailing typed chars in view: {tail_joined:?}"
    );
    assert!(
        !tail_joined.contains("0123"),
        "leading scrolled-out prefix should leave visible window: {tail_joined:?}"
    );

    // Home jumps caret to 0 and scrolls window back to the start.
    send_key(&mut h, Key::Home, Modifiers::default());
    assert_eq!(scroll_probe.scroll_x_chars(), 0);
    let head_joined = h.rendered_texts().concat();
    assert!(
        head_joined.contains("0123"),
        "Home must bring prefix back into view: {head_joined:?}"
    );

    // End jumps caret back to the end and scrolls right again.
    send_key(&mut h, Key::End, Modifiers::default());
    assert!(scroll_probe.scroll_x_chars() > 0);
}

#[test]
fn code_editor_supports_gutter_tab_indent_auto_indent_undo_redo_selection_and_highlighting() {
    let editor = signal(TextEditor::with_text("fn main() {"));
    let clip = Arc::new(MemoryClipboard::new());
    let component = CodeEditor::new(editor)
        .language(CodeLanguage::Rust)
        .tab_size(2)
        .keymap(Keymap::for_platform(false))
        .clipboard(clip)
        .semantic_key(SemanticKey::new("ide/editor").unwrap())
        .label("Source");

    let mut h = UiTestHarness::mount(component, Size::new(500.0, 260.0));
    let root_id = h.root_id();
    h.runtime_mut().set_focus(Some(root_id)).unwrap();
    h.update();

    // Auto-indent on Enter after '{' inserts newline + tab_size (2) spaces.
    send_key(&mut h, Key::Enter, Modifiers::default());
    assert_eq!(editor.get().text, "fn main() {\n  ");

    // Tab inserts 2 spaces; Shift+Tab unindents 2 spaces.
    send_key(&mut h, Key::Tab, Modifiers::default());
    assert_eq!(editor.get().text, "fn main() {\n    ");

    send_key(
        &mut h,
        Key::Tab,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    assert_eq!(editor.get().text, "fn main() {\n  ");

    // Type Rust statement and verify syntax highlighting + line numbers gutter.
    for ch in "let x = 42;".chars() {
        let key = if ch == ' ' {
            Key::Space
        } else {
            Key::Character(ch.to_string())
        };
        send_key(&mut h, key, Modifiers::default());
    }
    assert_eq!(editor.get().text, "fn main() {\n  let x = 42;");

    // Enter preserves current 2-space indent on non-brace line.
    send_key(&mut h, Key::Enter, Modifiers::default());
    assert_eq!(editor.get().text, "fn main() {\n  let x = 42;\n  ");

    let texts = h.rendered_texts();
    assert!(
        texts.iter().any(|t| t.trim() == "1")
            && texts.iter().any(|t| t.trim() == "2")
            && texts.iter().any(|t| t.trim() == "3"),
        "expected 3 line numbers in gutter, got {texts:?}"
    );
    // Rust keyword 'fn' and 'let' should appear in highlighted scene text with accent color.
    let tokens = current_theme_tokens();
    let scene = h.scene();
    assert!(scene.draw_calls.iter().any(|dc| match dc {
        DrawCall::Text { text, color, .. } => text == "fn" && *color == tokens.accent_primary,
        DrawCall::RichText {
            spans,
            default_color,
            ..
        } => spans.iter().any(|s| {
            s.text == "fn" && s.style.color.unwrap_or(*default_color) == tokens.accent_primary
        }),
        _ => false,
    }));

    // Undo / Redo via Ctrl+Z / Ctrl+Y.
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    send_key(&mut h, Key::Character("z".into()), ctrl);
    assert_eq!(editor.get().text, "fn main() {\n  let x = 42;");
    send_key(&mut h, Key::Character("y".into()), ctrl);
    assert_eq!(editor.get().text, "fn main() {\n  let x = 42;\n  ");

    // Mouse click + drag selection across line 1 ("fn main").
    let target = h.root_id();
    let down = PointerEvent::down(target, (48.0, 16.0), PointerButton::Left)
        .with_local_position((48.0, 16.0));
    let mut drag = PointerEvent::down(target, (110.0, 16.0), PointerButton::Left)
        .with_local_position((110.0, 16.0));
    drag.kind = PointerEventKind::Move;
    let mut up = drag.clone();
    up.kind = PointerEventKind::Up;

    h.runtime_mut()
        .dispatch_event(Event::Pointer(down))
        .unwrap();
    h.runtime_mut()
        .dispatch_event(Event::Pointer(drag))
        .unwrap();
    h.runtime_mut().dispatch_event(Event::Pointer(up)).unwrap();
    h.update();
    assert!(
        editor.get().has_selection(),
        "mouse click-drag should create text selection"
    );

    // Semantic projection reports TextArea role.
    let sem = h.semantic_tree().expect("semantic tree");
    let node = sem
        .get_by_key(&SemanticKey::new("ide/editor").unwrap())
        .expect("editor semantic node");
    assert_eq!(node.role, SemanticRole::TextArea);
}

#[test]
fn charts_render_vector_primitives_legend_and_degrade_cleanly() {
    let q_points = vec![
        DataPoint::new("Q1", 12.0),
        DataPoint::new("Q2", 28.0),
        DataPoint::new("Q3", 19.0),
        DataPoint::new("Q4", 35.0),
    ];
    let bar = BarChart::new(vec![
        ChartSeries::new("Revenue", q_points.clone()),
        ChartSeries::new(
            "Cost",
            vec![
                DataPoint::new("Q1", 8.0),
                DataPoint::new("Q2", 14.0),
                DataPoint::new("Q3", 11.0),
                DataPoint::new("Q4", 18.0),
            ],
        ),
    ])
    .title("Quarterly Metrics")
    .semantic_key(SemanticKey::new("dash/bar").unwrap());

    let line = LineChart::from_points(q_points)
        .title("Growth Trend")
        .semantic_key(SemanticKey::new("dash/line").unwrap());

    let spark = Sparkline::new(vec![4.0, 9.0, 6.0, 14.0, 12.0, 20.0])
        .label("CPU")
        .semantic_key(SemanticKey::new("dash/spark").unwrap());

    struct Dashboard {
        bar: BarChart,
        line: LineChart,
        spark: Sparkline,
    }
    impl Component for Dashboard {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::component(self.bar.clone()),
                WidgetNode::component(self.line.clone()),
                WidgetNode::component(self.spark.clone()),
            ])
        }
    }

    let h = UiTestHarness::mount(Dashboard { bar, line, spark }, Size::new(600.0, 600.0));
    let scene = h.scene();
    let vgs: Vec<_> = scene
        .draw_calls
        .iter()
        .filter_map(|dc| match dc {
            DrawCall::VectorGraphic { data, .. } => Some(data),
            _ => None,
        })
        .collect();
    assert_eq!(vgs.len(), 3, "expected 3 VectorGraphic draw calls");

    // BarChart emits Rect bars + Line axes.
    assert!(
        vgs[0]
            .primitives
            .iter()
            .filter(|p| matches!(p, VectorPrimitive::Rect { .. }))
            .count()
            == 8
    );
    assert!(
        vgs[0]
            .primitives
            .iter()
            .any(|p| matches!(p, VectorPrimitive::Line { .. }))
    );

    // LineChart emits Polyline + Circle point markers.
    assert!(
        vgs[1]
            .primitives
            .iter()
            .any(|p| matches!(p, VectorPrimitive::Polyline { points, .. } if points.len() == 4))
    );
    assert_eq!(
        vgs[1]
            .primitives
            .iter()
            .filter(|p| matches!(p, VectorPrimitive::Circle { .. }))
            .count(),
        4
    );

    // Sparkline emits Polyline + endpoint Circle.
    assert!(
        vgs[2]
            .primitives
            .iter()
            .any(|p| matches!(p, VectorPrimitive::Polyline { points, .. } if points.len() == 6))
    );
    assert_eq!(
        vgs[2]
            .primitives
            .iter()
            .filter(|p| matches!(p, VectorPrimitive::Circle { .. }))
            .count(),
        1
    );

    // Title & legend labels remain visible as text draw calls (clean terminal fallback).
    let texts = h.rendered_texts();
    assert!(texts.iter().any(|t| t == "Quarterly Metrics"));
    assert!(texts.iter().any(|t| t == "Revenue"));
    assert!(texts.iter().any(|t| t == "Cost"));
    assert!(texts.iter().any(|t| t == "Growth Trend"));

    // MemoryRenderer handles all draw calls cleanly.
    let mut mem = MemoryRenderer::new(600, 600);
    mem.render(&scene);

    // Semantic tree exposes VectorGraphic roles.
    let sem = h.semantic_tree().expect("semantic tree");
    assert_eq!(
        sem.get_by_key(&SemanticKey::new("dash/spark").unwrap())
            .unwrap()
            .role,
        SemanticRole::VectorGraphic
    );
}

#[test]
fn scene_builder_emits_radial_inset_shadow_and_opacity_group_layer_draw_calls() {
    struct VisualDemo;
    impl Component for VisualDemo {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![WidgetNode::container(vec![]).with_style(Style {
                width: Some(60.0),
                height: Some(30.0),
                background_color: Some(Color::rgb(255, 0, 0)),
                ..Style::default()
            })])
            .with_style(Style {
                width: Some(120.0),
                height: Some(80.0),
                background_radial_gradient: Some(RadialGradient::centered(
                    Color::rgb(255, 255, 255),
                    Color::rgb(0, 0, 0),
                )),
                inset_shadow: Some(BoxShadow {
                    offset_x: 0.0,
                    offset_y: 2.0,
                    blur_radius: 6.0,
                    spread_radius: 1.0,
                    color: Color::rgba(0, 0, 0, 140),
                }),
                backdrop_blur: Some(8.0),
                opacity: Some(0.5),
                opacity_group: Some(true),
                corner_radius: Some(10.0),
                ..Style::default()
            })
        }
    }

    let h = UiTestHarness::mount(VisualDemo, Size::new(200.0, 120.0));
    let scene = h.scene();

    let push_pos = scene
        .draw_calls
        .iter()
        .position(|dc| {
            matches!(
                dc,
                DrawCall::PushLayer {
                    opacity,
                    backdrop_blur,
                    corner_radius,
                    ..
                } if (*opacity - 0.5).abs() < 1e-4
                    && (*backdrop_blur - 8.0).abs() < 1e-4
                    && (*corner_radius - 10.0).abs() < 1e-4
            )
        })
        .expect("PushLayer emitted");
    let radial_pos = scene
        .draw_calls
        .iter()
        .position(|dc| matches!(dc, DrawCall::RadialGradientRect { .. }))
        .expect("RadialGradientRect emitted");
    let inset_pos = scene
        .draw_calls
        .iter()
        .position(|dc| matches!(dc, DrawCall::InsetShadow { .. }))
        .expect("InsetShadow emitted");
    let child_rect_pos = scene
        .draw_calls
        .iter()
        .position(
            |dc| matches!(dc, DrawCall::Rectangle { color, .. } if *color == Color::rgb(255, 0, 0)),
        )
        .expect("child Rectangle emitted");
    let pop_pos = scene
        .draw_calls
        .iter()
        .position(|dc| matches!(dc, DrawCall::PopLayer))
        .expect("PopLayer emitted");

    assert!(
        push_pos < radial_pos
            && radial_pos < inset_pos
            && inset_pos < child_rect_pos
            && child_rect_pos < pop_pos
    );
    // Inside an opacity group layer, child draw calls render at opacity 1.0 so GPU composites once.
    assert!((scene.opacity_for(child_rect_pos) - 1.0).abs() < 1e-5);
}

#[test]
fn core_i18n_bundle_supports_fallback_rtl_interpolation_and_plurals() {
    let ar = LocaleId::new("ar_eg");
    assert_eq!(ar.as_str(), "ar-EG");
    assert_eq!(ar.language(), "ar");
    assert_eq!(ar.region(), Some("EG"));
    assert!(ar.is_rtl());
    assert_eq!(
        ar.fallback_chain(),
        vec![
            LocaleId::new("ar-EG"),
            LocaleId::new("ar"),
            LocaleId::new("en")
        ]
    );
    assert_eq!(PluralCategory::for_count(0), PluralCategory::Zero);
    assert_eq!(PluralCategory::for_count(1), PluralCategory::One);
    assert_eq!(PluralCategory::for_count(3), PluralCategory::Other);

    let mut en = MessageCatalog::new("en");
    en.insert("welcome", "Welcome, {user}!").insert(
        "files",
        MessageTemplate::plural(Some("No files"), Some("1 file"), "{count} files"),
    );
    let zh = MessageCatalog::new("zh").with_message("welcome", "欢迎，{user}！");
    let bundle = I18nBundle::new().with_catalog(en).with_catalog(zh);

    let zh_cn = LocaleId::new("zh-CN");
    assert_eq!(
        bundle.t_args(&zh_cn, "welcome", &[("user", "Ada")]),
        "欢迎，Ada！"
    );
    assert_eq!(bundle.t_plural(&zh_cn, "files", 0), "No files");
    assert_eq!(bundle.t_plural(&zh_cn, "files", 1), "1 file");
    assert_eq!(bundle.t_plural(&zh_cn, "files", 7), "7 files");
}
