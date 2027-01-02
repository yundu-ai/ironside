//! View context, override registry, and main-thread synchronization handle for `KernelSurface`.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use ironside_core::agent::{
    ActionError, ActionRequest, Actor, ApprovalDecision, ApprovalId, ApprovalRecord,
    DispatchOutcome, EditLease, Revision,
};
use ironside_core::component::WidgetNode;
use ironside_core::semantic::{MediaCapabilityMatrix, SemanticKey, SemanticNode};
use ironside_core::text::TextEditor;
use ironside_kernel::{
    ApprovalResolution, KernelChangeEvent, KernelHandle, KernelSnapshot, KernelSubscription,
};
use ironside_reactivity::{Signal, signal};
use serde_json::Value;

use ironside_engine::media::MediaTextureRegistry;

use super::SemanticRenderMetrics;
use super::mapper::map_semantic_node;

/// Custom view override callback replacing the rendered subtree for a matched `SemanticKey`.
pub type ViewOverrideFn = Rc<dyn Fn(&SemanticNode, &SemanticViewContext) -> WidgetNode>;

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

/// Shared context passed to default mappers and view overrides for snapshots, action dispatch,
/// drafts, and edit leases.
#[derive(Clone)]
pub struct SemanticViewContext {
    kernel: KernelHandle,
    actor: Actor,
    metrics: SemanticRenderMetrics,
    capabilities: MediaCapabilityMatrix,
    media_textures: Option<MediaTextureRegistry>,
    lease_ttl_ticks: u64,
    snapshot: Signal<KernelSnapshot>,
    drafts: Signal<BTreeMap<SemanticKey, String>>,
    editors: Signal<BTreeMap<SemanticKey, TextEditor>>,
    focused_key: Signal<Option<SemanticKey>>,
    last_notice: Signal<Option<String>>,
    overrides: Rc<ViewOverrideRegistry>,
    local_lease_holders: Rc<RefCell<BTreeMap<SemanticKey, Actor>>>,
}

impl SemanticViewContext {
    pub(super) fn new(
        kernel: KernelHandle,
        actor: Actor,
        metrics: SemanticRenderMetrics,
        capabilities: MediaCapabilityMatrix,
        media_textures: Option<MediaTextureRegistry>,
        initial: KernelSnapshot,
        overrides: ViewOverrideRegistry,
    ) -> Self {
        Self {
            kernel,
            actor,
            metrics,
            capabilities,
            media_textures,
            lease_ttl_ticks: 60,
            snapshot: signal(initial),
            drafts: signal(BTreeMap::new()),
            editors: signal(BTreeMap::new()),
            focused_key: signal(None),
            last_notice: signal(None),
            overrides: Rc::new(overrides),
            local_lease_holders: Rc::new(RefCell::new(BTreeMap::new())),
        }
    }

    pub fn kernel(&self) -> &KernelHandle {
        &self.kernel
    }

    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    pub const fn metrics(&self) -> SemanticRenderMetrics {
        self.metrics
    }

    pub const fn capabilities(&self) -> MediaCapabilityMatrix {
        self.capabilities
    }

    pub fn media_textures(&self) -> Option<&MediaTextureRegistry> {
        self.media_textures.as_ref()
    }

    pub fn snapshot(&self) -> KernelSnapshot {
        self.snapshot.get()
    }

    pub fn pending_approvals(&self) -> Vec<ApprovalRecord> {
        self.snapshot.get().pending_approvals
    }

    pub fn focused_key(&self) -> Option<SemanticKey> {
        self.focused_key.get()
    }

    /// Pulls the latest `KernelSnapshot` into the reactive projection signal, returning `true` if
    /// it changed.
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

    /// Dispatches an `ActionRequest` as the attached actor, updates any status notice, and syncs
    /// the local snapshot.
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

    /// Submits an approval decision as the attached actor, returning the kernel resolution and
    /// syncing the local snapshot immediately.
    pub fn try_decide_approval(
        &self,
        id: ApprovalId,
        decision: ApprovalDecision,
    ) -> Result<ApprovalResolution, ActionError> {
        let result = self
            .kernel
            .decide_approval(id, self.actor.clone(), decision)
            .wait();
        match &result {
            Ok(_) => self.last_notice.set(None),
            Err(err) => self.last_notice.set(Some(format!("审批失败: {err}"))),
        }
        let _ = self.sync_from_kernel();
        result
    }

