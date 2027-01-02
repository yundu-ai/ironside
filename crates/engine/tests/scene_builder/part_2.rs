use super::*;

#[test]
fn reactive_signal_update_refreshes_layout_and_render_scene() {
    let state = signal(BannerState {
        label: "Idle".to_string(),
        height: 40.0,
        bg: Color::rgb(20, 40, 60),
        text_color: Color::white(),
        font_size: 14.0,
        clip: false,
    });

    let mut rt = Runtime::new();
    rt.mount(ReactiveBannerPage { state });

    let last_changes: Rc<RefCell<Option<WidgetChanges>>> = Rc::new(RefCell::new(None));
    let cb_changes = Rc::clone(&last_changes);
    let _sub = rt.subscribe_changes(move |changes| {
        *cb_changes.borrow_mut() = Some(changes.clone());
    });

    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut layout = LayoutTree::new();
    let tree = rt.widget_tree().expect("mounted tree");
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(300.0, 240.0), &measurer);

    let initial_scene = SceneBuilder::build(tree, &layout);
    assert_eq!(
        initial_scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: Rect::new(10.0, 10.0, 180.0, 40.0),
                color: Color::rgb(20, 40, 60),
                corner_radius: 8.0,
                border: None,
            },
            DrawCall::Text {
                position: Point::new(16.0, 16.0),
                text: "Idle".to_string(),
                color: Color::white(),
                font_size: 14.0,
            },
            DrawCall::Text {
                position: Point::new(10.0, 60.0),
                text: "Footer".to_string(),
                color: Color::black(),
                font_size: 14.0,
            },
        ]
    );

    state.set(BannerState {
        label: "Active".to_string(),
        height: 80.0,
        bg: Color::rgb(180, 30, 50),
        text_color: Color::rgb(255, 240, 120),
        font_size: 20.0,
        clip: true,
    });
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("widget changes");
    assert!(!changes.is_empty());

    let updated_tree = rt.widget_tree().expect("updated tree");
    layout.sync_changes(updated_tree, &changes);
    layout.compute(Size::new(300.0, 240.0), &measurer);

    let updated_scene = SceneBuilder::build(updated_tree, &layout);
    let updated_banner_rect = Rect::new(10.0, 10.0, 180.0, 80.0);
    assert_eq!(
        updated_scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: updated_banner_rect,
                color: Color::rgb(180, 30, 50),
                corner_radius: 8.0,
                border: None,
            },
            DrawCall::PushClip(Clip {
                rect: updated_banner_rect,
                corner_radius: 8.0,
            }),
            DrawCall::Text {
                position: Point::new(16.0, 16.0),
                text: "Active".to_string(),
                color: Color::rgb(255, 240, 120),
                font_size: 20.0,
            },
            DrawCall::PopClip,
            DrawCall::Text {
                position: Point::new(10.0, 100.0),
                text: "Footer".to_string(),
                color: Color::black(),
                font_size: 14.0,
            },
        ]
    );
}

#[test]
fn padded_text_offsets_draw_position_and_invisible_styles_emit_no_redundant_draw_calls() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(PaddedAndInvisibleStylesPage);
    let tree = rt.widget_tree().expect("mounted tree");

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    let measurer = MonospaceTextMeasurer::fixed(8.0, 16.0);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let text_id = tree.get(root_id).unwrap().children()[1];
    let text_rect = layout.geometry(text_id).unwrap().rect;

    let scene = SceneBuilder::build(tree, &layout);
    assert_eq!(
        scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: text_rect,
                color: Color::rgb(40, 80, 120),
                corner_radius: 0.0,
                border: None,
            },
            DrawCall::Text {
                position: Point::new(text_rect.x + 10.0, text_rect.y + 6.0),
                text: "Padded".to_string(),
                color: Color::white(),
                font_size: 14.0,
            },
        ]
    );
}

#[test]
fn hit_test_event_dispatch_updates_layout_and_rebuilt_render_scene() {
    let clicks = signal(0usize);
    let mut rt = Runtime::new();
    let latest_changes = Rc::new(RefCell::new(WidgetChanges::default()));
    let changes_sink = Rc::clone(&latest_changes);
    let _sub = rt.subscribe_changes(move |c| {
        *changes_sink.borrow_mut() = c.clone();
    });

    rt.mount(ClickableCounterPage { clicks });
    let measurer = MonospaceTextMeasurer::fixed(8.0, 16.0);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &measurer);

    let target_id = layout
        .hit_test(rt.widget_tree().unwrap(), Point::new(20.0, 16.0))
        .expect("should hit button");
    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        target_id,
        (20.0, 16.0),
        PointerButton::Left,
    )))
    .expect("dispatch succeeds");

    rt.update();
    let changes = latest_changes.borrow().clone();
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    layout.compute(Size::new(200.0, 100.0), &measurer);

    let scene = SceneBuilder::build(rt.widget_tree().unwrap(), &layout);
    assert_eq!(
        scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: Rect::new(0.0, 0.0, 200.0, 100.0),
                color: Color::rgb(30, 140, 70),
                corner_radius: 0.0,
                border: None,
            },
            DrawCall::Text {
                position: Point::new(8.0, 8.0),
                text: "Clicks:1".to_string(),
                color: Color::white(),
                font_size: 16.0,
            },
        ]
    );
}

