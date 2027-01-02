//! Joint state queries, offline rendering frames, accessibility projection, and assertion
//! helpers for [`super::TestHarness`].

use ironside_core::a11y::{A11yProjectionInput, A11ySnapshotDto, AccessibilityTree};
use ironside_core::agent::{ActionLogEntry, ApprovalRecord, EditLease, Revision};
use ironside_core::render::Renderer;
use ironside_core::scene::DrawCall;
use ironside_core::semantic::{SemanticKey, SemanticTree};
use ironside_core::types::WidgetId;
use ironside_engine::layout::ComputedGeometry;
use ironside_engine::memory_renderer::MemoryRenderer;
use ironside_engine::runtime::{ImeSnapshot, ScrollOffset};
use ironside_render_terminal::{CellBuffer, TerminalCursor, TerminalRenderer};

use crate::config::{HarnessError, KernelAttachment};
use crate::harness::TestHarness;
use crate::locator::{Locator, NodeHandle};

/// Deterministically projects a [`SemanticTree`] + layout bounds + focus + pending approvals into
/// an [`AccessibilityTree`].
pub fn project_semantic_tree_to_a11y(input: A11yProjectionInput<'_>) -> AccessibilityTree {
    AccessibilityTree::project(input)
}

/// Offline RGBA8 framebuffer captured via [`MemoryRenderer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl MemoryFrame {
    /// Reads the `[r, g, b, a]` pixel at `(x, y)`, or `None` when out of bounds.
    pub fn pixel(&self, x: usize, y: usize) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let idx = (y * self.width + x) * 4;
        Some([
            self.rgba[idx],
            self.rgba[idx + 1],
            self.rgba[idx + 2],
            self.rgba[idx + 3],
        ])
    }

    /// Counts pixels with non-zero alpha.
    pub fn non_zero_pixel_count(&self) -> usize {
        self.rgba.chunks_exact(4).filter(|px| px[3] > 0).count()
    }

    /// Deterministic 64-bit FNV-1a digest over dimensions and raw RGBA8 bytes.
    pub fn fnv1a_hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in (self.width as u64)
            .to_le_bytes()
            .into_iter()
            .chain((self.height as u64).to_le_bytes())
        {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        for &b in &self.rgba {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }
}

/// Offline terminal frame captured via [`TerminalRenderer`] into a TTY-free [`CellBuffer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalFrame {
    pub buffer: CellBuffer,
    pub plain_text: String,
    pub ansi: String,
    pub cursor: Option<TerminalCursor>,
}

impl TerminalFrame {
    pub fn contains_text(&self, needle: &str) -> bool {
        self.plain_text.contains(needle)
    }
}

/// Compact multi-track state digest for verifying deterministic trace replay equivalence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessDigest {
    pub revision: Option<Revision>,
    pub semantic_node_count: usize,
    pub pending_approvals: usize,
    pub focused_key: Option<SemanticKey>,
    pub a11y_node_count: usize,
    pub a11y_focus_id: Option<u64>,
    pub memory_frame_hash: u64,
    pub memory_non_zero_pixels: usize,
    pub terminal_plain_text: String,
}

impl TestHarness {
    /// Returns the attached `AgentKernel` [`Revision`], or `None` for pure-component mounts.
    pub fn revision(&self) -> Option<Revision> {
        match &self.kernel {
            KernelAttachment::None => None,
            KernelAttachment::KernelSurface { sync, .. } => Some(sync.revision()),
            KernelAttachment::WidgetSurface { handle, .. } => {
                Some(handle.snapshot().wait().revision)
            }
        }
    }

    /// Returns all retained `ActionLogEntry` records from the attached `AgentKernel`.
    pub fn action_log(&self) -> Result<Vec<ActionLogEntry>, HarnessError> {
        let handle = self.kernel_handle().ok_or(HarnessError::NoKernelAttached)?;
        let entries = handle.action_log().wait()?;
        Ok(entries)
    }

    /// Returns the current [`SemanticTree`] (from `AgentKernel` when attached, or projected live
    /// from `Runtime::widget_tree` for pure-component mounts).
    pub fn semantic_tree(&self) -> Result<SemanticTree, HarnessError> {
        if let Some(tree) = self.kernel_semantic_tree() {
            return Ok(tree);
        }
        self.runtime
            .project_semantic_tree(self.root_key.clone(), self.root_label.clone())?
            .ok_or_else(|| HarnessError::Runtime("no mounted widget tree".to_string()))
    }

    /// Returns all pending approval records from the attached `AgentKernel` (empty when detached).
    pub fn pending_approvals(&self) -> Vec<ApprovalRecord> {
        match &self.kernel {
            KernelAttachment::None => Vec::new(),
            KernelAttachment::KernelSurface { sync, .. } => sync.pending_approvals(),
            KernelAttachment::WidgetSurface { handle, .. } => {
                handle.snapshot().wait().pending_approvals
            }
        }
    }

