use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Rect, Size};
use ironside_core::scene::DrawCall;
use ironside_core::style::{
    Border, BorderSides, BorderStyle, BoxShadow, Color, CornerRadii, GridLayout, GridTrack,
    LayoutMode, LinearGradient, Style,
};
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::Runtime;

struct GridAndVisualsDemo;

impl Component for GridAndVisualsDemo {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let cell = || {
            WidgetNode::container(vec![]).with_style(Style {
                background_color: Some(Color::rgb(30, 40, 50)),
                ..Style::default()
            })
        };

        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(Style {
                background_gradient: Some(LinearGradient {
                    angle_deg: 90.0,
                    start: Color::rgb(10, 20, 30),
                    end: Color::rgb(100, 120, 140),
                }),
                box_shadow: Some(BoxShadow {
                    offset_x: 2.0,
                    offset_y: 4.0,
                    blur_radius: 6.0,
                    spread_radius: 1.0,
                    color: Color::rgba(0, 0, 0, 120),
                }),
                corner_radii: Some(CornerRadii {
                    top_left: 8.0,
                    top_right: 4.0,
                    bottom_right: 2.0,
                    bottom_left: 0.0,
                }),
                border_sides: Some(BorderSides {
                    top: Some(Border {
                        width: 2.0,
                        color: Color::rgb(255, 0, 0),
                        style: BorderStyle::Solid,
                    }),
                    bottom: Some(Border {
                        width: 3.0,
                        color: Color::rgb(0, 255, 0),
                        style: BorderStyle::Solid,
                    }),
                    ..BorderSides::default()
                }),
                ..Style::default()
            }),
            cell(),
            cell(),
            cell(),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Grid(GridLayout {
                columns: vec![GridTrack::Px(100.0), GridTrack::Fr(1.0)],
                rows: vec![GridTrack::Px(40.0), GridTrack::Px(60.0)],
                column_gap: 10.0,
                row_gap: 5.0,
            })),
            width: Some(310.0),
            height: Some(105.0),
            ..Style::default()
        })
    }
}

#[test]
fn grid_layout_and_box_visuals_map_to_taffy_and_render_scene() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(GridAndVisualsDemo);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(310.0, 105.0), &MonospaceTextMeasurer::default());

    let children = rt.get_widget(root_id).unwrap().children();
    // 310px total - 10px col gap - 100px col 0 = 200px col 1.
    assert_eq!(
        layout.geometry(children[0]).unwrap().rect,
        Rect::new(0.0, 0.0, 100.0, 40.0)
    );
    assert_eq!(
        layout.geometry(children[1]).unwrap().rect,
        Rect::new(110.0, 0.0, 200.0, 40.0)
    );
    assert_eq!(
        layout.geometry(children[2]).unwrap().rect,
        Rect::new(0.0, 45.0, 100.0, 60.0)
    );
    assert_eq!(
        layout.geometry(children[3]).unwrap().rect,
        Rect::new(110.0, 45.0, 200.0, 60.0)
    );

    let scene = SceneBuilder::build_for_runtime(&rt, &layout).unwrap();
    assert!(scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::BoxShadow { corner_radius, .. } if (*corner_radius - 8.0).abs() < 1e-4
    )));
    assert!(scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::GradientRect { rect, .. } if rect.width == 100.0 && rect.height == 40.0
    )));
    // Per-side top border (red, height 2) and bottom border (green, height 3)
    assert!(scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Rectangle { rect, color, .. }
            if *color == Color::rgb(255, 0, 0) && rect.height == 2.0 && rect.y == 0.0
    )));
    assert!(scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Rectangle { rect, color, .. }
            if *color == Color::rgb(0, 255, 0) && rect.height == 3.0 && rect.y == 37.0
    )));
}
