//! Headless UI tree snapshot capture and automated layout/focus/accessibility diagnostics.

use std::collections::{BTreeMap, HashMap, HashSet};

use ironside_core::geometry::Size;
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;
use serde::{Deserialize, Serialize};

/// Pure serde-serializable snapshot of a single widget node for headless inspection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiNodeSnapshot {
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<u64>,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<[f32; 4]>,
    pub focusable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub has_event_handlers: bool,
    pub visible: bool,
}

/// Complete headless UI snapshot combining widget tree, layout bounds, focus, hover, and overlays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiDebugSnapshot {
    pub viewport: [f32; 2],
    pub widget_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused_widget: Option<u64>,
    #[serde(default)]
    pub hovered_widgets: Vec<u64>,
    pub overlay_count: usize,
    pub nodes: Vec<UiNodeSnapshot>,
}

/// Diagnostic finding severity reported by [`TreeDoctor`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoctorSeverity {
    Info,
    Warn,
    Error,
}

/// Single automated layout, focus, or accessibility diagnostic finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorFinding {
    pub code: String,
    pub severity: DoctorSeverity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widget_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_key: Option<String>,
    pub summary: String,
    pub suggestion: String,
}

fn widget_kind_label(kind: &WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Empty => "Empty",
        WidgetKind::Text(_) => "Text",
        WidgetKind::RichText(_) => "RichText",
        WidgetKind::Container => "Container",
        WidgetKind::Placeholder { .. } => "Placeholder",
        WidgetKind::Image { .. } => "Image",
        WidgetKind::VectorGraphic(_) => "VectorGraphic",
        WidgetKind::Component => "Component",
        WidgetKind::Overlay(_) => "Overlay",
    }
}

fn widget_text_content(widget: &Widget) -> Option<String> {
    match widget.kind() {
        WidgetKind::Text(t) => Some(t.clone()),
        WidgetKind::RichText(spans) => Some(spans.iter().map(|s| s.text.as_str()).collect()),
        WidgetKind::Image { alt_text, .. } => alt_text.clone(),
        _ => None,
    }
}

fn collect_snapshot_preorder(
    tree: &WidgetTree,
    runtime: &Runtime,
    layout: &LayoutTree,
    id: WidgetId,
    out: &mut Vec<UiNodeSnapshot>,
) {
    let Some(widget) = tree.get(id) else {
        return;
    };
    let bounds = layout
        .geometry(id)
        .map(|g| [g.rect.x, g.rect.y, g.rect.width, g.rect.height]);
    let focusable = runtime.is_focusable(id);
    let semantics = widget.semantics();
    let semantic_key = semantics
        .map(|s| s.key.as_str().to_string())
        .or_else(|| widget.semantic_key().map(|k| k.as_str().to_string()));
    let visible = !matches!(widget.kind(), WidgetKind::Empty)
        && widget
            .style()
            .and_then(|s| s.opacity)
            .is_none_or(|o| o > 0.0);

    out.push(UiNodeSnapshot {
        id: id.as_u64(),
        parent_id: widget.parent().map(|pid| pid.as_u64()),
        kind: widget_kind_label(widget.kind()).to_string(),
        bounds,
        focusable,
        semantic_key,
        semantic_role: semantics.map(|s| format!("{:?}", s.role)),
        semantic_label: semantics.and_then(|s| s.label.clone()),
        text: widget_text_content(widget),
        has_event_handlers: focusable || semantics.is_some_and(|s| !s.actions.is_empty()),
        visible,
    });

    for &child_id in widget.children() {
        collect_snapshot_preorder(tree, runtime, layout, child_id, out);
    }
}

/// Captures a pure serde-serializable [`UiDebugSnapshot`] from a live [`Runtime`] and [`LayoutTree`].
pub fn capture_ui_snapshot(
    runtime: &Runtime,
    layout: &LayoutTree,
    viewport: Size<f32>,
) -> UiDebugSnapshot {
    let mut nodes = Vec::new();
    if let Some(tree) = runtime.widget_tree() {
        collect_snapshot_preorder(tree, runtime, layout, tree.root_id(), &mut nodes);
    }
    UiDebugSnapshot {
        viewport: [viewport.width, viewport.height],
        widget_count: nodes.len(),
        focused_widget: runtime.focused_widget().map(|fid| fid.as_u64()),
        hovered_widgets: runtime
            .hovered_widgets()
            .iter()
            .map(|id| id.as_u64())
            .collect(),
        overlay_count: runtime.overlay_stack().len(),
        nodes,
    }
}

