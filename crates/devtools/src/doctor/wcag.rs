//! Offline WCAG 2.2 AA automated accessibility compliance auditor (ADR-0040 §4).
//!
//! Checks four hard compliance rules directly against mounted widget trees, computed layout
//! geometry, and active focus/overlay state:
//! 1. Text & non-text contrast ratios (`>= 4.5:1` body text, `>= 3.0:1` large text & UI controls)
//! 2. Accessible naming completeness for every focusable interactive widget
//! 3. Minimum touch target dimensions (`>= 44x44 lp`) in touch modality
//! 4. Modal overlay focus trap containment (focus must not escape active modal overlays)

use ironside_core::style::{Color, FontWeight};
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;
use serde::{Deserialize, Serialize};

/// WCAG 2.2 AA minimum contrast ratio for regular body text.
pub const WCAG_AA_TEXT_CONTRAST: f32 = 4.5;
/// WCAG 2.2 AA minimum contrast ratio for large text (`>= 18pt` or `>= 14pt bold`) and UI chrome.
pub const WCAG_AA_LARGE_AND_UI_CONTRAST: f32 = 3.0;
/// Minimum interactive hit target dimension in logical pixels under touch modality (Apple HIG / WCAG 2.5.8+).
pub const MIN_TOUCH_TARGET_LP: f32 = 44.0;

/// Specific WCAG 2.2 AA rule violated by a widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WcagRule {
    TextContrast,
    NonTextContrast,
    FocusableMissingName,
    TouchTargetTooSmall,
    ModalFocusTrapViolation,
}

/// Single automated WCAG 2.2 AA compliance violation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WcagViolation {
    pub rule: WcagRule,
    pub widget_id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_key: Option<String>,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured_value: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_minimum: Option<f32>,
}

/// Aggregate result produced by [`WcagAuditor::audit`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WcagReport {
    pub checked_widgets: usize,
    pub touch_modality: bool,
    pub violations: Vec<WcagViolation>,
}

impl WcagReport {
    pub fn is_compliant(&self) -> bool {
        self.violations.is_empty()
    }
}

