//! Regression tests proving that `LayoutTree::compute_overlays` measures multi-style
//! `WidgetKind::RichText` nodes via `TextMeasurer::measure_rich_text`, matching main-tree
//! layout geometry 1:1 under narrow viewport wrapping constraints (ADR-0053).

use ironside_core::component::{BuildContext, Component, OverlaySpec, WidgetNode, WidgetSemantics};
use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::rich_text::{TextSpan, rich_text_plain};
use ironside_core::scene::DrawCall;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Color, FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_core::types::WidgetId;
use ironside_engine::layout::{Constraints, LayoutTree, SceneBuilder, TextMeasurer};
use ironside_engine::runtime::Runtime;

/// Span-aware deterministic measurer whose `measure_rich_text` respects per-span `font_size`,
/// `bold`, and `monospace` glyph widths + line heights, producing significantly taller/wider
/// wrapped geometry than plain `measure`.
struct RichSpanAwareMeasurer {
    scale: f32,
}

impl RichSpanAwareMeasurer {
    const fn new(scale: f32) -> Self {
        Self { scale }
    }

    fn base_font_size(&self, style: Option<&Style>) -> f32 {
        style
            .and_then(|s| s.font_size)
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(14.0)
            * self.scale
    }
}

impl TextMeasurer for RichSpanAwareMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(u64::from(self.scale.to_bits()) ^ 0x51A4_BEEF)
    }

    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        if text.is_empty() {
            return Size::zero();
        }
        let fs = self.base_font_size(style);
        let char_w = fs * 0.5;
        let line_h = fs * 1.3;
        let limit = max_width.filter(|w| w.is_finite()).map(|w| w.max(char_w));
        let mut cur_w = 0.0_f32;
        let mut max_w = 0.0_f32;
        let mut lines = 1usize;
        for ch in text.chars() {
            if ch == '\n' {
                max_w = max_w.max(cur_w);
                cur_w = 0.0;
                lines += 1;
                continue;
            }
            if let Some(lim) = limit
                && cur_w > 0.0
                && cur_w + char_w > lim
            {
                max_w = max_w.max(cur_w);
                cur_w = 0.0;
                lines += 1;
            }
            cur_w += char_w;
        }
        max_w = max_w.max(cur_w);
        Size::new(max_w, lines as f32 * line_h)
    }

    fn measure_rich_text(
        &self,
        spans: &[TextSpan],
        style: Option<&Style>,
        max_width: Option<f32>,
    ) -> Size<f32> {
        let base_fs = self.base_font_size(style);
        let limit = max_width.filter(|w| w.is_finite()).map(|w| w.max(1.0));
        let mut cur_w = 0.0_f32;
        let mut cur_h = 0.0_f32;
        let mut max_w = 0.0_f32;
        let mut total_h = 0.0_f32;
        let mut any_char = false;

        for span in spans {
            let span_fs = span
                .style
                .font_size
                .filter(|v| v.is_finite() && *v > 0.0)
                .map_or(base_fs, |fs| fs * self.scale);
            let weight_mul = if span.style.bold { 1.25 } else { 1.0 };
            let mono_mul = if span.style.monospace { 1.35 } else { 1.0 };
            let char_w = span_fs * 0.5 * weight_mul * mono_mul;
            let line_h = span_fs * 1.45;

            for ch in span.text.chars() {
                any_char = true;
                if ch == '\n' {
                    max_w = max_w.max(cur_w);
                    total_h += cur_h.max(line_h);
                    cur_w = 0.0;
                    cur_h = 0.0;
                    continue;
                }
                if let Some(lim) = limit
                    && cur_w > 0.0
                    && cur_w + char_w > lim
                {
                    max_w = max_w.max(cur_w);
                    total_h += cur_h.max(line_h);
                    cur_w = 0.0;
                    cur_h = 0.0;
                }
                cur_w += char_w;
                cur_h = cur_h.max(line_h);
            }
        }
        if !any_char {
            return Size::zero();
        }
        max_w = max_w.max(cur_w);
        total_h += cur_h;
        Size::new(max_w, total_h)
    }
}

