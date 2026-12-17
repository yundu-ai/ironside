use std::collections::HashSet;
use std::sync::Arc;

use ironside_core::component::{
    Clipboard, Component, Event, FocusEvent, Key, KeyboardEvent, Modifiers, PointerEvent,
    PointerEventKind,
};
use ironside_core::style::WidgetInteractionState;
use ironside_core::types::{Error, IdGenerator, WidgetId};
use ironside_core::widget::{Widget, WidgetTree};

use crate::{WidgetMap, WidgetSet};

use super::adapter::ReactiveAdapter;
use super::change::{ChangeNotifier, ChangeSubscription, WidgetChanges};
use super::clock::RuntimeClock;
use super::dispatch;
use super::keymap::{Keymap, MemoryClipboard};
use super::overlay::OverlayEntry;
use super::pointer::PointerTracker;
use super::reconcile::{BuiltComponent, MountedEntry, Reconciler};
use super::scroll::ScrollOffset;
use super::transition::TransitionManager;

pub struct Runtime {
    id_generator: IdGenerator,
    adapter: ReactiveAdapter,
    change_notifier: ChangeNotifier,
    pending_changes: WidgetChanges,
    widget_tree: Option<WidgetTree>,
    mounted: WidgetMap<MountedEntry>,
    focused_widget: Option<WidgetId>,
    pointer: PointerTracker,
    pub(super) clock: RuntimeClock,
    pub(super) clipboard: Arc<dyn Clipboard>,
    pub(super) keymap: Keymap,
    pub(super) scroll_offsets: WidgetMap<ScrollOffset>,
    pub(super) transitions: TransitionManager,
    pub(super) overlay_stack: Vec<OverlayEntry>,
}

impl Runtime {
    pub fn new() -> Self {
        Self {
            id_generator: IdGenerator::new(),
            adapter: ReactiveAdapter::new(),
            change_notifier: ChangeNotifier::new(),
            pending_changes: WidgetChanges::default(),
            widget_tree: None,
            mounted: WidgetMap::default(),
            focused_widget: None,
            pointer: PointerTracker::default(),
            clock: RuntimeClock::default(),
            clipboard: Arc::new(MemoryClipboard::new()),
            keymap: Keymap::default(),
            scroll_offsets: WidgetMap::default(),
            transitions: TransitionManager::default(),
            overlay_stack: Vec::new(),
        }
    }

    /// Mounts a root component, unmounting any existing tree first, and returns its `WidgetId`.
    pub fn mount<C: Component>(&mut self, root: C) -> WidgetId {
        self.unmount();
        let (root_id, plan) =
            Reconciler::new(&self.id_generator, &self.adapter, None, &self.mounted)
                .plan_mount(Box::new(root));

        self.widget_tree = Some(WidgetTree::new(root_id, plan.nodes));
        let mount_order = self.register_mounted(plan.new_components);
        self.fire_on_mount(mount_order);
        self.sync_overlay_stack();
        root_id
    }

