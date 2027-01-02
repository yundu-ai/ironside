//! Interactive `ironside-gallery` official component showcase (ADR-0038 §3).
//!
//! Launches a native GPU desktop window when a display is available, or runs a deterministic
//! headless multi-section verification pass (including real SoftwareRenderer pixel readback,
//! Semantic Tree count checks, and real WCAG 2.2 AA auditing) when `--headless-smoke`,
//! `IRONSIDE_HEADLESS=1`, or headless CI is active.

use ironside_core::geometry::Size;
#[cfg(not(feature = "debug"))]
use ironside_core::style::{Color, FontWeight};
#[cfg(not(feature = "debug"))]
use ironside_core::types::WidgetId;
#[cfg(not(feature = "debug"))]
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};
use ironside_engine::layout::SceneBuilder;
#[cfg(not(feature = "debug"))]
use ironside_engine::runtime::Runtime;
use ironside_render_software::SoftwareRenderer;
use ironside_ui::gallery::{GalleryApp, GallerySection, GalleryState};
use ironside_ui::{DesktopApp, is_headless_environment, run_window};
use serde_json::json;

fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(feature = "debug")]
fn audit_section_wcag(app: &DesktopApp) -> (usize, usize) {
    let Some(tree) = app.runtime().widget_tree() else {
        return (0, 0);
    };
    let report = ironside_ui::ironside_devtools::WcagAuditor::audit(
        tree,
        app.runtime(),
        app.layout(),
        false,
    );
    (report.checked_widgets, report.violations.len())
}

