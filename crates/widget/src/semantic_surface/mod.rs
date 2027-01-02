//! Projects an `AgentKernel` `SemanticTree` into a reactive `Component` surface with
//! `SemanticKey`-based view overrides.

pub mod a11y;
mod context;
mod mapper;
#[cfg(test)]
mod tests;
mod widgets;

use std::sync::{Arc, atomic::AtomicBool};

use ironside_core::a11y::{APPROVALS_ROOT_KEY, NOTICE_KEY};
use ironside_core::agent::Actor;
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{MediaCapabilityMatrix, SemanticKey};
use ironside_core::style::{
    Color, FlexAlign, FlexDirection, FlexLayout, FontWeight, LayoutMode, Overflow, Style,
};
use ironside_kernel::KernelHandle;

use ironside_engine::media::MediaTextureRegistry;

use crate::theme::current_theme_tokens;

pub use a11y::{
    A11yActionError, A11yActionResult, A11yDispatchError, A11yDispatchResult,
    SemanticA11yDispatcher, SemanticA11yProjector,
};
pub use context::{KernelSurfaceSync, SemanticViewContext, ViewOverrideFn, ViewOverrideRegistry};

use mapper::map_semantic_node;
use widgets::ApprovalPanel;

/// Layout metrics for the semantic surface (terminal cells, desktop, or mobile logical points).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SemanticRenderMetrics {
    pub padding: f32,
    pub gap: f32,
    pub row_height: f32,
    pub input_height: f32,
    pub button_min_width: f32,
    pub font_size: f32,
    pub title_font_size: f32,
    pub corner_radius: f32,
}

impl SemanticRenderMetrics {
    /// Returns `true` when metrics target a cell-grid terminal surface (`1.0` = 1 cell).
    pub const fn is_terminal(&self) -> bool {
        self.row_height <= 2.0
    }

    pub const fn terminal() -> Self {
        Self {
            padding: 1.0,
            gap: 1.0,
            row_height: 1.0,
            input_height: 3.0,
            button_min_width: 8.0,
            font_size: 14.0,
            title_font_size: 14.0,
            corner_radius: 0.0,
        }
    }

    pub const fn desktop() -> Self {
        Self {
            padding: 10.0,
            gap: 8.0,
            row_height: 30.0,
            input_height: 42.0,
            button_min_width: 84.0,
            font_size: 15.0,
            title_font_size: 20.0,
            corner_radius: 6.0,
        }
    }

    /// Touch-friendly mobile preset guaranteeing at least 44pt interactive row hit targets.
    pub const fn mobile() -> Self {
        Self {
            padding: 12.0,
            gap: 10.0,
            row_height: 44.0,
            input_height: 48.0,
            button_min_width: 88.0,
            font_size: 16.0,
            title_font_size: 22.0,
            corner_radius: 8.0,
        }
    }
}

/// Root `Component` projecting a headless `AgentKernel` onto a desktop, mobile, or terminal UI
/// surface.
pub struct KernelSurface {
    ctx: SemanticViewContext,
    dirty: Arc<AtomicBool>,
}

impl KernelSurface {
    /// Attaches to `kernel`, marks a human as attached, and returns the root `Component` alongside
    /// its main-thread sync handle.
    pub fn attach(
        kernel: KernelHandle,
        actor: Actor,
        metrics: SemanticRenderMetrics,
        overrides: ViewOverrideRegistry,
    ) -> (Self, KernelSurfaceSync) {
        let capabilities = if metrics.corner_radius > 0.0 {
            MediaCapabilityMatrix::gpu_without_media_provider()
        } else {
            MediaCapabilityMatrix::headless_or_terminal()
        };
        Self::attach_with_media(kernel, actor, metrics, capabilities, None, overrides)
    }

    /// Attaches to `kernel` with explicit `MediaCapabilityMatrix` and optional
    /// `MediaTextureRegistry` for rich media surfaces.
    pub fn attach_with_media(
        kernel: KernelHandle,
        actor: Actor,
        metrics: SemanticRenderMetrics,
        capabilities: MediaCapabilityMatrix,
        media_textures: Option<MediaTextureRegistry>,
        overrides: ViewOverrideRegistry,
    ) -> (Self, KernelSurfaceSync) {
        kernel.set_human_attached(true).wait();
        let initial = kernel.snapshot().wait();
        let ctx = SemanticViewContext::new(
            kernel,
            actor,
            metrics,
            capabilities,
            media_textures,
            initial,
            overrides,
        );
        let dirty = Arc::new(AtomicBool::new(false));
        let sync = KernelSurfaceSync::new(ctx.clone(), Arc::clone(&dirty));
        (Self { ctx, dirty }, sync)
    }

    pub fn sync_handle(&self) -> KernelSurfaceSync {
        KernelSurfaceSync::new(self.ctx.clone(), Arc::clone(&self.dirty))
    }
}

pub(super) const BG_PANEL: Color = Color::rgb(26, 32, 44);
pub(super) const BG_BUTTON: Color = Color::rgb(42, 86, 160);
pub(super) const BG_APPROVE: Color = Color::rgb(35, 130, 80);
pub(super) const BG_REJECT: Color = Color::rgb(175, 52, 52);
pub(super) const BG_APPROVAL_BANNER: Color = Color::rgb(52, 38, 20);
pub(super) const FG_TITLE: Color = Color::rgb(96, 210, 255);
pub(super) const FG_PRIMARY: Color = Color::rgb(235, 240, 248);
pub(super) const FG_MUTED: Color = Color::rgb(150, 160, 178);
pub(super) const FG_WARN: Color = Color::rgb(255, 205, 105);
pub(super) const BORDER_NORMAL: Color = Color::rgb(90, 104, 128);
pub(super) const BORDER_APPROVAL: Color = Color::rgb(235, 168, 52);

impl Component for KernelSurface {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let snap = self.ctx.snapshot();
        let notice = self.ctx.last_notice();
        let m = self.ctx.metrics();

        let mut sections = Vec::new();
        if let Some(root_node) = snap.semantic_tree.get(snap.semantic_tree.root_id()) {
            sections.push(map_semantic_node(root_node, &self.ctx));
        }

        if !snap.pending_approvals.is_empty() {
            sections.push(
                WidgetNode::component(ApprovalPanel {
                    approvals: snap.pending_approvals,
                    view_ctx: self.ctx.clone(),
                })
                .with_semantic_key(
                    SemanticKey::new(APPROVALS_ROOT_KEY).expect("valid synthetic approvals key"),
                ),
            );
        }

        let tokens = current_theme_tokens();

        if let Some(msg) = notice {
            sections.push(
                WidgetNode::text(msg)
                    .with_style(Style {
                        color: Some(tokens.status_warning),
                        font_size: Some(m.font_size),
                        font_weight: Some(FontWeight::Bold),
                        height: Some(m.row_height),
                        ..Style::empty()
                    })
                    .with_semantic_key(
                        SemanticKey::new(NOTICE_KEY).expect("valid synthetic notice key"),
                    ),
            );
        }

        WidgetNode::container(sections).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: m.gap,
            })),
            padding: Some(Insets::all(m.padding)),
            overflow: Some(Overflow::Clip),
            background_color: Some(tokens.surface_canvas),
            ..Style::empty()
        })
    }
}