    /// Returns all active `EditLease` records from the attached `AgentKernel` (empty when detached).
    pub fn active_leases(&self) -> Vec<EditLease> {
        match &self.kernel {
            KernelAttachment::None => Vec::new(),
            KernelAttachment::KernelSurface { sync, .. } => sync.snapshot().active_leases,
            KernelAttachment::WidgetSurface { handle, .. } => {
                handle.snapshot().wait().active_leases
            }
        }
    }

    /// Returns computed Taffy layout geometry for `id`.
    pub fn geometry(&self, id: WidgetId) -> Option<ComputedGeometry> {
        self.layout.geometry(id)
    }

    /// Resolves `target` and returns its computed Taffy layout geometry.
    pub fn geometry_of(
        &self,
        target: impl Into<Locator>,
    ) -> Result<ComputedGeometry, HarnessError> {
        let handle = self.locate(&target.into())?;
        Ok(handle.geometry)
    }

    /// Returns the currently focused `WidgetId`, if any.
    pub fn focused_widget(&self) -> Option<WidgetId> {
        self.runtime.focused_widget()
    }

    /// Returns a resolved [`NodeHandle`] for the currently focused widget, if any.
    pub fn focused_handle(&self) -> Option<NodeHandle> {
        let focused = self.runtime.focused_widget()?;
        let tree = self.runtime.widget_tree()?;
        let sem_tree = self.kernel_semantic_tree();
        let sem_key = self.focused_semantic_key();
        let sem_node = sem_key
            .as_ref()
            .and_then(|k| sem_tree.as_ref().and_then(|st| st.get_by_key(k)));
        self.build_handle(tree, focused, sem_node)
    }

    /// Resolves the [`SemanticKey`] of the currently focused widget (walking ancestors if needed).
    pub fn focused_semantic_key(&self) -> Option<SemanticKey> {
        if let Some(focused_id) = self.runtime.focused_widget()
            && let Some(tree) = self.runtime.widget_tree()
        {
            let mut cur = Some(focused_id);
            while let Some(id) = cur {
                if let Some(widget) = tree.get(id) {
                    if let Some(key) = crate::locator_helpers::widget_semantic_key(widget) {
                        return Some(key.clone());
                    }
                    cur = widget.parent();
                } else {
                    break;
                }
            }
        }
        if let KernelAttachment::KernelSurface { sync, .. } = &self.kernel {
            return sync.focused_key();
        }
        None
    }

    pub fn scroll_offset(&self, id: WidgetId) -> ScrollOffset {
        self.runtime.scroll_offset(id)
    }

    /// Extracts the current [`ImeSnapshot`] for the focused editable widget, if any.
    pub fn ime_snapshot(&self) -> Option<ImeSnapshot> {
        let measurer = self.active_measurer();
        self.runtime.ime_snapshot(&self.layout, measurer.as_ref())
    }

    /// Projects the current UI state into an [`AccessibilityTree`] via
    /// [`project_semantic_tree_to_a11y`].
    pub fn a11y_tree(&self) -> Result<AccessibilityTree, HarnessError> {
        let tree = self.semantic_tree()?;
        let bounds = self.collect_bounds_by_key();
        let focused_key = self.focused_semantic_key();
        let revision = self.revision().unwrap_or_else(Revision::initial);
        let pending = self.pending_approvals();
        let input = A11yProjectionInput::new(&tree)
            .with_revision(revision)
            .with_scale_factor(self.scale_factor)
            .with_bounds(&bounds)
            .with_focused_key(focused_key.as_ref())
            .with_pending_approvals(&pending);
        Ok(project_semantic_tree_to_a11y(input))
    }

    /// Returns a serializable [`A11ySnapshotDto`] projected from the current semantic and layout
    /// state.
    pub fn a11y_snapshot(&self) -> Result<A11ySnapshotDto, HarnessError> {
        let tree = self.a11y_tree()?;
        Ok(A11ySnapshotDto::from(&tree))
    }

    /// Rasterizes the current [`ironside_core::scene::RenderScene`] into an offline RGBA8 frame
    /// using [`MemoryRenderer`].
    pub fn render_memory_rgba(&self) -> MemoryFrame {
        let width = self.viewport.width.ceil().max(1.0) as usize;
        let height = self.viewport.height.ceil().max(1.0) as usize;
        self.render_with(|scene, _, _| {
            let mut renderer = MemoryRenderer::new(width, height);
            renderer.render(scene);
            MemoryFrame {
                width,
                height,
                rgba: renderer.buffer().to_vec(),
            }
        })
    }

    /// Rasterizes the current [`ironside_core::scene::RenderScene`] into a TTY-free [`CellBuffer`]
    /// using [`TerminalRenderer`].
    pub fn render_terminal(&self) -> TerminalFrame {
        let (cols, rows) = self.terminal_size.unwrap_or_else(|| {
            (
                self.viewport.width.ceil().max(1.0) as usize,
                self.viewport.height.ceil().max(1.0) as usize,
            )
        });
        self.render_terminal_sized(cols, rows)
    }