#[cfg(not(feature = "debug"))]
fn relative_luminance(color: Color) -> f32 {
    fn channel(c: u8) -> f32 {
        let s = f32::from(c) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

#[cfg(not(feature = "debug"))]
fn composite_over(fg: Color, bg: Color) -> Color {
    if fg.a == 255 {
        return fg;
    }
    let a = f32::from(fg.a) / 255.0;
    let inv = 1.0 - a;
    let blend = |f: u8, b: u8| -> u8 {
        (f32::from(f) * a + f32::from(b) * inv)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color::rgb(blend(fg.r, bg.r), blend(fg.g, bg.g), blend(fg.b, bg.b))
}

#[cfg(not(feature = "debug"))]
fn contrast_ratio(fg: Color, bg: Color) -> f32 {
    let l1 = relative_luminance(composite_over(fg, bg));
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(not(feature = "debug"))]
fn has_visible_text(widget: &Widget) -> bool {
    match widget.kind() {
        WidgetKind::Text(t) => !t.trim().is_empty(),
        WidgetKind::RichText(spans) => spans.iter().any(|s| !s.text.trim().is_empty()),
        _ => false,
    }
}

#[cfg(not(feature = "debug"))]
fn has_accessible_name(tree: &WidgetTree, id: WidgetId) -> bool {
    let Some(widget) = tree.get(id) else {
        return false;
    };
    if let Some(sem) = widget.semantics()
        && (sem.label.as_deref().is_some_and(|s| !s.trim().is_empty())
            || sem.value.as_deref().is_some_and(|s| !s.trim().is_empty()))
    {
        return true;
    }
    match widget.kind() {
        WidgetKind::Text(t) if !t.trim().is_empty() => true,
        WidgetKind::RichText(spans) if spans.iter().any(|s| !s.text.trim().is_empty()) => true,
        WidgetKind::Image {
            alt_text: Some(alt),
            ..
        } if !alt.trim().is_empty() => true,
        WidgetKind::VectorGraphic(v) if !v.title.trim().is_empty() => true,
        _ => widget
            .children()
            .iter()
            .any(|&child| has_accessible_name(tree, child)),
    }
}

#[cfg(not(feature = "debug"))]
fn is_descendant_or_self(tree: &WidgetTree, ancestor: WidgetId, needle: WidgetId) -> bool {
    if ancestor == needle {
        return true;
    }
    tree.get(ancestor).is_some_and(|w| {
        w.children()
            .iter()
            .any(|&c| is_descendant_or_self(tree, c, needle))
    })
}

#[cfg(not(feature = "debug"))]
fn audit_subtree(
    tree: &WidgetTree,
    runtime: &Runtime,
    id: WidgetId,
    inherited_bg: Color,
    checked: &mut usize,
    violations: &mut usize,
) {
    let Some(widget) = tree.get(id) else {
        return;
    };
    *checked += 1;

    let style = widget.style();
    let effective_bg = match style.and_then(|s| s.background_color) {
        Some(bg) if bg.a > 0 => composite_over(bg, inherited_bg),
        _ => inherited_bg,
    };

    if let Some(fg) = style.and_then(|s| s.color)
        && has_visible_text(widget)
        && fg.a > 0
    {
        let font_size = style.and_then(|s| s.font_size).unwrap_or(14.0);
        let is_bold = style.and_then(|s| s.font_weight).is_some_and(|w| {
            matches!(
                w,
                FontWeight::Bold | FontWeight::ExtraBold | FontWeight::Black
            )
        });
        let required = if font_size >= 24.0 || (font_size >= 18.66 && is_bold) {
            3.0
        } else {
            4.5
        };
        if contrast_ratio(fg, effective_bg) + 0.01 < required {
            *violations += 1;
        }
    }

    let focusable = runtime.is_focusable(id);
    if focusable
        && let Some(border) = style.and_then(|s| s.border)
        && border.width > 0.0
        && border.color.a > 0
        && contrast_ratio(border.color, inherited_bg) + 0.01 < 3.0
    {
        *violations += 1;
    }

    if focusable && !has_accessible_name(tree, id) {
        *violations += 1;
    }

    for &child in widget.children() {
        audit_subtree(tree, runtime, child, effective_bg, checked, violations);
    }
}

#[cfg(not(feature = "debug"))]
fn audit_section_wcag(app: &DesktopApp) -> (usize, usize) {
    let runtime = app.runtime();
    let Some(tree) = runtime.widget_tree() else {
        return (0, 0);
    };
    let default_bg = tree
        .get(tree.root_id())
        .and_then(Widget::style)
        .and_then(|s| s.background_color)
        .filter(|c| c.a > 0)
        .unwrap_or(Color::rgb(15, 23, 42));

    let mut checked = 0;
    let mut violations = 0;
    audit_subtree(
        tree,
        runtime,
        tree.root_id(),
        default_bg,
        &mut checked,
        &mut violations,
    );

    if runtime.has_modal_overlay()
        && let Some(focused) = runtime.focused_widget()
        && let Some(top_modal) = runtime.overlay_stack().iter().rev().find(|o| o.spec.modal)
        && !is_descendant_or_self(tree, top_modal.widget_id, focused)
    {
        violations += 1;
    }
    (checked, violations)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let force_headless = args.iter().any(|a| a == "--headless-smoke");
    let json_mode = args.iter().any(|a| a == "--json");

    if !force_headless && !is_headless_environment() {
        run_window("Ironside Component Gallery", 1120, 760, GalleryApp::new()).unwrap();
        return;
    }

    let size = Size::new(1120.0, 760.0);
    let mut sw = SoftwareRenderer::new();
    let mut total_draw_calls = 0usize;
    let mut total_non_zero_pixels = 0usize;
    let mut total_semantic_nodes = 0usize;
    let mut total_wcag_checked = 0usize;
    let mut total_wcag_violations = 0usize;
    let mut sections = Vec::new();

    for &section in GallerySection::ALL {
        let state = GalleryState::new();
        state.active_section.set(section.id().to_string());
        let app = DesktopApp::new(GalleryApp::with_state(state), size, 1.0);
        let scene = SceneBuilder::build_for_runtime(app.runtime(), app.layout())
            .expect("build gallery scene");
        total_draw_calls += scene.draw_calls.len();
        let frame = sw
            .render_to_rgba(&scene, size, 1.0)
            .expect("render gallery section");
        let nz = frame.pixels.chunks_exact(4).filter(|p| p[3] > 0).count();
        total_non_zero_pixels += nz;
        if let Some(tree) = app.runtime().widget_tree() {
            let mut stack = vec![tree.root_id()];
            while let Some(id) = stack.pop() {
                if let Some(w) = tree.get(id) {
                    if w.semantics().is_some() {
                        total_semantic_nodes += 1;
                    }
                    stack.extend_from_slice(w.children());
                }
            }
        }
        let (wcag_checked, wcag_violations) = audit_section_wcag(&app);
        total_wcag_checked += wcag_checked;
        total_wcag_violations += wcag_violations;

        sections.push(json!({
            "section": section.id(),
            "draw_calls": scene.draw_calls.len(),
            "non_zero_pixels": nz,
            "fnv1a_hash": fnv1a_bytes(&frame.pixels),
            "wcag_checked_widgets": wcag_checked,
            "wcag_violations": wcag_violations,
        }));
    }

    if json_mode {
        println!(
            "{}",
            json!({
                "ok": total_wcag_violations == 0,
                "sections_rendered": sections.len(),
                "total_draw_calls": total_draw_calls,
                "total_non_zero_pixels": total_non_zero_pixels,
                "total_semantic_nodes": total_semantic_nodes,
                "wcag_checked_widgets": total_wcag_checked,
                "wcag_violations": total_wcag_violations,
                "sections": sections,
            })
        );
    } else {
        println!(
            "ironside-gallery headless verified: {} sections, {} total draw calls, {} non-zero pixels, {} semantic nodes, {} WCAG checked, {} WCAG violations",
            sections.len(),
            total_draw_calls,
            total_non_zero_pixels,
            total_semantic_nodes,
            total_wcag_checked,
            total_wcag_violations
        );
    }
}