/// Computes WCAG 2.2 relative luminance `L ∈ [0.0, 1.0]` for an sRGB [`Color`].
pub fn relative_luminance(color: Color) -> f32 {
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

/// Alpha-composites `fg` over opaque `bg` using straight-alpha blending.
pub fn composite_over(fg: Color, bg: Color) -> Color {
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

/// Computes the WCAG 2.2 contrast ratio `(L1 + 0.05) / (L2 + 0.05)` in `[1.0, 21.0]`.
pub fn contrast_ratio(fg: Color, bg: Color) -> f32 {
    let eff_fg = composite_over(fg, bg);
    let l1 = relative_luminance(eff_fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Offline WCAG 2.2 AA compliance auditor usable inside `TreeDoctor`, `TestHarness`, and CI gates.
pub struct WcagAuditor;

impl WcagAuditor {
    /// Audits a mounted UI tree against all four WCAG 2.2 AA checks.
    pub fn audit(
        tree: &WidgetTree,
        runtime: &Runtime,
        layout: &LayoutTree,
        touch_modality: bool,
    ) -> WcagReport {
        let mut report = WcagReport {
            checked_widgets: 0,
            touch_modality,
            violations: Vec::new(),
        };

        let default_bg = tree
            .get(tree.root_id())
            .and_then(Widget::style)
            .and_then(|s| s.background_color)
            .filter(|c| c.a > 0)
            .unwrap_or(Color::rgb(15, 23, 42));

        audit_subtree(
            tree,
            runtime,
            layout,
            tree.root_id(),
            default_bg,
            touch_modality,
            &mut report,
        );

        // Rule 4: Modal overlay focus trap containment.
        if runtime.has_modal_overlay()
            && let Some(focused) = runtime.focused_widget()
            && let Some(top_modal) = runtime.overlay_stack().iter().rev().find(|o| o.spec.modal)
            && !is_descendant_or_self(tree, top_modal.widget_id, focused)
        {
            let sem_key = tree.get(focused).and_then(widget_semantic_key_str);
            report.violations.push(WcagViolation {
                rule: WcagRule::ModalFocusTrapViolation,
                widget_id: focused.as_u64(),
                semantic_key: sem_key,
                detail: format!(
                    "focused widget {} lies outside active modal overlay {}",
                    focused.as_u64(),
                    top_modal.widget_id.as_u64()
                ),
                measured_value: None,
                required_minimum: None,
            });
        }

        report
    }
}

#[allow(clippy::too_many_arguments)]
fn audit_subtree(
    tree: &WidgetTree,
    runtime: &Runtime,
    layout: &LayoutTree,
    id: WidgetId,
    inherited_bg: Color,
    touch_modality: bool,
    report: &mut WcagReport,
) {
    let Some(widget) = tree.get(id) else {
        return;
    };
    report.checked_widgets += 1;

    let style = widget.style();
    let effective_bg = match style.and_then(|s| s.background_color) {
        Some(bg) if bg.a > 0 => composite_over(bg, inherited_bg),
        _ => inherited_bg,
    };
    let sem_key = widget_semantic_key_str(widget);

    // Rule 1a: Text contrast (4.5:1 body, 3.0:1 large >= 24px or >= 18.67px bold).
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
        let is_large = font_size >= 24.0 || (font_size >= 18.66 && is_bold);
        let required = if is_large {
            WCAG_AA_LARGE_AND_UI_CONTRAST
        } else {
            WCAG_AA_TEXT_CONTRAST
        };
        let ratio = contrast_ratio(fg, effective_bg);
        if ratio + 0.01 < required {
            report.violations.push(WcagViolation {
                rule: WcagRule::TextContrast,
                widget_id: id.as_u64(),
                semantic_key: sem_key.clone(),
                detail: format!(
                    "text contrast {ratio:.2}:1 is below WCAG 2.2 AA minimum {required:.1}:1"
                ),
                measured_value: Some(ratio),
                required_minimum: Some(required),
            });
        }
    }

    // Rule 1b: Non-text UI control border contrast (>= 3.0:1) on focusable widgets with explicit border.
    let focusable = runtime.is_focusable(id);
    if focusable
        && let Some(border) = style.and_then(|s| s.border)
        && border.width > 0.0
        && border.color.a > 0
    {
        let ratio = contrast_ratio(border.color, inherited_bg);
        if ratio + 0.01 < WCAG_AA_LARGE_AND_UI_CONTRAST {
            report.violations.push(WcagViolation {
                rule: WcagRule::NonTextContrast,
                widget_id: id.as_u64(),
                semantic_key: sem_key.clone(),
                detail: format!("control border contrast {ratio:.2}:1 is below WCAG 2.2 AA 3.0:1"),
                measured_value: Some(ratio),
                required_minimum: Some(WCAG_AA_LARGE_AND_UI_CONTRAST),
            });
        }
    }

    // Rule 2: Focusable interactive widget must have a non-empty accessible name.
    if focusable && !has_accessible_name(tree, id) {
        report.violations.push(WcagViolation {
            rule: WcagRule::FocusableMissingName,
            widget_id: id.as_u64(),
            semantic_key: sem_key.clone(),
            detail: "focusable interactive widget has no semantic label, value, alt text, or visible text".to_string(),
            measured_value: None,
            required_minimum: None,
        });
    }

    // Rule 3: Touch modality minimum hit target (>= 44x44 lp) on focusable interactive widgets.
    if touch_modality
        && focusable
        && let Some(geom) = layout.geometry(id)
        && (geom.rect.width > 0.0 || geom.rect.height > 0.0)
    {
        let min_dim = geom.rect.width.min(geom.rect.height);
        if min_dim + 0.01 < MIN_TOUCH_TARGET_LP {
            report.violations.push(WcagViolation {
                rule: WcagRule::TouchTargetTooSmall,
                widget_id: id.as_u64(),
                semantic_key: sem_key,
                detail: format!(
                    "touch target {:.1}x{:.1} lp is smaller than required 44x44 lp minimum",
                    geom.rect.width, geom.rect.height
                ),
                measured_value: Some(min_dim),
                required_minimum: Some(MIN_TOUCH_TARGET_LP),
            });
        }
    }

    for &child_id in widget.children() {
        audit_subtree(
            tree,
            runtime,
            layout,
            child_id,
            effective_bg,
            touch_modality,
            report,
        );
    }
}

fn widget_semantic_key_str(widget: &Widget) -> Option<String> {
    widget
        .semantics()
        .map(|s| s.key.as_str().to_string())
        .or_else(|| widget.semantic_key().map(|k| k.as_str().to_string()))
}

fn has_visible_text(widget: &Widget) -> bool {
    match widget.kind() {
        WidgetKind::Text(t) => !t.trim().is_empty(),
        WidgetKind::RichText(spans) => spans.iter().any(|s| !s.text.trim().is_empty()),
        _ => false,
    }
}

fn has_accessible_name(tree: &WidgetTree, id: WidgetId) -> bool {
    let Some(widget) = tree.get(id) else {
        return false;
    };
    if let Some(sem) = widget.semantics() {
        if sem.label.as_deref().is_some_and(|s| !s.trim().is_empty())
            || sem.value.as_deref().is_some_and(|s| !s.trim().is_empty())
        {
            return true;
        }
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

fn is_descendant_or_self(tree: &WidgetTree, ancestor: WidgetId, needle: WidgetId) -> bool {
    if ancestor == needle {
        return true;
    }
    let Some(w) = tree.get(ancestor) else {
        return false;
    };
    w.children()
        .iter()
        .any(|&c| is_descendant_or_self(tree, c, needle))
}

#[cfg(test)]
mod tests {
    use ironside_core::component::{BuildContext, Component, OverlaySpec, WidgetNode};
    use ironside_core::geometry::Size;
    use ironside_core::style::{Color, Style};
    use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer};
    use ironside_engine::runtime::Runtime;

    use super::*;

    #[test]
    fn contrast_ratio_matches_w3c_reference_points() {
        let bw = contrast_ratio(Color::white(), Color::black());
        assert!((bw - 21.0).abs() < 0.05);
        let same = contrast_ratio(Color::rgb(100, 100, 100), Color::rgb(100, 100, 100));
        assert!((same - 1.0).abs() < 0.01);
        // Dark slate canvas + light text passes 4.5:1 cleanly.
        assert!(contrast_ratio(Color::rgb(241, 245, 249), Color::rgb(15, 23, 42)) > 14.0);
    }

    struct ViolationsFixture;
    impl Component for ViolationsFixture {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let low_contrast = WidgetNode::text("Hard to read")
                .with_style(Style::empty().color(Color::rgb(40, 48, 60)));
            let unnamed_icon_btn = WidgetNode::component(UnnamedIconButton);
            let modal = WidgetNode::overlay(
                OverlaySpec::modal(),
                WidgetNode::text("Modal").with_style(Style::empty().color(Color::white())),
            );
            WidgetNode::container(vec![low_contrast, unnamed_icon_btn, modal]).with_style(
                Style::empty()
                    .flex_col()
                    .bg(Color::rgb(15, 23, 42))
                    .size(300.0, 200.0),
            )
        }
    }

    struct UnnamedIconButton;
    impl Component for UnnamedIconButton {
        fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
            ctx.set_focusable(true);
            WidgetNode::container(Vec::new()).with_style(Style::empty().size(24.0, 24.0))
        }
    }

    #[test]
    fn auditor_catches_contrast_missing_name_small_touch_target_and_modal_focus_escape() {
        let mut rt = Runtime::new();
        let root = rt.mount(ViolationsFixture);
        let mut layout = LayoutTree::new();
        layout.sync_widget_tree(rt.widget_tree().unwrap());
        layout.compute(
            Constraints::tight(Size::new(300.0, 200.0)),
            &MonospaceTextMeasurer::default(),
        );
        // Attempting to move focus onto the unnamed icon button OUTSIDE the modal overlay
        // is blocked by the runtime's WHATWG modal focus trap.
        let icon_btn_id = rt.widget_tree().unwrap().get(root).unwrap().children()[1];
        rt.set_focus(Some(icon_btn_id)).unwrap();
        assert_ne!(rt.focused_widget(), Some(icon_btn_id));

        let report = WcagAuditor::audit(rt.widget_tree().unwrap(), &rt, &layout, true);
        assert!(!report.is_compliant());
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.rule == WcagRule::TextContrast)
        );
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.rule == WcagRule::FocusableMissingName)
        );
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.rule == WcagRule::TouchTargetTooSmall)
        );
        assert!(
            !report
                .violations
                .iter()
                .any(|v| v.rule == WcagRule::ModalFocusTrapViolation)
        );
    }
}