    /// Submits an approval decision as the attached actor and immediately syncs the local snapshot.
    pub fn decide_approval(&self, id: ApprovalId, decision: ApprovalDecision) {
        let _ = self.try_decide_approval(id, decision);
    }

    /// Acquires or renews an `EditLease` for `key`, marks it focused, and syncs the local snapshot.
    pub fn acquire_or_renew_lease(&self, key: &SemanticKey) {
        let _ = self.acquire_or_renew_lease_as(key, &self.actor);
    }

    /// Acquires or renews an `EditLease` for `key` on behalf of a local surface actor (such as
    /// the accessibility dispatcher), cleanly handing over any lease held by another actor on the
    /// same local surface while preserving `LeaseConflict` against external agents.
    pub(super) fn acquire_or_renew_lease_as(
        &self,
        key: &SemanticKey,
        actor: &Actor,
    ) -> Result<EditLease, ActionError> {
        let prev_local = self.local_lease_holders.borrow().get(key).cloned();
        if let Some(prev) = prev_local
            && &prev != actor
        {
            let _ = self.kernel.release_edit_lease(key.clone(), prev).wait();
        }
        let result = self
            .kernel
            .acquire_edit_lease(key.clone(), actor.clone(), self.lease_ttl_ticks)
            .wait();
        if result.is_ok() {
            self.local_lease_holders
                .borrow_mut()
                .insert(key.clone(), actor.clone());
            self.focused_key.set(Some(key.clone()));
        }
        let _ = self.sync_from_kernel();
        result
    }

    /// Releases the actor's `EditLease` for `key`, clears focus if it matches, and syncs the local
    /// snapshot.
    pub fn release_lease(&self, key: &SemanticKey) {
        let _ = self
            .kernel
            .release_edit_lease(key.clone(), self.actor.clone())
            .wait();
        if let Some(local_holder) = self.local_lease_holders.borrow_mut().remove(key)
            && local_holder != self.actor
        {
            let _ = self
                .kernel
                .release_edit_lease(key.clone(), local_holder)
                .wait();
        }
        if self.focused_key.get().as_ref() == Some(key) {
            self.focused_key.set(None);
        }
        let _ = self.sync_from_kernel();
    }

    /// Releases a specific local actor's `EditLease` for `key` and syncs the local snapshot.
    pub(super) fn release_lease_as(&self, key: &SemanticKey, actor: &Actor) -> bool {
        let released = self
            .kernel
            .release_edit_lease(key.clone(), actor.clone())
            .wait();
        let mut holders = self.local_lease_holders.borrow_mut();
        if holders.get(key) == Some(actor) {
            holders.remove(key);
        }
        drop(holders);
        if self.focused_key.get().as_ref() == Some(key) {
            self.focused_key.set(None);
        }
        let _ = self.sync_from_kernel();
        released
    }

    /// Releases all active `EditLease` entries held by the attached actor (and any local surface
    /// assistive actor), clears `focused_key`, and syncs the local snapshot. Returns the number of
    /// leases actually released.
    pub fn release_active_leases(&self) -> usize {
        let mut targets: HashSet<(SemanticKey, Actor)> = HashSet::new();
        if let Some(focused) = self.focused_key.get() {
            targets.insert((focused, self.actor.clone()));
        }
        let local_entries = std::mem::take(&mut *self.local_lease_holders.borrow_mut());
        for (key, holder) in local_entries {
            targets.insert((key, holder));
        }
        let latest = self.kernel.snapshot().wait();
        for lease in latest.active_leases {
            if lease.holder == self.actor {
                targets.insert((lease.target, self.actor.clone()));
            }
        }
        let mut released = 0;
        for (key, holder) in targets {
            if self.kernel.release_edit_lease(key, holder).wait() {
                released += 1;
            }
        }
        self.focused_key.set(None);
        let _ = self.sync_from_kernel();
        released
    }

    pub(super) fn drafts_snapshot(&self) -> BTreeMap<SemanticKey, String> {
        self.drafts.get()
    }

    pub(super) fn set_focused_key(&self, key: Option<SemanticKey>) {
        self.focused_key.set(key);
    }

