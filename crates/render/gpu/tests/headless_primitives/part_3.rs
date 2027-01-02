use super::*;

#[test]
fn headless_gpu_intersects_nested_rounded_clips_with_independent_four_corner_radii() {
    use ironside_core::style::CornerRadii;

    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();

    // Outer clip: rounded ONLY at top-left (30px).
    let outer_idx = scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(10.0, 10.0, 100.0, 100.0),
        corner_radius: 0.0,
    }));
    scene.set_corner_radii(
        outer_idx,
        CornerRadii {
            top_left: 30.0,
            top_right: 0.0,
            bottom_right: 0.0,
            bottom_left: 0.0,
        },
    );

    // Intermediate rectangular clip: must NOT clobber the parent's rounded top-left clip!
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(10.0, 10.0, 100.0, 100.0),
        corner_radius: 0.0,
    }));

    // Inner clip: rounded ONLY at bottom-right (30px).
    let inner_idx = scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(10.0, 10.0, 100.0, 100.0),
        corner_radius: 0.0,
    }));
    scene.set_corner_radii(
        inner_idx,
        CornerRadii {
            top_left: 0.0,
            top_right: 0.0,
            bottom_right: 30.0,
            bottom_left: 0.0,
        },
    );

    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 10.0, 100.0, 100.0),
        color: Color::rgb(40, 210, 220),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::PopClip);
    scene.add_draw_call(DrawCall::PopClip);

    // Back under outer-only clip: draw a small red marker in bottom-right to prove inner clip popped
    // while outer top-left clip remains active.
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(98.0, 98.0, 12.0, 12.0),
        color: Color::rgb(230, 50, 50),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::PopClip);

    let frame = renderer
        .render_to_rgba(&scene, Size::new(120.0, 120.0), 1.0)
        .expect("render nested rounded clips");

    assert_rgba_near(
        frame.pixel(60, 60),
        [40, 210, 220, 255],
        2,
        "nested interior",
    );
    assert_eq!(
        frame.pixel(14, 14)[3],
        0,
        "outer rounded top-left clip must survive nested rectangular + inner rounded clips"
    );
    // Inside inner clip, cyan was cut at (105, 105) and then red marker drew there after inner PopClip!
    assert_rgba_near(
        frame.pixel(105, 105),
        [230, 50, 50, 255],
        2,
        "bottom-right restored after inner PopClip",
    );
    // Just outside the red marker (96, 106) is still inside the inner bottom-right rounded cut:
    // dist from bottom-right corner circle center (80, 80) to (96, 106) = sqrt(16^2+26^2) ≈ 30.53 > 30.
    assert_eq!(
        frame.pixel(96, 106)[3],
        0,
        "inner bottom-right rounded clip must cut cyan child"
    );
    assert_rgba_near(
        frame.pixel(106, 14),
        [40, 210, 220, 255],
        2,
        "unrounded top-right corner stays sharp",
    );
    assert_rgba_near(
        frame.pixel(14, 106),
        [40, 210, 220, 255],
        2,
        "unrounded bottom-left corner stays sharp",
    );
}