    /// Unmounts the root component and all descendants in post-order, clearing focus and signal subscriptions.
    pub fn unmount(&mut self) {
        self.focused_widget = None;
        self.pointer.clear();
        self.clock.clear();
        self.scroll_offsets.clear();
        self.transitions.clear();
        self.overlay_stack.clear();
        let mut unmounted = Vec::new();
        if let Some(tree) = self.widget_tree.take() {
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
        self.scroll_offsets.remove(&id);
        self.transitions.remove_widget(id);
        if self.focused_widget == Some(id) {
            self.focused_widget = None;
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
        self.adapter.set_dependencies(id, entry.deps);
        self.mounted.insert(
            id,
            MountedEntry {
                component: entry.component,
                key: entry.key,
                outer_style: entry.outer_style,
                event_handlers: entry.event_handlers,
                focusable: entry.focusable,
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
        dispatch::dispatch_event(self.widget_tree.as_ref(), &self.mounted, event)
    }

    /// Dispatches a full-lifecycle pointer event, updating hover path (`Enter`/`Leave`), pressed
    /// flags, multi-click count, and active pointer capture routing.
    pub fn dispatch_pointer(
        &mut self,
        hit_target: Option<WidgetId>,
        mut event: PointerEvent,
    ) -> Result<(), Error> {
        if event.kind == PointerEventKind::Down && event.click_count <= 1 {
            event.click_count =
                self.clock
                    .record_click(event.pointer_id, event.button, event.position);
        }
        self.pointer
            .dispatch_pointer(self.widget_tree.as_ref(), &self.mounted, hit_target, event)
    }

    pub fn capture_pointer(&mut self, pointer_id: u64, widget_id: WidgetId) -> Result<(), Error> {
        self.pointer
            .capture_pointer(self.widget_tree.as_ref(), pointer_id, widget_id)
    }

    pub fn release_pointer_capture(&mut self, pointer_id: u64) {
        self.pointer.release_pointer_capture(pointer_id);
    }

    pub fn pointer_capture(&self, pointer_id: u64) -> Option<WidgetId> {
        self.pointer.pointer_capture(pointer_id)
    }

    pub fn hovered_widgets(&self) -> &[WidgetId] {
        self.pointer.hovered_widgets()
    }

    /// Resolves the active [`ironside_core::style::CursorShape`] from the innermost hovered widget.
    pub fn hovered_cursor(&self) -> ironside_core::style::CursorShape {
        let Some(tree) = self.widget_tree.as_ref() else {
            return ironside_core::style::CursorShape::Default;
        };
        for &id in self.pointer.hovered_widgets().iter().rev() {
            if let Some(cursor) = tree.get(id).and_then(|w| w.style()).and_then(|s| s.cursor) {
                return cursor;
            }
        }
        ironside_core::style::CursorShape::Default
    }

    pub fn set_disabled(&mut self, id: WidgetId, disabled: bool) {
        self.pointer.set_disabled(id, disabled);
    }

    pub fn is_disabled(&self, id: WidgetId) -> bool {
        self.pointer.is_disabled(id)
    }

    pub fn widget_state(&self, id: WidgetId) -> WidgetInteractionState {
        self.pointer.widget_state(id, self.focused_widget)
    }

    pub fn focused_widget(&self) -> Option<WidgetId> {
        self.focused_widget
    }

    pub fn is_focusable(&self, id: WidgetId) -> bool {
        self.mounted.get(&id).is_some_and(|entry| entry.focusable)
    }

    /// Walks upward from `id` (inclusive) to the root and returns the nearest focusable `WidgetId`.
    pub fn nearest_focusable(&self, id: WidgetId) -> Option<WidgetId> {
        let tree = self.widget_tree.as_ref()?;
        let mut current = Some(id);
        while let Some(cur) = current {
            let widget = tree.get(cur)?;
            if self.is_focusable(cur) {
                return Some(cur);
            }
            current = widget.parent();
        }
        None
    }

    /// Moves focus to `target`, dispatching a blur `FocusEvent` to the previous target and a focus event to the new one.
    pub fn set_focus(&mut self, target: Option<WidgetId>) -> Result<(), Error> {
        if let Some(id) = target {
            if self.get_widget(id).is_none() {
                return Err(Error::WidgetError(format!("widget {:?} not found", id)));
            }
        }

        if target == self.focused_widget {
            return Ok(());
        }

        let prev = self.focused_widget;
        self.focused_widget = target;

        if let Some(old_id) = prev {
            if self.get_widget(old_id).is_some() {
                self.dispatch_event(Event::Focus(FocusEvent {
                    widget_id: old_id,
                    focused: false,
                }))?;
            }
        }
        if let Some(new_id) = target {
            self.dispatch_event(Event::Focus(FocusEvent {
                widget_id: new_id,
                focused: true,
            }))?;
        }
        Ok(())
    }

    /// Advances focus to the next focusable widget in pre-order traversal, wrapping from last to first.
    pub fn focus_next(&mut self) -> Option<WidgetId> {
        self.cycle_focus(true)
    }

    /// Moves focus to the previous focusable widget in pre-order traversal, wrapping from first to last.
    pub fn focus_prev(&mut self) -> Option<WidgetId> {
        self.cycle_focus(false)
    }

    fn cycle_focus(&mut self, forward: bool) -> Option<WidgetId> {
        let focusables = self.collect_focusable_preorder();
        if focusables.is_empty() {
            let _ = self.set_focus(None);
            return None;
        }
        let current_idx = self
            .focused_widget
            .and_then(|cur| focusables.iter().position(|&id| id == cur));
        let next = match (forward, current_idx) {
            (true, Some(idx)) => focusables[(idx + 1) % focusables.len()],
            (true, None) => focusables[0],
            (false, Some(0)) | (false, None) => focusables[focusables.len() - 1],
            (false, Some(idx)) => focusables[idx - 1],
        };
        let _ = self.set_focus(Some(next));
        Some(next)
    }

    /// Routes untargeted keyboard input: `Escape` dismisses the topmost overlay when allowed,
    /// `Tab`/`Shift+Tab` cycle focus (trapped inside any active modal overlay), and other keys
    /// dispatch to the focused widget (returning `Ok(false)` if none).
    pub fn dispatch_keyboard(&mut self, key: Key, modifiers: Modifiers) -> Result<bool, Error> {
        if matches!(key, Key::Escape) && self.try_dismiss_on_escape()? {
            return Ok(true);
        }
        if matches!(key, Key::Tab) {
            self.cycle_focus(!modifiers.shift);
            return Ok(true);
        }

        if let Some(widget_id) = self.focused_widget {
            self.dispatch_event(Event::Keyboard(KeyboardEvent {
                widget_id,
                key,
                modifiers,
            }))?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn collect_focusable_preorder(&self) -> Vec<WidgetId> {
        let Some(tree) = self.widget_tree.as_ref() else {
            return Vec::new();
        };
        let start = self.top_modal_overlay().unwrap_or_else(|| tree.root_id());
        let mut out = Vec::new();
        self.collect_focusable_node(tree, start, &mut out);
        out
    }

    pub(super) fn collect_focusable_node(
        &self,
        tree: &WidgetTree,
        id: WidgetId,
        out: &mut Vec<WidgetId>,
    ) {
        let Some(widget) = tree.get(id) else {
            return;
        };
        if self.is_focusable(id) {
            out.push(id);
        }
        for &child_id in widget.children() {
            self.collect_focusable_node(tree, child_id, out);
        }
    }

    /// Rebuilds all widgets dirtied by signal writes, converging cascading hook updates up to a fixed pass limit.
    pub fn update(&mut self) {
        const MAX_UPDATE_PASSES: usize = 64;

        if self.widget_tree.is_none() {
            self.adapter.clear();
            return;
        }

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

        self.sync_overlay_stack();
        let changes = std::mem::take(&mut self.pending_changes);
        self.change_notifier.notify(&changes);
    }

    fn rebuild_widget(&mut self, id: WidgetId, rebuilt_in_pass: &mut WidgetSet) {
        self.adapter.unmark_dirty(id);
        let Some(rebuild) = Reconciler::new(
            &self.id_generator,
            &self.adapter,
            self.widget_tree.as_ref(),
            &self.mounted,
        )
        .plan_rebuild(id) else {
            return;
        };

        // Commit tree, subscriptions, and mounted state before firing lifecycle hooks so hook re-entrancy or panics cannot leave partial state.
        self.adapter.set_dependencies(id, rebuild.deps);
        if let Some(entry) = self.mounted.get_mut(&id) {
            entry.event_handlers = rebuild.event_handlers;
            entry.focusable = rebuild.focusable;
        }
        if self.focused_widget == Some(id) && !rebuild.focusable {
            self.focused_widget = None;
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

        for updated in plan.updated_components {
            let updated_focusable = updated.focusable;
            let updated_id = self.upsert_mounted(updated);
            if self.focused_widget == Some(updated_id) && !updated_focusable {
                self.focused_widget = None;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_runtime_creation() {
        let rt = Runtime::new();
        assert!(rt.widget_tree.is_none());
    }
}
