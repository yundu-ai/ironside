use std::collections::{HashMap, HashSet};

use ironside_component::{Component, Event};
use ironside_types::{Error, IdGenerator, WidgetId};
use ironside_widget::{Widget, WidgetTree};

use crate::adapter::ReactiveAdapter;
use crate::change::{ChangeNotifier, ChangeSubscription, WidgetChanges};
use crate::dispatch;
use crate::reconcile::{BuiltComponent, MountedEntry, Reconciler};

/// Runtime 主结构
pub struct Runtime {
    id_generator: IdGenerator,
    adapter: ReactiveAdapter,
    change_notifier: ChangeNotifier,
    pending_changes: WidgetChanges,
    widget_tree: Option<WidgetTree>,
    mounted: HashMap<WidgetId, MountedEntry>,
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
            mounted: HashMap::new(),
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
            },
        );
        id
    }

    fn register_mounted(&mut self, built: Vec<BuiltComponent>) -> Vec<WidgetId> {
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

    /// 刷新并重建所有受 Signal 变化影响的 Widget
    pub fn update(&mut self) {
        let Some(tree) = self.widget_tree.as_ref() else {
            self.adapter.clear();
            return;
        };

        let mut dirty_ids = self.adapter.dirty_snapshot();
        if !dirty_ids.is_empty() {
            // 按树深度自顶向下排序，保证祖先先于后代重建，避免同一轮刷新中重复构建已被对齐更新或移除的子树。
            dirty_ids.sort_by_key(|&id| (tree.depth(id), id.as_u64()));

            let mut rebuilt_in_pass = HashSet::new();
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

    fn rebuild_widget(&mut self, id: WidgetId, rebuilt_in_pass: &mut HashSet<WidgetId>) {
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
            let updated_id = self.upsert_mounted(updated);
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
