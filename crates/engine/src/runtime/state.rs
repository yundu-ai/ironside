use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use ironside_core::component::{Clipboard, Component, Event};
use ironside_core::semantic::SemanticKey;
use ironside_core::types::{Error, IdGenerator, WidgetId};
use ironside_core::widget::{Widget, WidgetTree};

use crate::{WidgetMap, WidgetSet};

use super::adapter::ReactiveAdapter;
use super::change::{ChangeNotifier, ChangeSubscription, WidgetChanges};
use super::clock::RuntimeClock;
use super::dirty::{DeferredTimerQueue, DeferredTimerScope, RuntimeDirtyFlags};
use super::dispatch;
use super::dnd::DragDropState;
use super::keymap::{Keymap, MemoryClipboard};
use super::motion::TransitionManager;
use super::overlay::OverlayEntry;
use super::pointer::PointerTracker;
use super::reconcile::{BuiltComponent, MountedEntry, Reconciler};
use super::scroll::{ScrollOffset, ScrollbarDragState};

pub struct Runtime {
    id_generator: IdGenerator,
    adapter: ReactiveAdapter,
    change_notifier: ChangeNotifier,
    pending_changes: WidgetChanges,
    pub(super) widget_tree: Option<WidgetTree>,
    pub(super) mounted: WidgetMap<MountedEntry>,
    pub(super) focused_widget: Option<WidgetId>,
    pub(super) pointer: PointerTracker,
    pub(super) active_drag: Option<DragDropState>,
    pub(super) clock: RuntimeClock,
    pub(super) clipboard: Arc<dyn Clipboard>,
    pub(super) keymap: Keymap,
    pub(super) scroll_offsets: WidgetMap<ScrollOffset>,
    saved_scroll_offsets: HashMap<SemanticKey, ScrollOffset>,
    pub(super) scrollbar_drag: Option<ScrollbarDragState>,
    pub(super) viewport_offset: (f32, f32),
    pub(super) transitions: TransitionManager,
    pub(super) overlay_stack: Vec<OverlayEntry>,
    pub(super) dirty_flags: RuntimeDirtyFlags,
    pub(super) deferred_timers: Rc<RefCell<DeferredTimerQueue>>,
    pub(super) accessibility_prefs: ironside_core::a11y::AccessibilityPreferences,
    pub(super) viewport_env: ironside_core::viewport::ViewportEnvironment,
}

impl Runtime {
    pub fn new() -> Self {
        let deferred_timers = Rc::new(RefCell::new(DeferredTimerQueue::default()));
        Self {
            id_generator: IdGenerator::new(),
            adapter: ReactiveAdapter::new(),
            change_notifier: ChangeNotifier::new(),
            pending_changes: WidgetChanges::default(),
            widget_tree: None,
            mounted: WidgetMap::default(),
            focused_widget: None,
            pointer: PointerTracker::default(),
            active_drag: None,
            clock: RuntimeClock::default(),
            clipboard: Arc::new(MemoryClipboard::new()),
            keymap: Keymap::default(),
            scroll_offsets: WidgetMap::default(),
            saved_scroll_offsets: HashMap::new(),
            scrollbar_drag: None,
            viewport_offset: (0.0, 0.0),
            transitions: TransitionManager::with_deferred_timers(Rc::clone(&deferred_timers)),
            overlay_stack: Vec::new(),
            dirty_flags: RuntimeDirtyFlags::NONE,
            deferred_timers,
            accessibility_prefs: ironside_core::a11y::AccessibilityPreferences::default(),
            viewport_env: ironside_core::viewport::ViewportEnvironment::default(),
        }
    }

    /// Mounts a root component, unmounting any existing tree first, and returns its `WidgetId`.
    pub fn mount<C: Component>(&mut self, root: C) -> WidgetId {
        self.unmount();
        let (root_id, plan) = {
            let _timer_scope = DeferredTimerScope::enter(&self.deferred_timers, self.clock.now());
            Reconciler::new(
                &self.id_generator,
                &self.adapter,
                None,
                &self.mounted,
                None,
                &self.clock.caret,
            )
            .plan_mount(Box::new(root))
        };

        self.widget_tree = Some(WidgetTree::new(root_id, plan.nodes));
        let mount_order = self.register_mounted(plan.new_components);
        self.fire_on_mount(mount_order);
        self.sync_overlay_stack();
        self.sync_declarative_transitions();
        self.mark_dirty(RuntimeDirtyFlags::WIDGET_TREE);
        self.flush_deferred_timers();
        root_id
    }