#[test]
fn scene_builder_emits_image_and_vector_graphic_draw_calls_with_hit_test() {
    use std::sync::Arc;

    use ironside_core::scene::ImageId;
    use ironside_core::semantic::{VectorGraphicData, VectorPrimitive};

    struct MediaLeavesPage {
        graphic: Arc<VectorGraphicData>,
    }

    impl Component for MediaLeavesPage {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::image_with_alt(ImageId::new(7), "Video Frame").with_style(Style {
                    width: Some(120.0),
                    height: Some(60.0),
                    background_color: Some(Color::rgb(10, 20, 30)),
                    ..Style::empty()
                }),
                WidgetNode::vector_graphic(Arc::clone(&self.graphic)).with_style(Style {
                    width: Some(80.0),
                    height: Some(40.0),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                ..Style::empty()
            })
        }
    }

    let graphic = Arc::new(VectorGraphicData {
        title: "Badge".into(),
        description: None,
        view_box: [0.0, 0.0, 80.0, 40.0],
        primitives: vec![VectorPrimitive::Rect {
            x: 4.0,
            y: 4.0,
            width: 72.0,
            height: 32.0,
            rx: None,
            ry: None,
            fill: Some(Color::rgb(255, 100, 0).into()),
            stroke: None,
            stroke_width: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            label: Some("bg".into()),
        }],
    });

    let mut rt = Runtime::new();
    let root_id = rt.mount(MediaLeavesPage {
        graphic: Arc::clone(&graphic),
    });
    let tree = rt.widget_tree().expect("mounted tree");
    let children = tree.get(root_id).unwrap().children();
    let (img_id, vg_id) = (children[0], children[1]);

    let measurer = MonospaceTextMeasurer::fixed(8.0, 16.0);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(200.0, 150.0), &measurer);

    assert_eq!(layout.hit_test(tree, Point::new(10.0, 10.0)), Some(img_id));
    assert_eq!(layout.hit_test(tree, Point::new(10.0, 70.0)), Some(vg_id));

    let scene = SceneBuilder::build(tree, &layout);
    assert_eq!(
        scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: Rect::new(0.0, 0.0, 120.0, 60.0),
                color: Color::rgb(10, 20, 30),
                corner_radius: 0.0,
                border: None,
            },
            DrawCall::Image {
                rect: Rect::new(0.0, 0.0, 120.0, 60.0),
                image_id: ImageId::new(7),
                alt_text: Some("Video Frame".into()),
            },
            DrawCall::VectorGraphic {
                rect: Rect::new(0.0, 60.0, 80.0, 40.0),
                data: graphic,
                current_color: Color::black(),
            },
        ]
    );
}

#[cfg(all(feature = "debug", debug_assertions))]
#[test]
fn debug_probes_emit_otel_spans_fields_and_counters_across_engine_pipeline() {
    use ironside_debug::{DebugEventKind, DebugLayer, LayerMask};

    ironside_debug::set_layer_mask(LayerMask::ALL);
    let _ = ironside_debug::drain_events();
    let frame_id = ironside_debug::begin_frame();

    let count = Signal::new(0u32);
    struct ProbeApp(Signal<u32>);
    impl Component for ProbeApp {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![WidgetNode::text(format!("v={}", self.0.get()))]).with_style(
                Style {
                    width: Some(120.0),
                    height: Some(40.0),
                    background_color: Some(Color::rgb(20, 30, 40)),
                    ..Style::empty()
                },
            )
        }
    }

    let mut runtime = Runtime::new();
    runtime.mount(ProbeApp(count));
    count.set(1);
    runtime.update();

    let tree = runtime.widget_tree().expect("mounted");
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(200.0, 100.0), &MonospaceTextMeasurer::default());
    let _ = layout.hit_test(tree, Point::new(10.0, 10.0));
    let _ = SceneBuilder::build(tree, &layout);

    let events = ironside_debug::drain_events();
    let find = |target: &str| events.iter().find(|e| e.target == target);

    let update_span = find("ui.runtime.update").expect("ui.runtime.update");
    assert_eq!(update_span.layer, DebugLayer::Engine);
    assert_eq!(update_span.frame_id, frame_id);
    assert!(update_span.span_id.is_some() && update_span.duration_us.is_some());

    for counter in [
        "ui.widgets.rebuilt",
        "ui.widgets.added",
        "ui.widgets.removed",
    ] {
        let ev = find(counter).expect(counter);
        assert_eq!(ev.kind, DebugEventKind::Counter);
    }

    let layout_span = find("ui.layout.compute").expect("ui.layout.compute");
    assert!(layout_span.span_id.is_some() && layout_span.duration_us.is_some());
    assert!(layout_span.fields.iter().any(|(k, _)| k == "layout.nodes"));
    assert!(layout_span.fields.iter().any(|(k, _)| k == "layout.dirty"));
    assert!(
        layout_span
            .fields
            .iter()
            .any(|(k, _)| k == "layout.structure_changed")
    );
    assert_eq!(
        find("ui.layout.nodes").expect("ui.layout.nodes").kind,
        DebugEventKind::Counter
    );

    let hit_ev = find("ui.layout.hit_test").expect("ui.layout.hit_test");
    assert!(hit_ev.fields.iter().any(|(k, _)| k == "pointer.x"));
    assert!(hit_ev.fields.iter().any(|(k, _)| k == "pointer.y"));
    assert!(hit_ev.fields.iter().any(|(k, _)| k == "hit.widget_id"));

    let scene_span = find("ui.scene.build").expect("ui.scene.build");
    assert!(scene_span.span_id.is_some() && scene_span.duration_us.is_some());
    assert!(
        scene_span
            .fields
            .iter()
            .any(|(k, _)| k == "scene.draw_calls")
    );
    assert!(scene_span.fields.iter().any(|(k, _)| k == "scene.overlays"));
    assert_eq!(
        find("scene.draw_calls").expect("scene.draw_calls").kind,
        DebugEventKind::Counter
    );
}
