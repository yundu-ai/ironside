use std::collections::HashSet;

use ironside_core::component::{Component, Event, FocusEvent, Key, KeyboardEvent, Modifiers};
use ironside_core::types::{Error, IdGenerator, WidgetId};
use ironside_core::widget::{Widget, WidgetTree};

use crate::{WidgetMap, WidgetSet};

use super::adapter::ReactiveAdapter;
use super::change::{ChangeNotifier, ChangeSubscription, WidgetChanges};
use super::dispatch;
use super::reconcile::{BuiltComponent, MountedEntry, Reconciler};

/// Runtime 主结构
pub struct Runtime {
    id_generator: IdGenerator,
    adapter: ReactiveAdapter,
    change_notifier: ChangeNotifier,
    pending_changes: WidgetChanges,
    widget_tree: Option<WidgetTree>,
    mounted: WidgetMap<MountedEntry>,
    focused_widget: Option<WidgetId>,
}

impl Runtime {
    /// 创建新的 Runtime
    pub fn new() -> Self {
        Self {
            id_generator: IdGenerator::new(),
            adapter: ReactiveAdapter::new(),
            change_notifier: ChangeNotifier::new(),
            pending_changes: WidgetChanges::default(),
            widget_tree: None,
            mounted: WidgetMap::default(),
            focused_widget: None,
        }
    }

    /// 挂载根 Component，返回根 WidgetId
    pub fn mount<C: Component>(&mut self, root: C) -> WidgetId {
        self.unmount();
        let (root_id, plan) =
            Reconciler::new(&self.id_generator, &self.adapter, None, &self.mounted)
                .plan_mount(Box::new(root));

        self.widget_tree = Some(WidgetTree::new(root_id, plan.nodes));
        let mount_order = self.register_mounted(plan.new_components);
        self.fire_on_mount(mount_order);
        root_id
    }

    /// 显式卸载根 Component 及其全部后代 Widget，并清理所有 Signal 订阅
    pub fn unmount(&mut self) {
        self.focused_widget = None;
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

    /// 获取当前 Widget Tree 快照
    pub fn widget_tree(&self) -> Option<&WidgetTree> {
        self.widget_tree.as_ref()
    }

    /// 按 WidgetId 查询已挂载的 Widget
    pub fn get_widget(&self, id: WidgetId) -> Option<&Widget> {
        self.widget_tree.as_ref().and_then(|tree| tree.get(id))
    }

    /// 订阅每次 `update()` 刷新后的 Widget 变化通知（无变化时不触发）
    pub fn subscribe_changes(
        &self,
        listener: impl Fn(&WidgetChanges) + 'static,
    ) -> ChangeSubscription {
        self.change_notifier.subscribe(listener)
    }

    /// 向目标 WidgetId 分发事件，并沿祖先链冒泡（`WindowEvent` 不参与冒泡）
    pub fn dispatch_event(&self, event: Event) -> Result<(), Error> {
        dispatch::dispatch_event(self.widget_tree.as_ref(), &self.mounted, event)
    }

    /// 返回当前聚焦的 `WidgetId`（若有）。
    pub fn focused_widget(&self) -> Option<WidgetId> {
        self.focused_widget
    }

    /// 查询指定 `WidgetId` 当前是否声明为可聚焦。
    pub fn is_focusable(&self, id: WidgetId) -> bool {
        self.mounted.get(&id).is_some_and(|entry| entry.focusable)
    }

    /// 沿 `id -> parent -> ... -> root` 向上查找最近的可聚焦 `WidgetId`。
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

    /// 设置当前焦点目标；焦点变更时自动向旧焦点派发失焦事件、向新焦点派发聚焦事件。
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

    /// 按 `WidgetTree` 前序遍历顺序将焦点移动到下一个可聚焦节点（末尾循环到首个）。
    pub fn focus_next(&mut self) -> Option<WidgetId> {
        self.cycle_focus(true)
    }

    /// 按 `WidgetTree` 前序遍历逆序将焦点移动到上一个可聚焦节点（首个循环到末尾）。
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

    /// 路由无显式目标的键盘输入：`Tab` / `Shift+Tab` 执行焦点轮转，其余按键派发给当前焦点节点。
    pub fn dispatch_keyboard(&mut self, key: Key, modifiers: Modifiers) -> Result<bool, Error> {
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
        let mut out = Vec::new();
        self.collect_focusable_node(tree, tree.root_id(), &mut out);
        out
    }

    fn collect_focusable_node(&self, tree: &WidgetTree, id: WidgetId, out: &mut Vec<WidgetId>) {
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

    /// 刷新并重建所有受 Signal 变化影响的 Widget（包含单轮内由钩子触发的级联更新，并设上限防环）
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
            // 按树深度自顶向下排序，保证祖先先于后代重建，避免同一轮刷新中重复构建已被对齐更新或移除的子树。
            dirty_ids.sort_by_key(|&id| (tree.depth(id), id.as_u64()));

            let mut rebuilt_in_pass = WidgetSet::default();
            for id in dirty_ids {
                if rebuilt_in_pass.contains(&id) {
                    continue;
                }
                self.rebuild_widget(id, &mut rebuilt_in_pass);
            }
        }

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

        // 先将树状态、依赖订阅、事件处理器与 mounted 表原子提交到一致状态，再触发用户生命周期钩子。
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
