//! Showcase page builders for `ironside-gallery`, designed for zero WCAG 2.2 AA violations
//! across all light, dark, high-contrast, RTL, and Dynamic Type modes.

use ironside_core::component::{BuildContext, WidgetNode};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_widget::ergonomics::comp;
use ironside_widget::{
    Badge, Button, CodeEditor, CodeLanguage, ColumnPin, DockWorkspace, PinnedColumnDef,
    PinnedVirtualTable, ProgressBar, Slider, Sparkline, StreamingMarkdownView, StyledNode, Switch,
    TextInput, Tone, col, current_theme_tokens, row, text,
};

use super::state::{GallerySection, GalleryState};

pub(super) fn build_section_page(
    section: GallerySection,
    state: &GalleryState,
    _ctx: &mut BuildContext,
) -> WidgetNode {
    match section {
        GallerySection::Overview => build_overview(state),
        GallerySection::FormsAndInputs => build_forms(state),
        GallerySection::DataAndDock => build_data_and_dock(state),
        GallerySection::StreamingAndCharts => build_streaming_and_charts(state),
        GallerySection::AccessibilityInspector => build_a11y_inspector(state),
    }
}

fn build_overview(state: &GalleryState) -> WidgetNode {
    let tokens = current_theme_tokens();
    let dir = state.layout_direction();
    let open_sheet = state.sheet_open;

    let hero = col([
        text("Ironside Component Gallery").title_md(),
        text("Pure-native six-platform UI showcase with live theme, RTL, Dynamic Type, high-contrast, reduced-motion, ViewportClass, Semantic Tree, and WCAG 2.2 AA inspection.")
            .text_color(tokens.text_primary)
            .text_size(14.0),
        row([
            comp(Badge::new("Zero WebView").tone(Tone::Info)),
            comp(Badge::new("WCAG 2.2 AA").tone(Tone::Success)),
            comp(Badge::new("120Hz Native").tone(Tone::Neutral)),
        ])
        .gap(8.0),
        comp(
            Button::new("Open Adaptive Sheet")
                .semantic_key(SemanticKey::new("gallery/open_sheet").unwrap())
                .on_click(move || open_sheet.set(true)),
        ),
    ])
    .panel()
    .p(16.0)
    .gap(10.0)
    .direction(dir);

    let progress_card = col([
        text("Progress & Feedback").title_md(),
        comp(ProgressBar::determinate(0.78).width(260.0)),
    ])
    .panel()
    .p(16.0)
    .gap(8.0);

    col([hero, progress_card]).gap(12.0)
}

fn build_forms(state: &GalleryState) -> WidgetNode {
    let dir = state.layout_direction();
    col([
        text("Forms, Glyph-Accurate Input & CodeEditor").title_md(),
        comp(
            Switch::new("Enable High-Contrast Preview", state.switch_on)
                .semantic_key(SemanticKey::new("gallery/sample_switch").unwrap()),
        ),
        comp(
            Slider::new(state.slider_val, 0.0, 100.0)
                .width(240.0)
                .direction(dir)
                .semantic_key(SemanticKey::new("gallery/sample_slider").unwrap())
                .label("Intensity"),
        ),
        comp(
            TextInput::new(state.text_editor)
                .placeholder("Type proportional, CJK, or Emoji text")
                .semantic_key(SemanticKey::new("gallery/sample_input").unwrap())
                .label("Sample Input"),
        ),
        comp(
            CodeEditor::new(state.code_editor)
                .language(CodeLanguage::Rust)
                .height(120.0)
                .semantic_key(SemanticKey::new("gallery/sample_code").unwrap())
                .label("Sample Code Editor"),
        ),
    ])
    .panel()
    .p(16.0)
    .gap(10.0)
}

fn build_data_and_dock(state: &GalleryState) -> WidgetNode {
    let cols = vec![
        PinnedColumnDef::new("id", "ID", 64.0).pin(ColumnPin::Left),
        PinnedColumnDef::new("crate", "Crate", 140.0),
        PinnedColumnDef::new("tier", "SemVer Tier", 110.0),
        PinnedColumnDef::new("status", "Status", 90.0).pin(ColumnPin::Right),
    ];
    let table = comp(PinnedVirtualTable::new(
        cols,
        200,
        32.0,
        440.0,
        160.0,
        state.table_scroll_x,
        state.table_scroll_y,
        state.selection,
        |r, c| match c {
            0 => format!("#{r}"),
            1 => format!("ironside-mod-{r}"),
            2 => "Tier 1".to_string(),
            _ => "Ready".to_string(),
        },
    ));

    let dock = comp(DockWorkspace::new(state.dock, |panel_id, _| {
        text(format!("Docked panel: {panel_id}")).body()
    }))
    .h(140.0);

    col([
        text("Pinned Dual-Axis Virtual Table & DockLayout").title_md(),
        table,
        dock,
    ])
    .panel()
    .p(16.0)
    .gap(10.0)
}

fn build_streaming_and_charts(state: &GalleryState) -> WidgetNode {
    let copied = state.last_copied_code;
    let approved = state.inline_approved;
    let is_approved = approved.get();

    let md_view = comp(
        StreamingMarkdownView::new(state.markdown)
            .on_copy_code(move |code| copied.set(code.to_string()))
            .slot_renderer(move |slot_id, _| {
                let label = if is_approved {
                    format!("Approved ({slot_id})")
                } else {
                    format!("Approve ({slot_id})")
                };
                comp(
                    Button::new(label)
                        .semantic_key(SemanticKey::new("gallery/inline_approval").unwrap())
                        .on_click(approved.setter(true)),
                )
            }),
    );

    let spark = comp(
        Sparkline::new(vec![12.0, 28.0, 24.0, 45.0, 62.0])
            .width(240.0)
            .height(48.0),
    );

    col([
        text("AI Streaming Markdown & Vector Charts").title_md(),
        md_view,
        spark,
    ])
    .panel()
    .p(16.0)
    .gap(10.0)
}

fn build_a11y_inspector(state: &GalleryState) -> WidgetNode {
    let prefs = state.accessibility_preferences();
    let env = state.viewport_environment();
    let summary = format!(
        "Theme={:?} | Direction={:?} | FontScale={:.1}x | HighContrast={} | ReducedMotion={} | Viewport={:?} | Modality={:?}",
        state.theme_mode(),
        state.layout_direction(),
        prefs.clamped_font_scale(),
        prefs.high_contrast,
        prefs.reduced_motion,
        env.viewport_class,
        env.input_modality
    );
    col([
        text("Semantic Tree & WCAG 2.2 AA Inspector").title_md(),
        text(summary).body().semantic(
            SemanticKey::new("gallery/inspector/summary").unwrap(),
            SemanticRole::Status,
            "Gallery Inspector Summary",
        ),
    ])
    .panel()
    .p(16.0)
    .gap(8.0)
}
