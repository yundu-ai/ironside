//! `SemanticTree` 默认渲染映射器、按 `SemanticKey` 自定义视图覆盖与 `KernelHandle` 渲染面投影。

mod mapper;
mod widgets;

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use ironside_core::agent::{
    ActionRequest, Actor, ApprovalDecision, ApprovalId, DispatchOutcome, Revision,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticNode};
use ironside_core::style::{
    Color, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};
use ironside_kernel::{KernelChangeEvent, KernelHandle, KernelSnapshot, KernelSubscription};
use ironside_reactivity::{Signal, signal};
use serde_json::Value;

use mapper::map_semantic_node;
use widgets::ApprovalPanel;

/// 语义渲染面的跨端尺寸度量（终端单元格 / 桌面逻辑像素）。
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
}

/// 自定义视图覆写函数签名：按 `SemanticKey` 替换任意语义节点或子树的视觉呈现。
pub type ViewOverrideFn = Rc<dyn Fn(&SemanticNode, &SemanticViewContext) -> WidgetNode>;

/// 按 `SemanticKey` 索引的自定义 `Component` 视图覆写注册表。
#[derive(Clone, Default)]
pub struct ViewOverrideRegistry {
    overrides: BTreeMap<SemanticKey, ViewOverrideFn>,
}

impl ViewOverrideRegistry {
    pub fn new() -> Self {
        Self {
            overrides: BTreeMap::new(),
        }
    }

    /// 为指定稳定 `SemanticKey` 注册自定义视图覆写。
    pub fn register<F>(&mut self, key: SemanticKey, renderer: F)
    where
        F: Fn(&SemanticNode, &SemanticViewContext) -> WidgetNode + 'static,
    {
        self.overrides.insert(key, Rc::new(renderer));
    }

    pub fn get(&self, key: &SemanticKey) -> Option<&ViewOverrideFn> {
        self.overrides.get(key)
    }

    pub fn is_empty(&self) -> bool {
        self.overrides.is_empty()
    }
}

/// 传递给默认映射器与自定义视图覆写的上下文（共享快照、`Action` 派发与 `EditLease` 维护）。
#[derive(Clone)]
pub struct SemanticViewContext {
    kernel: KernelHandle,
    actor: Actor,
    metrics: SemanticRenderMetrics,
    lease_ttl_ticks: u64,
    snapshot: Signal<KernelSnapshot>,
    drafts: Signal<BTreeMap<SemanticKey, String>>,
    focused_key: Signal<Option<SemanticKey>>,
    last_notice: Signal<Option<String>>,
    overrides: Rc<ViewOverrideRegistry>,
}

impl SemanticViewContext {
    pub fn kernel(&self) -> &KernelHandle {
        &self.kernel
    }

    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    pub const fn metrics(&self) -> SemanticRenderMetrics {
        self.metrics
    }

    pub fn snapshot(&self) -> KernelSnapshot {
        self.snapshot.get()
    }

    /// 从 `KernelHandle` 拉取最新快照并更新本地响应式投影信号（返回是否发生变更）。
    pub fn sync_from_kernel(&self) -> bool {
        let latest = self.kernel.snapshot().wait();
        let current = self.snapshot.get();
        if latest != current {
            self.snapshot.set(latest);
            true
        } else {
            false
        }
    }

    /// 以当前人类 `Actor` 身份提交 `Action` 并立即同步本地快照。
    pub fn dispatch_action(
        &self,
        action: impl Into<String>,
        target: Option<SemanticKey>,
        params: Value,
    ) {
        let mut req = ActionRequest::new(self.actor.clone(), action, params);
        if let Some(key) = target {
            req = req.with_target(key);
        }
        match self.kernel.dispatch(req).wait() {
            Ok(DispatchOutcome::Applied(_)) => {
                self.last_notice.set(None);
            }
            Ok(DispatchOutcome::PendingApproval(approval)) => {
                self.last_notice.set(Some(format!(
                    "待审批 {}: {}",
                    approval.id, approval.impact_summary
                )));
            }
            Err(err) => {
                self.last_notice.set(Some(format!("操作未执行: {err}")));
            }
        }
        let _ = self.sync_from_kernel();
    }

    /// 裁决挂起的 `Approval` 单并立即同步本地快照。
    pub fn decide_approval(&self, id: ApprovalId, decision: ApprovalDecision) {
        match self
            .kernel
            .decide_approval(id, self.actor.clone(), decision)
            .wait()
        {
            Ok(_) => self.last_notice.set(None),
            Err(err) => self.last_notice.set(Some(format!("审批失败: {err}"))),
        }
        let _ = self.sync_from_kernel();
    }

    /// 为当前聚焦编辑的节点申请或续约 `EditLease`。
    pub fn acquire_or_renew_lease(&self, key: &SemanticKey) {
        let _ = self
            .kernel
            .acquire_edit_lease(key.clone(), self.actor.clone(), self.lease_ttl_ticks)
            .wait();
        self.focused_key.set(Some(key.clone()));
        let _ = self.sync_from_kernel();
    }

    /// 释放当前人类持有的 `EditLease`。
    pub fn release_lease(&self, key: &SemanticKey) {
        let _ = self
            .kernel
            .release_edit_lease(key.clone(), self.actor.clone())
            .wait();
        if self.focused_key.get().as_ref() == Some(key) {
            self.focused_key.set(None);
        }
        let _ = self.sync_from_kernel();
    }