    /// Unmounts the root component and all descendants in post-order, clearing focus and signal subscriptions.
    pub fn unmount(&mut self) {
        if let Some(focused_id) = self.focused_widget.take() {
            self.dispatch_blur_for_unmount(focused_id);
            self.mark_dirty(RuntimeDirtyFlags::FOCUS);
        }
        self.pointer.clear();
        self.active_drag = None;
        self.clock.clear();
        self.deferred_timers.borrow_mut().clear();
        self.scroll_offsets.clear();
        self.saved_scroll_offsets.clear();
        self.scrollbar_drag = None;
        self.viewport_offset = (0.0, 0.0);
        self.transitions.clear();
        if !self.overlay_stack.is_empty() {
            self.overlay_stack.clear();
            self.mark_dirty(RuntimeDirtyFlags::OVERLAY);
        }
        let mut unmounted = Vec::new();
        if let Some(tree) = self.widget_tree.take() {
            self.mark_dirty(RuntimeDirtyFlags::WIDGET_TREE);
            self.collect_unmounted_postorder(&tree, tree.root_id(), &mut unmounted);
            self.mounted.clear();
        }
        self.pending_changes = WidgetChanges::default();
        self.adapter.clear();
        for mut entry in unmounted {
            entry.component.on_unmount();
        }
    }

    fn collect_unmounted_postorder(
        &mut self,
        tree: &WidgetTree,
        id: WidgetId,
        out: &mut Vec<MountedEntry>,
    ) {
        if let Some(widget) = tree.get(id) {
            for &child_id in widget.children() {
                self.collect_unmounted_postorder(tree, child_id, out);
            }
        }
        if let Some(entry) = self.mounted.remove(&id) {
            out.push(entry);
        }
    }

    fn detach_subtree(
        &mut self,
        id: WidgetId,
        removed_ids: &mut HashSet<WidgetId>,
        out: &mut Vec<MountedEntry>,
    ) {
        let children: Vec<WidgetId> = self
            .get_widget(id)
            .map(|widget| widget.children().to_vec())
            .unwrap_or_default();

        for child_id in children {
            self.detach_subtree(child_id, removed_ids, out);
        }

        self.adapter.remove_widget(id);
        self.pointer.remove_widget(id);
        self.clear_drag_on_detach(id);
        self.cancel_deferred_timers_for_widget(id);
        let scroll_meta = self.get_widget(id).and_then(|widget| {
            let key = widget.semantic_key()?.clone();
            Some((key, super::scroll::is_scrollable(widget)))
        });
        let removed_offset = self.scroll_offsets.remove(&id);
        if let Some((key, scrollable)) = scroll_meta {
            if let Some(offset) = removed_offset {
                self.saved_scroll_offsets.insert(key, offset);
            } else if scrollable {
                self.saved_scroll_offsets.remove(&key);
            }
        }
        self.transitions.remove_widget(id);
        if self.focused_widget == Some(id) {
            self.dispatch_blur_for_unmount(id);
            self.focused_widget = None;
            self.mark_dirty(RuntimeDirtyFlags::FOCUS);
        }
        if let Some(tree) = self.widget_tree.as_mut() {
            if tree.remove(id).is_some() {
                removed_ids.insert(id);
            }
        }
        if let Some(entry) = self.mounted.remove(&id) {
            out.push(entry);
        }
    }

    fn upsert_mounted(&mut self, entry: BuiltComponent) -> WidgetId {
        let id = entry.id;
        let scope = entry
            .scope
            .or_else(|| self.mounted.remove(&id).map(|old| old.scope))
            .unwrap_or_default();
        self.adapter.set_dependencies(id, entry.deps);
        self.mounted.insert(
            id,
            MountedEntry {
                component: entry.component,
                key: entry.key,
                outer_style: entry.outer_style,
                event_handlers: entry.event_handlers,
                capture_handlers: entry.capture_handlers,
                focusable: entry.focusable,
                tab_index: entry.tab_index,
                inert: entry.inert,
                local_state: entry.local_state,
                scope,
            },
        );
        id
    }

