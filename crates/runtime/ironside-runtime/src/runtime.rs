use std::collections::HashMap;

use ironside_component::{BuildContext, Component, WidgetNode};
use ironside_types::{IdGenerator, WidgetId};
use ironside_widget::{Widget, WidgetKind, WidgetTree};

/// Runtime 主结构
pub struct Runtime {
    id_generator: IdGenerator,
    widget_tree: Option<WidgetTree>,
    mounted: HashMap<WidgetId, Box<dyn Component>>,
}

impl Runtime {
    /// 创建新的 Runtime
    pub fn new() -> Self {
        Self {
            id_generator: IdGenerator::new(),
            widget_tree: None,
            mounted: HashMap::new(),
        }
    }

    /// 挂载根 Component，返回根 WidgetId
    pub fn mount<C: Component>(&mut self, root: C) -> WidgetId {
        self.unmount_tree();
        let mut nodes = HashMap::new();
        let mut built_components = Vec::new();
        let root_id = self.build_component(Box::new(root), None, &mut nodes, &mut built_components);

        let tree = WidgetTree::new(root_id, nodes);
        let mut mount_order = Vec::with_capacity(built_components.len());
        for (id, component) in built_components {
            self.mounted.insert(id, component);
            mount_order.push(id);
        }
        self.widget_tree = Some(tree);

        for id in mount_order {
            if let Some(component) = self.mounted.get_mut(&id) {
                component.on_mount();
            }
        }
        root_id
    }

    fn unmount_tree(&mut self) {
        if let Some(tree) = self.widget_tree.take() {
            self.unmount_subtree(&tree, tree.root_id());
            self.mounted.clear();
        }
    }

    fn unmount_subtree(&mut self, tree: &WidgetTree, id: WidgetId) {
        if let Some(widget) = tree.get(id) {
            for &child_id in widget.children() {
                self.unmount_subtree(tree, child_id);
            }
        }
        if let Some(mut component) = self.mounted.remove(&id) {
            component.on_unmount();
        }
    }

    fn build_component(
        &self,
        component: Box<dyn Component>,
        parent: Option<WidgetId>,
        nodes: &mut HashMap<WidgetId, Widget>,
        built_components: &mut Vec<(WidgetId, Box<dyn Component>)>,
    ) -> WidgetId {
        let id = self.id_generator.next_widget_id();
        let mut ctx = BuildContext::new(id);
        let node = component.build(&mut ctx);
        self.instantiate_node(id, parent, node, nodes, built_components);
        built_components.push((id, component));
        id
    }

    fn instantiate_node(
        &self,
        id: WidgetId,
        parent: Option<WidgetId>,
        node: WidgetNode,
        nodes: &mut HashMap<WidgetId, Widget>,
        built_components: &mut Vec<(WidgetId, Box<dyn Component>)>,
    ) {
        match node {
            WidgetNode::Empty => {
                nodes.insert(id, Widget::new(id, parent, WidgetKind::Empty, Vec::new()));
            }
            WidgetNode::Text { text } => {
                nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::Text(text), Vec::new()),
                );
            }
            WidgetNode::Placeholder { key } => {
                nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::Placeholder { key }, Vec::new()),
                );
            }
            WidgetNode::Container { children } => {
                let mut child_ids = Vec::with_capacity(children.len());
                for child in children {
                    let child_id = match child {
                        WidgetNode::Component { component, key: _ } => {
                            self.build_component(component, Some(id), nodes, built_components)
                        }
                        inline => {
                            let child_id = self.id_generator.next_widget_id();
                            self.instantiate_node(
                                child_id,
                                Some(id),
                                inline,
                                nodes,
                                built_components,
                            );
                            child_id
                        }
                    };
                    child_ids.push(child_id);
                }
                nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::Container, child_ids),
                );
            }
            WidgetNode::Component { component, key: _ } => {
                let child_id = self.build_component(component, Some(id), nodes, built_components);
                nodes.insert(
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

    /// 触发更新
    pub fn update(&mut self) {
        // TODO: 实现更新逻辑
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