    pub(super) fn set_last_notice(&self, notice: Option<String>) {
        self.last_notice.set(notice);
    }

    pub fn draft_for(&self, key: &SemanticKey, fallback: &str) -> String {
        self.drafts
            .get()
            .get(key)
            .cloned()
            .unwrap_or_else(|| fallback.to_string())
    }

    pub fn editor_for(&self, key: &SemanticKey, fallback: &str) -> TextEditor {
        self.editors
            .get()
            .get(key)
            .cloned()
            .unwrap_or_else(|| TextEditor::with_text(self.draft_for(key, fallback)))
    }

    pub fn edit_draft(
        &self,
        key: &SemanticKey,
        fallback: &str,
        edit: impl FnOnce(&mut TextEditor),
    ) -> TextEditor {
        let mut editors = self.editors.get();
        let entry = editors
            .entry(key.clone())
            .or_insert_with(|| TextEditor::with_text(self.draft_for(key, fallback)));
        edit(entry);
        let updated = entry.clone();
        self.editors.set(editors);
        let mut drafts = self.drafts.get();
        drafts.insert(key.clone(), updated.text.clone());
        self.drafts.set(drafts);
        updated
    }

    pub fn set_draft(&self, key: &SemanticKey, value: String) {
        let mut editors = self.editors.get();
        editors.insert(key.clone(), TextEditor::with_text(value.clone()));
        self.editors.set(editors);
        let mut map = self.drafts.get();
        map.insert(key.clone(), value);
        self.drafts.set(map);
    }

    pub fn clear_draft(&self, key: &SemanticKey) {
        let mut editors = self.editors.get();
        editors.remove(key);
        self.editors.set(editors);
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

    /// Renders a child `SemanticNode` through the default mapper while still honoring nested view
    /// overrides.
    pub fn render_node(&self, node: &SemanticNode) -> WidgetNode {
        map_semantic_node(node, self)
    }

    pub(super) fn override_for(&self, key: &SemanticKey) -> Option<&ViewOverrideFn> {
        self.overrides.get(key)
    }
}

/// Host-thread synchronization handle for pulling external `AgentKernel` updates into the UI
/// projection.
#[derive(Clone)]
pub struct KernelSurfaceSync {
    ctx: SemanticViewContext,
    dirty: Arc<AtomicBool>,
}

impl KernelSurfaceSync {
    pub(super) fn new(ctx: SemanticViewContext, dirty: Arc<AtomicBool>) -> Self {
        Self { ctx, dirty }
    }

    pub(super) fn view_context(&self) -> &SemanticViewContext {
        &self.ctx
    }

    pub fn kernel(&self) -> &KernelHandle {
        self.ctx.kernel()
    }

    pub fn actor(&self) -> &Actor {
        self.ctx.actor()
    }

    pub fn snapshot(&self) -> KernelSnapshot {
        self.ctx.snapshot()
    }

    pub fn last_notice(&self) -> Option<String> {
        self.ctx.last_notice()
    }

    pub fn focused_key(&self) -> Option<SemanticKey> {
        self.ctx.focused_key()
    }

    /// Pulls the latest snapshot into the UI thread `Signal` only if marked dirty by a kernel
    /// change.
    pub fn sync_if_dirty(&self) -> bool {
        if self.dirty.swap(false, Ordering::SeqCst) {
            self.ctx.sync_from_kernel()
        } else {
            false
        }
    }

    /// Clears the dirty flag and unconditionally pulls the latest snapshot from the kernel.
    pub fn sync_now(&self) -> bool {
        self.dirty.store(false, Ordering::SeqCst);
        self.ctx.sync_from_kernel()
    }

    pub fn revision(&self) -> Revision {
        self.ctx.snapshot().revision
    }

    pub fn pending_approvals(&self) -> Vec<ApprovalRecord> {
        self.ctx.pending_approvals()
    }

    pub fn decide_approval(
        &self,
        id: ApprovalId,
        decision: ApprovalDecision,
    ) -> Result<ApprovalResolution, ActionError> {
        self.ctx.try_decide_approval(id, decision)
    }

    pub fn release_active_leases(&self) -> usize {
        self.ctx.release_active_leases()
    }

    /// Subscribes to kernel changes, marking the surface dirty and invoking `wake` (e.g. an
    /// event-loop proxy) on each event.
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