    fn register_mounted(&mut self, built: Vec<BuiltComponent>) -> Vec<WidgetId> {
        self.mounted.reserve(built.len());
        self.adapter.reserve(built.len());
        let mut mount_order = Vec::with_capacity(built.len());
        for entry in built {
            mount_order.push(self.upsert_mounted(entry));
        }
        mount_order
    }

    fn fire_on_mount(&mut self, mount_order: Vec<WidgetId>) {
        for id in mount_order {
            if let Some(entry) = self.mounted.get_mut(&id) {
                entry.component.on_mount();
            }
        }
    }

    pub fn widget_tree(&self) -> Option<&WidgetTree> {
        self.widget_tree.as_ref()
    }

    pub fn get_widget(&self, id: WidgetId) -> Option<&Widget> {
        self.widget_tree.as_ref().and_then(|tree| tree.get(id))
    }

    /// Subscribes to post-`update()` widget changes; not invoked when no changes occurred.
    pub fn subscribe_changes(
        &self,
        listener: impl Fn(&WidgetChanges) + 'static,
    ) -> ChangeSubscription {
        self.change_notifier.subscribe(listener)
    }

    /// Dispatches an event to its target widget and bubbles up the ancestor chain (`WindowEvent`,
    /// `PointerEventKind::Enter`, and `PointerEventKind::Leave` do not bubble).
    pub fn dispatch_event(&self, event: Event) -> Result<(), Error> {
        self.dispatch_event_with_handled(event).map(|_| ())
    }

    /// Dispatches an event to its target widget and bubbles up the ancestor chain, returning
    /// `true` when a handler consumed it with `EventPropagation::Stop`.
    pub fn dispatch_event_handled(&self, event: Event) -> Result<bool, Error> {
        self.dispatch_event_with_handled(event)
    }

    pub(super) fn dispatch_event_with_handled(&self, event: Event) -> Result<bool, Error> {
        self.dispatch_event_outcome(event)
            .map(dispatch::DispatchOutcome::is_handled)
    }

    pub(super) fn dispatch_event_outcome(
        &self,
        event: Event,
    ) -> Result<dispatch::DispatchOutcome, Error> {
        self.restart_caret_on_input(&event);
        let _timer_scope = DeferredTimerScope::enter(&self.deferred_timers, self.clock.now());
        dispatch::dispatch_event_outcome(self.widget_tree.as_ref(), &self.mounted, event)
    }

    pub fn set_viewport_offset(&mut self, offset: (f32, f32)) {
        let next = (
            if offset.0.is_finite() { offset.0 } else { 0.0 },
            if offset.1.is_finite() { offset.1 } else { 0.0 },
        );
        if (next.0 - self.viewport_offset.0).abs() > 1e-4
            || (next.1 - self.viewport_offset.1).abs() > 1e-4
        {
            self.viewport_offset = next;
            self.mark_dirty(RuntimeDirtyFlags::SCROLL);
        }
    }

    pub fn viewport_offset(&self) -> (f32, f32) {
        self.viewport_offset
    }

    /// Rebuilds all widgets dirtied by signal writes, converging cascading hook updates up to a fixed pass limit.
    pub fn update(&mut self) {
        const MAX_UPDATE_PASSES: usize = 64;

        if self.widget_tree.is_none() {
            self.adapter.clear();
            return;
        }

        #[cfg(feature = "debug")]
        let _debug_span = ironside_debug::debug_span!(
            ironside_debug::DebugLayer::Engine,
            ironside_debug::DebugEventKind::WidgetRebuild,
            "ui.runtime.update",
            "reconcile dirty widgets"
        );

        {
            let _timer_scope = DeferredTimerScope::enter(&self.deferred_timers, self.clock.now());
            for _ in 0..MAX_UPDATE_PASSES {
                let mut dirty_ids = self.adapter.dirty_snapshot();
                if dirty_ids.is_empty() {
                    break;
                }
                let Some(tree) = self.widget_tree.as_ref() else {
                    self.adapter.clear();
                    return;
                };
                // Rebuild top-down by tree depth so dirty ancestors reconcile or unmount descendants before doomed children can rebuild.
                dirty_ids.sort_by_key(|&id| (tree.depth(id), id.as_u64()));

                let mut rebuilt_in_pass = WidgetSet::default();
                for id in dirty_ids {
                    if rebuilt_in_pass.contains(&id) {
                        continue;
                    }
                    self.rebuild_widget(id, &mut rebuilt_in_pass);
                }
            }
        }

        self.flush_deferred_timers();
        self.sync_overlay_stack();
        let changes = std::mem::take(&mut self.pending_changes);
        if !changes.is_empty() {
            self.mark_dirty(RuntimeDirtyFlags::WIDGET_TREE);
            self.sync_declarative_transitions();
        }
        #[cfg(feature = "debug")]
        {
            ironside_debug::debug_span_record!(
                _debug_span;
                "widgets.added" => changes.added.len(),
                "widgets.rebuilt" => changes.rebuilt.len(),
                "widgets.removed" => changes.removed.len(),
            );
            if !changes.is_empty() {
                ironside_debug::debug_counter!(
                    ironside_debug::DebugLayer::Engine,
                    "ui.widgets.rebuilt",
                    changes.rebuilt.len() as f64
                );
                ironside_debug::debug_counter!(
                    ironside_debug::DebugLayer::Engine,
                    "ui.widgets.added",
                    changes.added.len() as f64
                );
                ironside_debug::debug_counter!(
                    ironside_debug::DebugLayer::Engine,
                    "ui.widgets.removed",
                    changes.removed.len() as f64
                );
            }
        }
        self.change_notifier.notify(&changes);
    }

