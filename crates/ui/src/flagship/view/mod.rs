//! Tactile editorial native UI component for Daypulse (Ticket 06).
//!
//! Backed by a unified [`AgentKernel`] single source of truth shared between human UI actions
//! and AI Agent / MCP `2026-07-28` tool calls.

mod history;
mod insights;
mod recap;
mod shelf;
mod today;

use std::rc::Rc;
use std::sync::{Arc, RwLock};

use ironside_core::component::{BuildContext, Component, Event, EventPropagation, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::native_control::NativeControlEvent;
use ironside_core::style::{Color, Overflow, StackAlign};
use ironside_kernel::{AgentKernel, KernelHandle, KernelSubscription};
use ironside_reactivity::{Signal, Subscription};
use ironside_widget::ergonomics::{block, container};
use ironside_widget::{StyledNode, col, stack};
use serde_json::json;

use super::audit::ActionLogSummary;
use super::bridge::{DaypulseContext, SyncHookGuard};
use super::chrome::build_floating_bottom_bar;
use super::kernel_app::{DaypulseKernelApp, daypulse_default_kernel_config};
use super::model::{DaypulseState, DaypulseTab};
use super::sheet::build_log_session_sheet;
use history::build_history_archive;
use insights::{build_action_log_feed, build_agent_insight_card};
use recap::build_weekly_recap;
use shelf::build_shelf_carousel;
use today::{build_daily_log_strip, build_hero_summary_card, build_today_sessions};

/// Interactive tactile flagship component backed by a unified [`AgentKernel`] single source of
/// truth (`DaypulseKernelApp` + `KernelHandle`).
#[derive(Clone)]
pub struct DaypulseApp {
    ctx: DaypulseContext,
    _kernel_sub: Rc<KernelSubscription>,
    _mirror_sub: Rc<Subscription>,
    _sync_hook: Rc<SyncHookGuard>,
}

impl Default for DaypulseApp {
    fn default() -> Self {
        Self::new()
    }
}

impl DaypulseApp {
    /// Creates a new `DaypulseApp` mounted on a unified local `AgentKernel` with default
    /// human/agent governance policy (`daypulse.export_archive` requires approval for agents).
    pub fn new() -> Self {
        let kernel_app = DaypulseKernelApp::with_sample_data();
        let shared_state = kernel_app.shared_state();
        let kernel = AgentKernel::mount_with_config(kernel_app, daypulse_default_kernel_config())
            .expect("mount unified Daypulse AgentKernel");
        let handle = KernelHandle::local(kernel);
        Self::from_kernel(handle, shared_state)
    }

    /// Attaches a `DaypulseApp` view to an externally constructed [`KernelHandle`] and its
    /// shared `Arc<RwLock<DaypulseState>>` single source of truth.
    pub fn from_kernel(kernel: KernelHandle, shared_state: Arc<RwLock<DaypulseState>>) -> Self {
        let (ctx, kernel_sub, mirror_sub, sync_hook) =
            DaypulseContext::attach(kernel, shared_state);
        Self {
            ctx,
            _kernel_sub: Rc::new(kernel_sub),
            _mirror_sub: Rc::new(mirror_sub),
            _sync_hook: Rc::new(sync_hook),
        }
    }

    /// Returns the shared [`KernelHandle`] used by both human UI actions and AI Agents / MCP.
    pub fn kernel_handle(&self) -> KernelHandle {
        self.ctx.kernel.clone()
    }

    /// Returns the shared `Arc<RwLock<DaypulseState>>` backing both UI and `DaypulseKernelApp`.
    pub fn shared_state(&self) -> Arc<RwLock<DaypulseState>> {
        Arc::clone(&self.ctx.shared_state)
    }

    /// Synchronizes the latest `AgentKernel` revision into the UI's reactive `Signal<u64>`
    /// (triggering dirty rebuilds when state changed from another thread or agent) and returns
    /// the current monotonic revision number.
    pub fn sync_from_kernel(&self) -> u64 {
        self.ctx.sync_from_kernel()
    }

    /// Returns the reactive `Signal<u64>` tracking the latest synced `AgentKernel` revision.
    pub fn revision_signal(&self) -> Signal<u64> {
        self.ctx.revision
    }

    /// Returns a backwards-compatible reactive [`Signal<DaypulseState>`] mirror kept in sync
    /// with the unified [`AgentKernel`] state.
    pub fn state_signal(&self) -> Signal<DaypulseState> {
        self.ctx.mirror_state
    }

    /// Returns a live structured [`ActionLogSummary`] covering recent Human & AI Agent actions,
    /// revision transitions, and approval decisions.
    pub fn action_log_summary(&self, max_recent: usize) -> ActionLogSummary {
        self.ctx.action_log_summary(max_recent)
    }
}

impl Component for DaypulseApp {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let nav_ctx = self.ctx.clone();
        ctx.on_event(move |ev: &Event| {
            if let Event::NativeControl(NativeControlEvent::SelectionChanged { value, .. }) = ev {
                let handled = match value.as_str() {
                    "tab:today" => {
                        nav_ctx.dispatch_human("daypulse.switch_tab", json!({ "tab": "today" }));
                        true
                    }
                    "tab:sheet" => {
                        nav_ctx.dispatch_human("daypulse.toggle_sheet", json!({}));
                        true
                    }
                    "tab:shelf" => {
                        nav_ctx.dispatch_human("daypulse.switch_tab", json!({ "tab": "my_shelf" }));
                        true
                    }
                    "tab:history" => {
                        nav_ctx.dispatch_human("daypulse.switch_tab", json!({ "tab": "history" }));
                        true
                    }
                    _ => false,
                };
                if handled {
                    nav_ctx.pump_animations();
                    return EventPropagation::Stop;
                }
            }
            EventPropagation::Continue
        });

        let tokens = ironside_widget::current_theme_tokens();
        let is_dark = tokens.surface_canvas.r < 128;
        let (canvas_bg, card_muted, ink, sub_ink, pill_bg, pill_fg) = if is_dark {
            (
                Color::rgb(16, 20, 28),
                Color::rgb(28, 34, 46),
                Color::rgb(245, 247, 250),
                Color::rgb(156, 163, 175),
                Color::rgb(248, 214, 99),
                Color::rgb(17, 17, 17),
            )
        } else {
            (
                Color::rgb(255, 255, 255),
                Color::rgb(245, 245, 243),
                Color::rgb(17, 17, 17),
                Color::rgb(112, 112, 118),
                Color::rgb(17, 17, 17),
                Color::rgb(255, 255, 255),
            )
        };

        // Subscribe to Kernel revision, audit/approval signals, and ephemeral 120Hz animation tick.
        let _rev = self.ctx.revision.get();
        let _tick = self.ctx.anim_tick.get();
        let audit_summary = self.ctx.audit_summary.get();
        let pending_approvals = self.ctx.pending_approvals.get();
        let snapshot = self.ctx.snapshot();
        if snapshot.has_active_animation() {
            self.ctx.pump_animations();
        }

        let mut content_children = Vec::new();
        match snapshot.active_tab {
            DaypulseTab::Today => {
                content_children.push(build_hero_summary_card(&snapshot, self.ctx.clone()));
                content_children.push(build_agent_insight_card(
                    &snapshot,
                    &audit_summary,
                    is_dark,
                    card_muted,
                    ink,
                    sub_ink,
                ));
                content_children.push(build_daily_log_strip(
                    &snapshot,
                    ink,
                    sub_ink,
                    card_muted,
                    self.ctx.clone(),
                ));
                content_children.push(build_action_log_feed(
                    &audit_summary,
                    &pending_approvals,
                    is_dark,
                    card_muted,
                    ink,
                    sub_ink,
                    3,
                    self.ctx.clone(),
                ));
                content_children.push(build_today_sessions(&snapshot, ink, sub_ink, card_muted));
            }
            DaypulseTab::MyShelf => {
                content_children.push(build_shelf_carousel(
                    &snapshot,
                    ink,
                    sub_ink,
                    card_muted,
                    pill_bg,
                    self.ctx.clone(),
                ));
            }
            DaypulseTab::WeeklyRecap => {
                content_children.push(build_weekly_recap(
                    &snapshot,
                    &audit_summary,
                    &pending_approvals,
                    is_dark,
                    ink,
                    sub_ink,
                    card_muted,
                    self.ctx.clone(),
                ));
            }
            DaypulseTab::History => {
                content_children.push(build_history_archive(
                    &snapshot,
                    ink,
                    sub_ink,
                    card_muted,
                    pill_bg,
                    pill_fg,
                    self.ctx.clone(),
                ));
            }
        }
        let sheet_open = snapshot.log_sheet.is_open() || snapshot.log_sheet.progress() > 0.02;

        let main_scroll = col(content_children)
            .gap(14.0)
            .items_stretch()
            .full()
            .min_h(0.0)
            .p_insets(Insets::new(10.0, 16.0, 132.0, 16.0))
            .overflow_x(Overflow::Clip)
            .overflow_y(Overflow::Auto);

        let bottom_bar = build_floating_bottom_bar(
            &snapshot,
            card_muted,
            ink,
            pill_bg,
            pill_fg,
            self.ctx.clone(),
        );

        let floating_dock = container([bottom_bar])
            .absolute()
            .right(16.0)
            .bottom(24.0)
            .left(16.0);

        let mut root_layers = vec![main_scroll];
        if sheet_open {
            root_layers.push(build_log_session_sheet(
                &snapshot,
                ink,
                sub_ink,
                card_muted,
                pill_bg,
                pill_fg,
                self.ctx.clone(),
            ));
        } else if matches!(
            ironside_core::viewport::current_target_platform(),
            ironside_core::viewport::TargetPlatform::Ios
                | ironside_core::viewport::TargetPlatform::HarmonyOS
        ) {
            // iOS hosts the native Liquid Glass / UIVisualEffectView TabBar (`IronsideGlassTabBar`);
            // keep a zero-height Position::Absolute sentinel so edge-to-edge bottom bleed stays active.
            root_layers.push(block().absolute().right(0.0).bottom(0.0).left(0.0).h(0.0));
        } else {
            root_layers.push(floating_dock);
        }

        stack(root_layers)
            .stack_align(StackAlign::TopStart)
            .bg(canvas_bg)
            .overflow_hidden()
            .full()
    }
}