    /// Rasterizes the current scene into a [`TerminalRenderer`] with explicit `(cols, rows)`.
    pub fn render_terminal_sized(&self, cols: usize, rows: usize) -> TerminalFrame {
        let cols = cols.max(1);
        let rows = rows.max(1);
        self.render_with(|scene, _, _| {
            let mut renderer = TerminalRenderer::new(cols, rows);
            renderer.render(scene);
            TerminalFrame {
                plain_text: renderer.to_plain_text(),
                ansi: renderer.to_ansi_string(),
                cursor: renderer.cursor(),
                buffer: renderer.buffer().clone(),
            }
        })
    }

    /// Collects all visible `DrawCall::Text` and `DrawCall::RichText` strings in painter's order.
    pub fn rendered_texts(&self) -> Vec<String> {
        let mut out = Vec::new();
        for dc in self.scene().draw_calls {
            match dc {
                DrawCall::Text { text, .. } => out.push(text),
                DrawCall::RichText { spans, .. } => {
                    for span in spans {
                        out.push(span.text);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Captures a deterministic multi-track digest across kernel, semantic tree, focus, a11y,
    /// RGBA pixels, and terminal cells.
    pub fn digest(&self) -> Result<HarnessDigest, HarnessError> {
        let sem = self.semantic_tree()?;
        let a11y = self.a11y_tree()?;
        let mem = self.render_memory_rgba();
        let term = self.render_terminal();
        Ok(HarnessDigest {
            revision: self.revision(),
            semantic_node_count: sem.len(),
            pending_approvals: self.pending_approvals().len(),
            focused_key: self.focused_semantic_key(),
            a11y_node_count: a11y.nodes.len(),
            a11y_focus_id: a11y.focus_id.map(|id| id.value()),
            memory_frame_hash: mem.fnv1a_hash(),
            memory_non_zero_pixels: mem.non_zero_pixel_count(),
            terminal_plain_text: term.plain_text,
        })
    }

    // -----------------------------------------------------------------------
    // Joint Assertion Helpers
    // -----------------------------------------------------------------------

    #[track_caller]
    pub fn assert_revision(&self, expected: Revision) {
        let actual = self.revision();
        assert_eq!(
            actual,
            Some(expected),
            "expected kernel revision {expected}, got {actual:?}"
        );
    }

    #[track_caller]
    pub fn assert_focused_key(&self, expected_key: &str) {
        let actual = self.focused_semantic_key().map(|k| k.as_str().to_string());
        assert_eq!(
            actual.as_deref(),
            Some(expected_key),
            "expected focused semantic key `{expected_key}`, got {actual:?}"
        );
    }

    #[track_caller]
    pub fn assert_semantic_value(&self, key: &str, expected: &str) {
        let tree = self
            .semantic_tree()
            .expect("semantic_tree must be available for assertion");
        let sem_key = SemanticKey::new(key).expect("valid semantic key");
        let node = tree
            .get_by_key(&sem_key)
            .unwrap_or_else(|| panic!("semantic node `{key}` not found"));
        assert_eq!(
            node.value.as_deref(),
            Some(expected),
            "semantic node `{key}` value mismatch"
        );
    }

    #[track_caller]
    pub fn assert_pending_approvals(&self, expected_count: usize) {
        let actual = self.pending_approvals().len();
        assert_eq!(
            actual, expected_count,
            "expected {expected_count} pending approval(s), got {actual}"
        );
    }

    #[track_caller]
    pub fn assert_terminal_contains(&self, needle: &str) {
        let frame = self.render_terminal();
        assert!(
            frame.contains_text(needle),
            "expected terminal output to contain {needle:?}, got:\n{}",
            frame.plain_text
        );
    }

    #[track_caller]
    pub fn assert_rendered_non_empty(&self) {
        let frame = self.render_memory_rgba();
        assert!(
            frame.non_zero_pixel_count() > 0,
            "expected non-empty MemoryRenderer framebuffer for {}x{} viewport",
            frame.width,
            frame.height
        );
    }

    /// Renders the current [`RenderScene`] through the production CPU [`ironside_render_software::SoftwareRenderer`].
    pub fn render_software_rgba(
        &self,
    ) -> Result<ironside_render_software::SoftwareFrame, HarnessError> {
        let scene = self.scene();
        let mut renderer = ironside_render_software::SoftwareRenderer::new();
        renderer
            .render_to_rgba(&scene, self.viewport, self.scale_factor)
            .map_err(HarnessError::from)
    }

    /// Runs the offline WCAG 2.2 AA compliance auditor over the mounted tree (ADR-0040 §4).
    pub fn audit_wcag_aa(&self, touch_modality: bool) -> ironside_devtools::WcagReport {
        match self.runtime.widget_tree() {
            Some(tree) => ironside_devtools::WcagAuditor::audit(
                tree,
                &self.runtime,
                &self.layout,
                touch_modality,
            ),
            None => ironside_devtools::WcagReport::default(),
        }
    }

    /// Asserts zero WCAG 2.2 AA compliance violations across the mounted tree.
    #[track_caller]
    pub fn assert_wcag_aa_compliant(&self, touch_modality: bool) {
        let report = self.audit_wcag_aa(touch_modality);
        assert!(
            report.is_compliant(),
            "expected zero WCAG 2.2 AA violations (touch={touch_modality}), found: {:#?}",
            report.violations
        );
    }
}