fn sample_rich_spans() -> Vec<TextSpan> {
    vec![
        TextSpan::plain("ALERT ").bold().font_size(22.0),
        TextSpan::plain("Deploy "),
        TextSpan::plain("v0.6.0-rc1")
            .monospace()
            .bold()
            .font_size(18.0),
        TextSpan::plain(" requires approval in narrow drawer ").italic(),
        TextSpan::plain("SHA=deadbeef42")
            .monospace()
            .bold()
            .font_size(16.0),
    ]
}

fn rich_text_column(rich_key: &str, sibling_key: &str, sibling_color: Color) -> WidgetNode {
    let rich = WidgetNode::rich_text(sample_rich_spans())
        .semantics(WidgetSemantics::new(
            SemanticKey::new(rich_key).unwrap(),
            SemanticRole::Paragraph,
        ))
        .with_style(Style {
            font_size: Some(14.0),
            ..Style::default()
        });
    let sibling = WidgetNode::container(vec![])
        .semantics(WidgetSemantics::new(
            SemanticKey::new(sibling_key).unwrap(),
            SemanticRole::Region,
        ))
        .with_style(Style {
            width: Some(160.0),
            height: Some(24.0),
            background_color: Some(sibling_color),
            ..Style::default()
        });

    WidgetNode::container(vec![rich, sibling]).with_style(Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Column,
            gap: 8.0,
            ..FlexLayout::default()
        })),
        width: Some(180.0),
        ..Style::default()
    })
}

struct MainAndOverlayRichTextApp;

impl Component for MainAndOverlayRichTextApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let main_col = rich_text_column("main/rich", "main/sibling", Color::rgb(40, 120, 200));
        let modal_col = rich_text_column("modal/rich", "modal/sibling", Color::rgb(200, 80, 40));
        let drawer_col = rich_text_column("drawer/rich", "drawer/sibling", Color::rgb(40, 180, 90));

        WidgetNode::container(vec![
            main_col,
            WidgetNode::overlay(OverlaySpec::modal(), modal_col),
            WidgetNode::overlay(OverlaySpec::menu(Point::new(12.0, 12.0)), drawer_col),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(220.0),
            height: Some(480.0),
            ..Style::default()
        })
    }
}

fn find_widget_by_key(rt: &Runtime, key: &str) -> WidgetId {
    let tree = rt.widget_tree().expect("mounted widget tree");
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let w = tree.get(id).expect("widget exists");
        if w.semantics().is_some_and(|s| s.key.as_str() == key) {
            return id;
        }
        stack.extend_from_slice(w.children());
    }
    panic!("missing widget with semantic key `{key}`");
}

fn rect_of(rt: &Runtime, layout: &LayoutTree, key: &str) -> Rect<f32> {
    let id = find_widget_by_key(rt, key);
    layout
        .geometry(id)
        .unwrap_or_else(|| panic!("missing computed geometry for `{key}`"))
        .rect
}

