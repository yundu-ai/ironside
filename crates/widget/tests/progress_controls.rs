use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Color, FlexLayout, LayoutMode, Style};
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::Runtime;
use ironside_widget::{CircularProgress, ProgressBar, ProgressSegment, SegmentedProgressBar};

struct ProgressShowcase;

impl Component for ProgressShowcase {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(
                ProgressBar::determinate(0.5)
                    .width(200.0)
                    .height(10.0)
                    .fill_color(Color::rgb(10, 200, 100))
                    .semantic_key(SemanticKey::new("demo/linear").unwrap())
                    .label("Download"),
            ),
            WidgetNode::component(
                ProgressBar::indeterminate(0.5)
                    .width(200.0)
                    .height(10.0)
                    .role(SemanticRole::Meter)
                    .semantic_key(SemanticKey::new("demo/indeterminate").unwrap())
                    .label("Connecting"),
            ),
            WidgetNode::component(
                SegmentedProgressBar::new(vec![
                    ProgressSegment::new(1.0),
                    ProgressSegment::new(0.5),
                    ProgressSegment::new(0.0),
                ])
                .width(304.0)
                .height(8.0)
                .gap(2.0)
                .fill_color(Color::rgb(240, 140, 20))
                .semantic_key(SemanticKey::new("demo/segments").unwrap())
                .label("Chunks"),
            ),
            WidgetNode::component(
                CircularProgress::new(0.75)
                    .size(40.0)
                    .stroke_width(4.0)
                    .semantic_key(SemanticKey::new("demo/ring").unwrap())
                    .label("Verify"),
            ),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(400.0),
            height: Some(200.0),
            ..Style::default()
        })
    }
}

#[test]
fn progress_controls_emit_expected_render_scene_geometry_and_semantics() {
    let mut rt = Runtime::new();
    rt.mount(ProgressShowcase);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(400.0, 200.0), &MonospaceTextMeasurer::default());

    let scene = SceneBuilder::build_for_runtime(&rt, &layout).unwrap();

    // Linear determinate 0.5 of 200px -> fill rect width == 100.0
    let linear_fill = scene.draw_calls.iter().find_map(|dc| match dc {
        DrawCall::Rectangle { rect, color, .. } if *color == Color::rgb(10, 200, 100) => Some(rect),
        _ => None,
    });
    assert_eq!(linear_fill.map(|r| r.width), Some(100.0));

    // Segmented progress: 3 segments in 304px with 2px gaps -> each segment track is 100px.
    // Fills for [1.0, 0.5, 0.0] -> two fill rects with widths 100.0 and 50.0.
    let mut seg_fill_widths: Vec<f32> = scene
        .draw_calls
        .iter()
        .filter_map(|dc| match dc {
            DrawCall::Rectangle { rect, color, .. } if *color == Color::rgb(240, 140, 20) => {
                Some(rect.width)
            }
            _ => None,
        })
        .collect();
    seg_fill_widths.sort_by(f32::total_cmp);
    assert_eq!(seg_fill_widths, vec![50.0, 100.0]);

    // Circular progress emits a VectorGraphic with track circle + 75% arc path.
    let ring = scene.draw_calls.iter().find_map(|dc| match dc {
        DrawCall::VectorGraphic { rect, data, .. } => Some((rect, data)),
        _ => None,
    });
    let (ring_rect, ring_data) = ring.expect("circular progress VectorGraphic");
    assert_eq!(ring_rect.width, 40.0);
    assert_eq!(ring_rect.height, 40.0);
    assert_eq!(ring_data.title, "Verify: 75%");
    assert_eq!(ring_data.primitives.len(), 2);

    // Semantic projection checks roles & values.
    let tree = rt
        .project_semantic_tree(SemanticKey::new("demo").unwrap(), "Demo")
        .unwrap()
        .unwrap();
    let linear_node = tree
        .get_by_key(&SemanticKey::new("demo/linear").unwrap())
        .unwrap();
    assert_eq!(linear_node.role, SemanticRole::Progress);
    assert_eq!(linear_node.value.as_deref(), Some("50%"));

    let indet_node = tree
        .get_by_key(&SemanticKey::new("demo/indeterminate").unwrap())
        .unwrap();
    assert_eq!(indet_node.role, SemanticRole::Meter);
    assert_eq!(indet_node.value.as_deref(), Some("indeterminate"));

    let seg_node = tree
        .get_by_key(&SemanticKey::new("demo/segments").unwrap())
        .unwrap();
    assert_eq!(seg_node.value.as_deref(), Some("50%"));

    let ring_node = tree
        .get_by_key(&SemanticKey::new("demo/ring").unwrap())
        .unwrap();
    assert_eq!(ring_node.value.as_deref(), Some("75%"));
}
