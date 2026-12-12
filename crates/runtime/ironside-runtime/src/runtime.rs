use std::collections::HashMap;

use ironside_component::{BuildContext, Component, WidgetNode};
use ironside_types::{IdGenerator, WidgetId};
use ironside_widget::{Widget, WidgetKind, WidgetTree};

use crate::adapter::{ReactiveAdapter, TrackedDependencies};

struct BuiltComponent {
    id: WidgetId,
    component: Box<dyn Component>,
    deps: TrackedDependencies,
}

struct BuildBuffer {
    nodes: HashMap<WidgetId, Widget>,
    components: Vec<BuiltComponent>,
}

impl BuildBuffer {
    fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            components: Vec::new(),
        }
    }
}

/// Runtime 主结构
pub struct Runtime {
    id_generator: IdGenerator,
    adapter: ReactiveAdapter,
    widget_tree: Option<WidgetTree>,
    mounted: HashMap<WidgetId, Box<dyn Component>>,
}

impl Runtime {
    /// 创建新的 Runtime
    pub fn new() -> Self {
        Self {
            id_generator: IdGenerator::new(),
            adapter: ReactiveAdapter::new(),
            widget_tree: None,
            mounted: HashMap::new(),
        }
    }

    /// 挂载根 Component，返回根 WidgetId
    pub fn mount<C: Component>(&mut self, root: C) -> WidgetId {
        self.unmount_tree();
        let mut buffer = BuildBuffer::new();
        let root_id = self.build_component(Box::new(root), None, &mut buffer);

        self.widget_tree = Some(WidgetTree::new(root_id, buffer.nodes));
        let mount_order = self.register_mounted(buffer.components);
        self.fire_on_mount(mount_order);
        root_id
    }

    fn unmount_tree(&mut self) {
        let mut unmounted = Vec::new();
        if let Some(tree) = self.widget_tree.take() {
            self.collect_unmounted_postorder(&tree, tree.root_id(), &mut unmounted);
            self.mounted.clear();
        }
        self.adapter.clear();
        for mut component in unmounted {
            component.on_unmount();
        }
    }

    fn collect_unmounted_postorder(
        &mut self,
        tree: &WidgetTree,
        id: WidgetId,
        out: &mut Vec<Box<dyn Component>>,
    ) {
        if let Some(widget) = tree.get(id) {
            for &child_id in widget.children() {
                self.collect_unmounted_postorder(tree, child_id, out);
            }
        }
        if let Some(component) = self.mounted.remove(&id) {
            out.push(component);
        }
    }

    fn detach_subtree(&mut self, id: WidgetId, out: &mut Vec<Box<dyn Component>>) {
        let children: Vec<WidgetId> = self
            .get_widget(id)
            .map(|widget| widget.children().to_vec())
            .unwrap_or_default();

        for child_id in children {
            self.detach_subtree(child_id, out);
        }

        self.adapter.remove_widget(id);
        if let Some(tree) = self.widget_tree.as_mut() {
            tree.remove(id);
        }
        if let Some(component) = self.mounted.remove(&id) {
            out.push(component);
        }
    }

    fn register_mounted(&mut self, built: Vec<BuiltComponent>) -> Vec<WidgetId> {
        let mut mount_order = Vec::with_capacity(built.len());
        for entry in built {
            self.adapter.set_dependencies(entry.id, entry.deps);
            self.mounted.insert(entry.id, entry.component);
            mount_order.push(entry.id);
        }
        mount_order
    }

    fn fire_on_mount(&mut self, mount_order: Vec<WidgetId>) {
        for id in mount_order {
            if let Some(component) = self.mounted.get_mut(&id) {
                component.on_mount();
            }
        }
    }

    fn build_component(
        &self,
        component: Box<dyn Component>,
        parent: Option<WidgetId>,
        buffer: &mut BuildBuffer,
    ) -> WidgetId {
        let id = self.id_generator.next_widget_id();
        let mut ctx = BuildContext::new(id);
        let (node, deps) = self.adapter.track_build(id, || component.build(&mut ctx));
        self.instantiate_node(id, parent, node, buffer);
        buffer.components.push(BuiltComponent {
            id,
            component,
            deps,
        });
        id
    }

    fn instantiate_node(
        &self,
        id: WidgetId,
        parent: Option<WidgetId>,
        node: WidgetNode,
        buffer: &mut BuildBuffer,
    ) {
        match node {
            WidgetNode::Empty => {
                buffer
                    .nodes
                    .insert(id, Widget::new(id, parent, WidgetKind::Empty, Vec::new()));
            }
            WidgetNode::Text { text } => {
                buffer.nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::Text(text), Vec::new()),
                );
            }
            WidgetNode::Placeholder { key } => {
                buffer.nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::Placeholder { key }, Vec::new()),
                );
            }
            WidgetNode::Container { children } => {
                let mut child_ids = Vec::with_capacity(children.len());
                for child in children {
                    let child_id = match child {
                        WidgetNode::Component { component, key: _ } => {
                            self.build_component(component, Some(id), buffer)
                        }
                        inline => {
                            let child_id = self.id_generator.next_widget_id();
                            self.instantiate_node(child_id, Some(id), inline, buffer);
                            child_id
                        }
                    };
                    child_ids.push(child_id);
                }
                buffer.nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::Container, child_ids),
                );
            }
            WidgetNode::Component { component, key: _ } => {
                let child_id = self.build_component(component, Some(id), buffer);
                buffer.nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::Component, vec![child_id]),
                );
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

    /// 刷新并重建所有受 Signal 变化影响的 Widget
    pub fn update(&mut self) {
        let Some(tree) = self.widget_tree.as_ref() else {
            self.adapter.clear();
            return;
        };

        let mut dirty_ids = self.adapter.dirty_snapshot();
        if dirty_ids.is_empty() {
            return;
        }

        // 按树深度自顶向下排序，保证祖先先于后代重建，避免同一轮刷新中重复构建将被替换的子树。
        dirty_ids.sort_by_key(|&id| (tree.depth(id), id.as_u64()));

        for id in dirty_ids {
            self.rebuild_widget(id);
        }
    }

    fn rebuild_widget(&mut self, id: WidgetId) {
        self.adapter.unmark_dirty(id);
        let Some(component) = self.mounted.get(&id) else {
            return;
        };
        let parent = self.get_widget(id).and_then(Widget::parent);

        // 先在临时缓冲区完成构建与子树实例化，保证 build 期间 panic 不会破坏旧树或丢失其余脏节点。
        let mut ctx = BuildContext::new(id);
        let (node, new_deps) = self.adapter.track_build(id, || component.build(&mut ctx));
        let mut buffer = BuildBuffer::new();
        self.instantiate_node(id, parent, node, &mut buffer);

        let old_children: Vec<WidgetId> = self
            .get_widget(id)
            .map(|widget| widget.children().to_vec())
            .unwrap_or_default();

        // 先将树状态、依赖订阅与 mounted 表原子提交到一致状态，再触发用户生命周期钩子。
        self.adapter.set_dependencies(id, new_deps);
        let mut unmounted_components = Vec::new();
        for child_id in old_children {
            self.detach_subtree(child_id, &mut unmounted_components);
        }

        if let Some(tree) = self.widget_tree.as_mut() {
            for widget in buffer.nodes.into_values() {
                tree.insert(widget);
            }
        }
        let mount_order = self.register_mounted(buffer.components);

        for mut component in unmounted_components {
            component.on_unmount();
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