fn is_interactive_role(role: &str) -> bool {
    let norm: String = role
        .chars()
        .filter(|c| !matches!(c, '_' | '-') && !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    "button,textinput,textarea,checkbox,switch,radio,select,slider,spinbutton,tab"
        .split(',')
        .any(|r| r == norm)
}

fn has_descendant_text(
    node_id: u64,
    children_map: &HashMap<u64, Vec<usize>>,
    nodes: &[UiNodeSnapshot],
    visited: &mut HashSet<u64>,
) -> bool {
    if !visited.insert(node_id) {
        return false;
    }
    let Some(children) = children_map.get(&node_id) else {
        return false;
    };
    children.iter().any(|&idx| {
        let child = &nodes[idx];
        child.text.as_deref().is_some_and(|t| !t.trim().is_empty())
            || child
                .semantic_label
                .as_deref()
                .is_some_and(|l| !l.trim().is_empty())
            || has_descendant_text(child.id, children_map, nodes, visited)
    })
}

fn finding(
    code: &str,
    severity: DoctorSeverity,
    widget_id: Option<u64>,
    semantic_key: Option<String>,
    summary: String,
    suggestion: &str,
) -> DoctorFinding {
    DoctorFinding {
        code: code.into(),
        severity,
        widget_id,
        semantic_key,
        summary,
        suggestion: suggestion.into(),
    }
}

/// Automated headless UI diagnostics engine inspecting layout, focus, and accessibility invariants.
pub struct TreeDoctor;

impl TreeDoctor {
    /// Runs all built-in diagnostic rules against `snapshot` and returns structured findings.
    pub fn diagnose(snapshot: &UiDebugSnapshot) -> Vec<DoctorFinding> {
        let mut findings = Vec::new();
        let mut node_ids = HashSet::with_capacity(snapshot.nodes.len());
        let mut key_occurrences: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        let mut children_map: HashMap<u64, Vec<usize>> = HashMap::new();

        for (idx, node) in snapshot.nodes.iter().enumerate() {
            node_ids.insert(node.id);
            if let Some(parent) = node.parent_id {
                children_map.entry(parent).or_default().push(idx);
            }
            if let Some(key) = &node.semantic_key
                && !key.trim().is_empty()
            {
                key_occurrences
                    .entry(key.clone())
                    .or_default()
                    .push(node.id);
            }
        }

        let [vw, vh] = snapshot.viewport;

        for node in &snapshot.nodes {
            let excluded = node.kind.eq_ignore_ascii_case("empty")
                || node.kind.eq_ignore_ascii_case("component");

            if node.visible
                && !excluded
                && let Some([_, _, w, h]) = node.bounds
                && (w <= 0.0 || h <= 0.0)
            {
                findings.push(finding(
                    "ZERO_SIZE_VISIBLE",
                    DoctorSeverity::Warn,
                    Some(node.id),
                    node.semantic_key.clone(),
                    format!("Visible {} widget #{} resolved to zero area ({w:.1}x{h:.1})", node.kind, node.id),
                    "Set explicit width/height, flex_grow, or non-empty child content so layout produces positive bounds.",
                ));
            }

            if node.visible
                && vw > 0.0
                && vh > 0.0
                && let Some([x, y, w, h]) = node.bounds
                && w > 0.0
                && h > 0.0
                && (x + w <= 0.0 || y + h <= 0.0 || x >= vw || y >= vh)
            {
                findings.push(finding(
                    "CLIPPED_OUT_OF_VIEWPORT",
                    DoctorSeverity::Warn,
                    Some(node.id),
                    node.semantic_key.clone(),
                    format!("Widget #{} ({}) bounds [{x:.1}, {y:.1}, {w:.1}x{h:.1}] lie outside viewport {vw:.1}x{vh:.1}", node.id, node.kind),
                    "Check parent scroll offsets, flex wrapping, or absolute inset coordinates.",
                ));
            }

            if let Some(role) = &node.semantic_role
                && is_interactive_role(role)
            {
                if !node.focusable {
                    findings.push(finding(
                        "INTERACTIVE_NOT_FOCUSABLE",
                        DoctorSeverity::Error,
                        Some(node.id),
                        node.semantic_key.clone(),
                        format!("Interactive widget #{} with role `{role}` is not focusable", node.id),
                        "Mark the interactive control focusable for keyboard Tab navigation and screen readers.",
                    ));
                }
                let has_label = node
                    .semantic_label
                    .as_deref()
                    .is_some_and(|l| !l.trim().is_empty())
                    || node.text.as_deref().is_some_and(|t| !t.trim().is_empty())
                    || has_descendant_text(
                        node.id,
                        &children_map,
                        &snapshot.nodes,
                        &mut HashSet::new(),
                    );
                if !has_label {
                    findings.push(finding(
                        "MISSING_A11Y_LABEL",
                        DoctorSeverity::Warn,
                        Some(node.id),
                        node.semantic_key.clone(),
                        format!("Interactive widget #{} with role `{role}` has neither a semantic label nor non-empty text", node.id),
                        "Attach `WidgetSemantics::with_label(...)` or a visible text child for accessibility and AI Agents.",
                    ));
                }
            }
        }

        for (key, ids) in key_occurrences.into_iter().filter(|(_, ids)| ids.len() > 1) {
            findings.push(finding(
                "DUPLICATE_SEMANTIC_KEY",
                DoctorSeverity::Error,
                ids.first().copied(),
                Some(key.clone()),
                format!(
                    "SemanticKey `{key}` is duplicated across {} widgets: {ids:?}",
                    ids.len()
                ),
                "Assign a unique SemanticKey per widget instance so semantic projection remains unambiguous.",
            ));
        }

        if let Some(focused_id) = snapshot.focused_widget
            && !node_ids.contains(&focused_id)
        {
            findings.push(finding(
                "STALE_FOCUS_TARGET",
                DoctorSeverity::Error,
                Some(focused_id),
                None,
                format!("Focused widget #{focused_id} is absent from the mounted widget tree"),
                "Clear or transfer focus when detaching or unmounting the focused widget subtree.",
            ));
        }

        findings
    }

    /// Runs standard [`Self::diagnose`] checks together with the offline WCAG 2.2 AA compliance
    /// auditor ([`super::wcag::WcagAuditor`]), surfacing contrast, naming, touch-target, and modal
    /// focus-trap violations directly as structured [`DoctorFinding`] records.
    pub fn diagnose_with_wcag(
        tree: &WidgetTree,
        runtime: &Runtime,
        layout: &LayoutTree,
        viewport: Size<f32>,
        touch_modality: bool,
    ) -> Vec<DoctorFinding> {
        let snapshot = capture_ui_snapshot(runtime, layout, viewport);
        let mut findings = Self::diagnose(&snapshot);
        let wcag = super::wcag::WcagAuditor::audit(tree, runtime, layout, touch_modality);
        for v in wcag.violations {
            let code = match v.rule {
                super::wcag::WcagRule::TextContrast => "WCAG_TEXT_CONTRAST",
                super::wcag::WcagRule::NonTextContrast => "WCAG_NON_TEXT_CONTRAST",
                super::wcag::WcagRule::FocusableMissingName => "WCAG_FOCUSABLE_MISSING_NAME",
                super::wcag::WcagRule::TouchTargetTooSmall => "WCAG_TOUCH_TARGET_TOO_SMALL",
                super::wcag::WcagRule::ModalFocusTrapViolation => "WCAG_MODAL_FOCUS_TRAP",
            };
            findings.push(finding(
                code,
                DoctorSeverity::Error,
                Some(v.widget_id),
                v.semantic_key,
                v.detail,
                "Resolve WCAG 2.2 AA compliance violation before shipping.",
            ));
        }
        findings
    }
}
