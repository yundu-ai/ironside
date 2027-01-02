use super::*;

#[test]
fn semantic_surface_renders_stepper_value_bars_for_slider_and_spin_button() {
    let kernel = AgentKernel::mount(StepperSurfaceApp {
        volume: 50,
        threads: 4,
    })
    .expect("mount StepperSurfaceApp");
    let handle = KernelHandle::local(kernel);
    let (surface, sync) = KernelSurface::attach(
        handle,
        Actor::human("alice").with_session("desktop"),
        SemanticRenderMetrics::desktop(),
        ViewOverrideRegistry::new(),
    );

    let mut rt = Runtime::new();
    rt.mount(surface);
    let mut layout = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::default();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(500.0, 240.0), &measurer);

    let scene = ironside_engine::layout::SceneBuilder::build_for_runtime(&rt, &layout).unwrap();
    let texts: Vec<String> = scene
        .draw_calls
        .iter()
        .filter_map(|dc| match dc {
            DrawCall::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|t| t == "Volume"));
    assert!(texts.iter().any(|t| t == "50%"));
    assert!(texts.iter().any(|t| t == "Threads"));
    assert!(texts.iter().any(|t| t == "4"));
    assert_eq!(texts.iter().filter(|t| t.as_str() == "-").count(), 2);
    assert_eq!(texts.iter().filter(|t| t.as_str() == "+").count(), 2);

    // Focus the Slider stepper control via Tab and press ArrowRight -> dispatches `vol.inc`.
    rt.dispatch_keyboard(Key::Tab, Modifiers::default())
        .unwrap();
    rt.dispatch_keyboard(Key::ArrowRight, Modifiers::default())
        .unwrap();
    rt.update();
    assert_eq!(sync.revision(), Revision::new(1));
    assert_eq!(
        sync.snapshot()
            .semantic_tree
            .get_by_key(&SemanticKey::new("app/volume").unwrap())
            .unwrap()
            .value
            .as_deref(),
        Some("55%")
    );

    // Click the "+" button on the SpinButton row -> fallback numeric dispatch.
    let mut found_spin_inc = None;
    for dc in &scene.draw_calls {
        if let DrawCall::Text { text, position, .. } = dc
            && text == "+"
            && position.y > 40.0
        {
            found_spin_inc = Some(Point::new(position.x + 2.0, position.y + 4.0));
        }
    }
    let inc_pt = found_spin_inc.expect("expected SpinButton '+' button draw call");
    let hit = rt
        .hit_test_with_overlays(&layout, inc_pt)
        .expect("hit SpinButton '+'");
    rt.dispatch_pointer_with_layout(
        &layout,
        Some(hit),
        ironside_core::component::PointerEvent::down(
            hit,
            (inc_pt.x, inc_pt.y),
            ironside_core::component::PointerButton::Left,
        ),
    )
    .unwrap();
    rt.update();
    assert_eq!(sync.revision(), Revision::new(2));
    assert_eq!(
        sync.snapshot()
            .semantic_tree
            .get_by_key(&SemanticKey::new("app/threads").unwrap())
            .unwrap()
            .value
            .as_deref(),
        Some("5")
    );
}