#[test]
fn narrow_overlay_rich_text_matches_main_tree_geometry_and_prevents_sibling_overlap() {
    let spans = sample_rich_spans();
    let plain = rich_text_plain(&spans);
    let base_style = Style {
        font_size: Some(14.0),
        ..Style::default()
    };
    let measurer = RichSpanAwareMeasurer::new(1.0);

    // Sanity check: under a 180px narrow container, rich per-span measurement diverges
    // substantially from plain measurement so a regression to `measure()` cannot hide.
    let expected_rich = measurer.measure_rich_text(&spans, Some(&base_style), Some(180.0));
    let plain_measured = measurer.measure(&plain, Some(&base_style), Some(180.0));
    assert!(
        expected_rich.height > plain_measured.height + 20.0,
        "test fixture must distinguish rich vs plain height: rich={expected_rich:?} plain={plain_measured:?}"
    );

    let mut rt = Runtime::new();
    rt.mount(MainAndOverlayRichTextApp);
    let mut layout = LayoutTree::new();
    let viewport = Constraints::tight(Size::new(220.0, 480.0));
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(viewport, &measurer);

    let main_rich = rect_of(&rt, &layout, "main/rich");
    let main_sib = rect_of(&rt, &layout, "main/sibling");
    let modal_rich = rect_of(&rt, &layout, "modal/rich");
    let modal_sib = rect_of(&rt, &layout, "modal/sibling");
    let drawer_rich = rect_of(&rt, &layout, "drawer/rich");
    let drawer_sib = rect_of(&rt, &layout, "drawer/sibling");

    assert!(
        (main_rich.height - expected_rich.height).abs() < 1e-3,
        "main tree must use measure_rich_text: main={main_rich:?} expected={expected_rich:?}"
    );
    assert!(
        (modal_rich.width - main_rich.width).abs() < 1e-3
            && (modal_rich.height - main_rich.height).abs() < 1e-3,
        "modal overlay RichText geometry diverged from main tree: modal={modal_rich:?} main={main_rich:?}"
    );
    assert!(
        (drawer_rich.width - main_rich.width).abs() < 1e-3
            && (drawer_rich.height - main_rich.height).abs() < 1e-3,
        "non-modal overlay RichText geometry diverged from main tree: drawer={drawer_rich:?} main={main_rich:?}"
    );

    // Sibling below RichText must start cleanly after the full wrapped height + 8px gap.
    let main_gap = main_sib.y - (main_rich.y + main_rich.height);
    let modal_gap = modal_sib.y - (modal_rich.y + modal_rich.height);
    let drawer_gap = drawer_sib.y - (drawer_rich.y + drawer_rich.height);
    assert!((main_gap - 8.0).abs() < 1e-3, "main_gap={main_gap}");
    assert!((modal_gap - 8.0).abs() < 1e-3, "modal_gap={modal_gap}");
    assert!((drawer_gap - 8.0).abs() < 1e-3, "drawer_gap={drawer_gap}");

    // Changing text scale (Dynamic Type) must re-measure both main and overlay RichText identically.
    let scaled_measurer = RichSpanAwareMeasurer::new(1.5);
    layout.compute(viewport, &scaled_measurer);
    let main_scaled = rect_of(&rt, &layout, "main/rich");
    let modal_scaled = rect_of(&rt, &layout, "modal/rich");
    let drawer_scaled = rect_of(&rt, &layout, "drawer/rich");
    assert!(
        main_scaled.height > main_rich.height,
        "1.5x scale must grow RichText height: before={main_rich:?} after={main_scaled:?}"
    );
    assert!(
        (modal_scaled.width - main_scaled.width).abs() < 1e-3
            && (modal_scaled.height - main_scaled.height).abs() < 1e-3,
        "scaled modal overlay diverged: modal={modal_scaled:?} main={main_scaled:?}"
    );
    assert!(
        (drawer_scaled.width - main_scaled.width).abs() < 1e-3
            && (drawer_scaled.height - main_scaled.height).abs() < 1e-3,
        "scaled drawer overlay diverged: drawer={drawer_scaled:?} main={main_scaled:?}"
    );

    // SceneBuilder emits all three RichText draw calls with identical box_width and non-overlapping sibling rects.
    let scene =
        SceneBuilder::build_for_runtime_with_measurer(&rt, &layout, &scaled_measurer).unwrap();
    let rich_calls: Vec<(Point<f32>, Option<f32>)> = scene
        .draw_calls
        .iter()
        .enumerate()
        .filter_map(|(idx, dc)| match dc {
            DrawCall::RichText { position, .. } => {
                let bw = scene.text_style_for(idx).and_then(|s| s.box_width);
                Some((*position, bw))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        rich_calls.len(),
        3,
        "expected main + modal + drawer RichText"
    );
    for &(_, bw) in &rich_calls {
        assert_eq!(bw, rich_calls[0].1);
    }
}
