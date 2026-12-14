//! POC-3 #02 集成测试：`CosmicTextMeasurer` 测量与 `GpuRenderer` 无头文字光栅化像素回归。

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Size};
use ironside_core::style::{Color, Style};
use ironside_engine::layout::{LayoutTree, Overflow, SceneBuilder, TextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_render_gpu::{CosmicTextMeasurer, GpuRenderer, HeadlessFrame};

fn count_matching_pixels(
    frame: &HeadlessFrame,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    pred: impl Fn([u8; 4]) -> bool,
) -> usize {
    let mut count = 0;
    for y in y0..y1.min(frame.height) {
        for x in x0..x1.min(frame.width) {
            if pred(frame.pixel(x, y)) {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn cosmic_text_measurer_measures_single_line_and_wraps_narrow_width() {
    let measurer = CosmicTextMeasurer::new();
    let style = Style {
        font_size: Some(16.0),
        ..Style::empty()
    };

    let single = measurer.measure("Hello Ironside GPU", Some(&style), None);
    let wrapped = measurer.measure("Hello Ironside GPU", Some(&style), Some(50.0));

    assert!(
        single.width > 50.0,
        "expected single width > 50, got {single:?}"
    );
    assert!(single.height >= 16.0);
    assert!(
        wrapped.height > single.height,
        "expected wrapped height ({}) > single height ({})",
        wrapped.height,
        single.height
    );
}

struct TextBannerPage;

impl Component for TextBannerPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("Hello Ironside 你好世界").with_style(Style {
                color: Some(Color::rgb(255, 220, 40)),
                font_size: Some(20.0),
                ..Style::empty()
            }),
            WidgetNode::container(vec![
                WidgetNode::text("ClippedVeryLongTextThatExceedsBox").with_style(Style {
                    color: Some(Color::rgb(60, 230, 120)),
                    font_size: Some(18.0),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                width: Some(60.0),
                height: Some(30.0),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            padding: Some(Insets::all(10.0)),
            background_color: Some(Color::rgb(16, 20, 28)),
            ..Style::empty()
        })
    }
}

#[test]
fn headless_gpu_renders_pipeline_text_with_color_and_clip_bounds() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(TextBannerPage);
    let tree = rt.widget_tree().expect("mounted tree");

    let measurer = CosmicTextMeasurer::new();
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    let viewport = Size::new(320.0, 120.0);
    layout.compute(viewport, &measurer);

    let scene = SceneBuilder::build(tree, &layout);
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let frame = renderer
        .render_to_rgba(&scene, viewport, 1.0)
        .expect("headless text render");

    let children = tree.get(root_id).unwrap().children();
    let banner_rect = layout.geometry(children[0]).unwrap().rect;
    let clip_rect = layout.geometry(children[1]).unwrap().rect;

    // 第一行中英文文本区域应存在明显的黄色字形像素
    let yellow_pixels = count_matching_pixels(
        &frame,
        banner_rect.x as u32,
        banner_rect.y as u32,
        (banner_rect.x + banner_rect.width).ceil() as u32,
        (banner_rect.y + banner_rect.height).ceil() as u32,
        |px| px[0] > 120 && px[1] > 100 && px[2] < 80,
    );
    assert!(
        yellow_pixels > 20,
        "expected visible yellow glyph pixels in banner, got {yellow_pixels}"
    );

    // 裁剪盒内应有绿色字形像素，且裁剪盒右侧外部绝不出现绿色像素
    let green_inside = count_matching_pixels(
        &frame,
        clip_rect.x as u32,
        clip_rect.y as u32,
        (clip_rect.x + clip_rect.width) as u32,
        (clip_rect.y + clip_rect.height) as u32,
        |px| px[1] > 110 && px[0] < 90,
    );
    let green_outside = count_matching_pixels(
        &frame,
        (clip_rect.x + clip_rect.width) as u32 + 2,
        clip_rect.y as u32,
        frame.width,
        (clip_rect.y + clip_rect.height) as u32,
        |px| px[1] > 110 && px[0] < 90,
    );
    assert!(
        green_inside > 10,
        "expected green glyph pixels inside clip box, got {green_inside}"
    );
    assert_eq!(
        green_outside, 0,
        "clipped text leaked green pixels outside clip box"
    );
}