    fn rebuild_widget(&mut self, id: WidgetId, rebuilt_in_pass: &mut WidgetSet) {
        self.adapter.unmark_dirty(id);
        let Some(rebuild) = Reconciler::new(
            &self.id_generator,
            &self.adapter,
            self.widget_tree.as_ref(),
            &self.mounted,
            self.focused_widget,
            &self.clock.caret,
        )
        .plan_rebuild(id) else {
            return;
        };

        // Commit tree, subscriptions, and mounted state before firing lifecycle hooks so hook re-entrancy or panics cannot leave partial state.
        let rebuild_inert = rebuild.inert;
        self.adapter.set_dependencies(id, rebuild.deps);
        if let Some(entry) = self.mounted.get_mut(&id) {
            entry.event_handlers = rebuild.event_handlers;
            entry.capture_handlers = rebuild.capture_handlers;
            entry.focusable = rebuild.focusable;
            entry.tab_index = rebuild.tab_index;
            entry.inert = rebuild_inert;
        }
        if let Some(focused_id) = self.focused_widget
            && ((focused_id == id && !self.is_focusable(id))
                || (rebuild_inert && self.is_descendant_of(focused_id, id)))
        {
            self.dispatch_blur_for_unmount(focused_id);
            self.focused_widget = None;
            self.mark_dirty(RuntimeDirtyFlags::FOCUS);
        }
        let plan = rebuild.plan;

        let mut removed_ids = HashSet::new();
        let mut unmounted_components = Vec::new();
        for old_root in plan.unclaimed_old_subtrees {
            self.detach_subtree(old_root, &mut removed_ids, &mut unmounted_components);
        }

        if let Some(tree) = self.widget_tree.as_mut() {
            for widget in plan.nodes.into_values() {
                tree.insert(widget);
            }
        }
        if !self.saved_scroll_offsets.is_empty()
            && let Some(tree) = self.widget_tree.as_ref()
        {
            for &added_id in &plan.added_ids {
                if let Some(widget) = tree.get(added_id)
                    && super::scroll::is_scrollable(widget)
                    && let Some(key) = widget.semantic_key()
                    && let Some(&saved) = self.saved_scroll_offsets.get(key)
                {
                    self.scroll_offsets.insert(added_id, saved);
                }
            }
        }

        for updated in plan.updated_components {
            let updated_inert = updated.inert;
            let updated_id = self.upsert_mounted(updated);
            if let Some(focused_id) = self.focused_widget
                && ((focused_id == updated_id && !self.is_focusable(updated_id))
                    || (updated_inert && self.is_descendant_of(focused_id, updated_id)))
            {
                self.dispatch_blur_for_unmount(focused_id);
                self.focused_widget = None;
                self.mark_dirty(RuntimeDirtyFlags::FOCUS);
            }
            self.adapter.unmark_dirty(updated_id);
        }

        let mount_order = self.register_mounted(plan.new_components);
        rebuilt_in_pass.extend(&plan.rebuilt_ids);
        self.pending_changes
            .merge(plan.added_ids, removed_ids, plan.rebuilt_ids);

        for mut entry in unmounted_components {
            entry.component.on_unmount();
        }
        self.fire_on_mount(mount_order);
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new()
    }
}