    pub fn draft_for(&self, key: &SemanticKey, fallback: &str) -> String {
        self.drafts
            .get()
            .get(key)
            .cloned()
            .unwrap_or_else(|| fallback.to_string())
    }

    pub fn set_draft(&self, key: &SemanticKey, value: String) {
        let mut map = self.drafts.get();
        map.insert(key.clone(), value);
        self.drafts.set(map);
    }

    pub fn clear_draft(&self, key: &SemanticKey) {
        let mut map = self.drafts.get();
        map.remove(key);
        self.drafts.set(map);
    }

    pub fn is_key_focused(&self, key: &SemanticKey) -> bool {
        self.focused_key.get().as_ref() == Some(key)
    }

    pub fn last_notice(&self) -> Option<String> {
        self.last_notice.get()
    }

    /// 在自定义视图内部委托渲染任意子节点（继续支持默认映射与嵌套覆写）。
    pub fn render_node(&self, node: &SemanticNode) -> WidgetNode {
        map_semantic_node(node, self)
    }

    pub(super) fn override_for(&self, key: &SemanticKey) -> Option<&ViewOverrideFn> {
        self.overrides.get(key)
    }
}

/// 跨线程外部同步协调句柄：由宿主主线程调用以拉取外部 Agent 带来的最新内核快照。
#[derive(Clone)]
pub struct KernelSurfaceSync {
    ctx: SemanticViewContext,
    dirty: Arc<AtomicBool>,
}

impl KernelSurfaceSync {
    /// 当外部内核变更标记为脏（或显式拉取）时同步快照到 UI 线程 `Signal`。
    pub fn sync_if_dirty(&self) -> bool {
        if self.dirty.swap(false, Ordering::SeqCst) {
            self.ctx.sync_from_kernel()
        } else {
            false
        }
    }

    /// 强制从内核拉取并同步最新快照。
    pub fn sync_now(&self) -> bool {
        self.dirty.store(false, Ordering::SeqCst);
        self.ctx.sync_from_kernel()
    }

    pub fn revision(&self) -> Revision {
        self.ctx.snapshot().revision
    }

    /// 订阅 `KernelHandle` 变更：后台变化到达时自动置脏并调用宿主唤醒回调（如 `EventLoopProxy`）。
    pub fn bind_wakeup<F>(&self, wake: F) -> KernelSubscription
    where
        F: Fn(&KernelChangeEvent) + Send + Sync + 'static,
    {
        let dirty = Arc::clone(&self.dirty);
        self.ctx.kernel.subscribe(move |event| {
            dirty.store(true, Ordering::SeqCst);
            wake(event);
        })
    }
}

/// 将无头 `AgentKernel` 投影为可附着桌面/终端 `Component` 的统一渲染面组件。
pub struct KernelSurface {
    ctx: SemanticViewContext,
    dirty: Arc<AtomicBool>,
}

impl KernelSurface {
    /// 附着到指定 `KernelHandle`，声明人类附着状态并返回根 `Component` 与主线程同步句柄。
    pub fn attach(
        kernel: KernelHandle,
        actor: Actor,
        metrics: SemanticRenderMetrics,
        overrides: ViewOverrideRegistry,
    ) -> (Self, KernelSurfaceSync) {
        kernel.set_human_attached(true).wait();
        let initial = kernel.snapshot().wait();
        let ctx = SemanticViewContext {
            kernel,
            actor,
            metrics,
            lease_ttl_ticks: 60,
            snapshot: signal(initial),
            drafts: signal(BTreeMap::new()),
            focused_key: signal(None),
            last_notice: signal(None),
            overrides: Rc::new(overrides),
        };
        let dirty = Arc::new(AtomicBool::new(false));
        let sync = KernelSurfaceSync {
            ctx: ctx.clone(),
            dirty: Arc::clone(&dirty),
        };
        (Self { ctx, dirty }, sync)
    }

    pub fn sync_handle(&self) -> KernelSurfaceSync {
        KernelSurfaceSync {
            ctx: self.ctx.clone(),
            dirty: Arc::clone(&self.dirty),
        }
    }
}

pub(super) const BG_APP: Color = Color::rgb(18, 22, 30);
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
pub(super) const BORDER_FOCUSED: Color = Color::rgb(96, 210, 255);
pub(super) const BORDER_APPROVAL: Color = Color::rgb(235, 168, 52);

impl Component for KernelSurface {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let snap = self.ctx.snapshot.get();
        let notice = self.ctx.last_notice.get();
        let m = self.ctx.metrics;

        let mut sections = Vec::new();
        if let Some(root_node) = snap.semantic_tree.get(snap.semantic_tree.root_id()) {
            sections.push(map_semantic_node(root_node, &self.ctx));
        }

        if !snap.pending_approvals.is_empty() {
            sections.push(WidgetNode::component(ApprovalPanel {
                approvals: snap.pending_approvals,
                view_ctx: self.ctx.clone(),
            }));
        }

        if let Some(msg) = notice {
            sections.push(WidgetNode::text(msg).with_style(Style {
                color: Some(FG_WARN),
                font_size: Some(m.font_size),
                height: Some(m.row_height),
                ..Style::empty()
            }));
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
            background_color: Some(BG_APP),
            ..Style::empty()
        })
    }
}
