use std::collections::HashMap;

use ironside_geometry::Rect;
use ironside_style::Style;
use ironside_types::WidgetId;

use crate::geometry::{ComputedGeometry, Constraints};
use crate::taffy_map::{
    constraints_to_available_space, is_stack_layout, to_root_taffy_style, to_taffy_style,
};
use crate::text::TextMeasurer;

#[derive(Debug, Clone)]
struct NodeContext {
    text: Option<String>,
    style: Option<Style>,
}

#[derive(Debug, Clone)]
struct NodeEntry {
    taffy_node: taffy::NodeId,
    style: Option<Style>,
    parent: Option<WidgetId>,
    children: Vec<WidgetId>,
    parent_is_stack: bool,
}

/// 基于 Taffy 的逻辑坐标布局树。
///
/// 维护 `WidgetId` 到内部 Taffy 节点的映射，执行 Flex / Stack 布局计算，
/// 并将每个可达节点的结果累加为全局逻辑坐标 `ComputedGeometry`。
pub struct LayoutTree {
    taffy: taffy::TaffyTree<NodeContext>,
    nodes: HashMap<WidgetId, NodeEntry>,
    computed: HashMap<WidgetId, ComputedGeometry>,
    root: Option<WidgetId>,
    constrained_root: Option<WidgetId>,
}

impl LayoutTree {
    /// 创建空的布局树（关闭像素取整以保持逻辑坐标精度）。
    pub fn new() -> Self {
        let mut taffy = taffy::TaffyTree::new();
        taffy.disable_rounding();

        Self {
            taffy,
            nodes: HashMap::new(),
            computed: HashMap::new(),
            root: None,
            constrained_root: None,
        }
    }

    /// 插入或更新叶子节点（可选附着样式与待测文本）。
    pub fn upsert_leaf(&mut self, id: WidgetId, style: Option<Style>, text: Option<String>) {
        let context = text.map(|content| NodeContext {
            text: Some(content),
            style: style.clone(),
        });

        if let Some(existing) = self.nodes.get(&id).cloned() {
            if !existing.children.is_empty() {
                let was_stack = is_stack_layout(existing.style.as_ref());
                self.detach_children(&existing.children, was_stack);
                let _ = self.taffy.set_children(existing.taffy_node, &[]);
            }

            let taffy_style = to_taffy_style(style.as_ref(), existing.parent_is_stack);
            let _ = self.taffy.set_style(existing.taffy_node, taffy_style);
            let _ = self.taffy.set_node_context(existing.taffy_node, context);

            if let Some(entry) = self.nodes.get_mut(&id) {
                entry.style = style;
                entry.children.clear();
            }
            if self.constrained_root == Some(id) {
                self.constrained_root = None;
            }
            return;
        }

        let taffy_style = to_taffy_style(style.as_ref(), false);
        let taffy_node = match context {
            Some(ctx) => self
                .taffy
                .new_leaf_with_context(taffy_style, ctx)
                .expect("taffy new_leaf_with_context should succeed"),
            None => self
                .taffy
                .new_leaf(taffy_style)
                .expect("taffy new_leaf should succeed"),
        };

        self.nodes.insert(
            id,
            NodeEntry {
                taffy_node,
                style,
                parent: None,
                children: Vec::new(),
                parent_is_stack: false,
            },
        );
    }

    /// 插入或更新容器节点及其有序子节点列表。
    pub fn upsert_container(&mut self, id: WidgetId, style: Option<Style>, children: &[WidgetId]) {
        let new_is_stack = is_stack_layout(style.as_ref());

        // 若旧子节点被移出容器，先解除其父子关系和 Stack 子项标记。
        if let Some(existing) = self.nodes.get(&id).cloned() {
            let was_stack = is_stack_layout(existing.style.as_ref());
            let removed_children: Vec<WidgetId> = existing
                .children
                .into_iter()
                .filter(|old_child| !children.contains(old_child))
                .collect();
            if !removed_children.is_empty() {
                self.detach_children(&removed_children, was_stack);
            }
        }

        // 确保全部子节点均存在，并脱离其原先可能归属的其他父容器。
        let mut child_taffy_nodes = Vec::with_capacity(children.len());
        for &child_id in children {
            let child_taffy = self.ensure_placeholder_node(child_id);
            child_taffy_nodes.push(child_taffy);

            if let Some(prev_parent) = self.nodes.get(&child_id).and_then(|entry| entry.parent) {
                if prev_parent != id {
                    self.remove_child_reference(prev_parent, child_id);
                }
            }
        }

        if let Some(existing) = self.nodes.get(&id).cloned() {
            let taffy_style = to_taffy_style(style.as_ref(), existing.parent_is_stack);
            let _ = self.taffy.set_style(existing.taffy_node, taffy_style);
            let _ = self.taffy.set_node_context(existing.taffy_node, None);
            let _ = self
                .taffy
                .set_children(existing.taffy_node, &child_taffy_nodes);

            if let Some(entry) = self.nodes.get_mut(&id) {
                entry.style = style;
                entry.children = children.to_vec();
            }
            if self.constrained_root == Some(id) {
                self.constrained_root = None;
            }
        } else {
            let taffy_style = to_taffy_style(style.as_ref(), false);
            let taffy_node = self
                .taffy
                .new_with_children(taffy_style, &child_taffy_nodes)
                .expect("taffy new_with_children should succeed");

            self.nodes.insert(
                id,
                NodeEntry {
                    taffy_node,
                    style,
                    parent: None,
                    children: children.to_vec(),
                    parent_is_stack: false,
                },
            );
        }

        // 同步所有直接子节点的父指针与 Stack 子项定位属性。
        for &child_id in children {
            self.update_child_parent(child_id, Some(id), new_is_stack);
        }
    }

    /// 从布局树与内部 Taffy 树中彻底移除节点。
    pub fn remove_node(&mut self, id: WidgetId) {
        let Some(entry) = self.nodes.remove(&id) else {
            return;
        };

        let parent_taffy = entry.parent.and_then(|parent_id| {
            let parent = self.nodes.get_mut(&parent_id)?;
            parent.children.retain(|child| *child != id);
            Some(parent.taffy_node)
        });

        let was_stack = is_stack_layout(entry.style.as_ref());
        self.detach_children(&entry.children, was_stack);

        let _ = self.taffy.remove(entry.taffy_node);
        if let Some(parent_taffy) = parent_taffy {
            // Taffy 0.5 的 remove() 不会自动标脏父节点缓存，需显式 mark_dirty。
            let _ = self.taffy.mark_dirty(parent_taffy);
        }
        self.computed.remove(&id);

        if self.root == Some(id) {
            self.root = None;
        }
        if self.constrained_root == Some(id) {
            self.constrained_root = None;
        }
    }

    /// 设置当前布局树的根节点。
    pub fn set_root(&mut self, root: Option<WidgetId>) {
        if self.constrained_root != root {
            self.restore_constrained_root();
        }
        self.root = root;
    }

    /// 获取当前根节点标识。
    pub fn root(&self) -> Option<WidgetId> {
        self.root
    }

    /// 在给定约束和文本测量器下计算整棵树的布局，产出所有可达节点的全局逻辑坐标。
    pub fn compute(&mut self, constraints: Constraints, measurer: &dyn TextMeasurer) {
        self.computed.clear();

        let Some(root_id) = self.root else {
            return;
        };
        let Some(root_entry) = self.nodes.get(&root_id).cloned() else {
            return;
        };

        if self.constrained_root != Some(root_id) {
            self.restore_constrained_root();
        }

        let root_style = to_root_taffy_style(root_entry.style.as_ref(), constraints);
        let style_changed = self
            .taffy
            .style(root_entry.taffy_node)
            .map(|current| *current != root_style)
            .unwrap_or(true);
        if style_changed {
            let _ = self.taffy.set_style(root_entry.taffy_node, root_style);
        }
        self.constrained_root = Some(root_id);

        let available_space = constraints_to_available_space(constraints);

        let _ = self.taffy.compute_layout_with_measure(
            root_entry.taffy_node,
            available_space,
            |_known_dimensions, available_space, _node_id, node_context, _taffy_style| {
                let Some(ctx) = node_context else {
                    return taffy::Size::ZERO;
                };
                let Some(text) = ctx.text.as_deref() else {
                    return taffy::Size::ZERO;
                };

                let max_width = match available_space.width {
                    taffy::AvailableSpace::Definite(w) => Some(w.max(0.0)),
                    taffy::AvailableSpace::MinContent => Some(0.0),
                    taffy::AvailableSpace::MaxContent => None,
                };

                let measured = measurer.measure(text, ctx.style.as_ref(), max_width);
                taffy::Size {
                    width: measured.width,
                    height: measured.height,
                }
            },
        );

        Self::collect_computed_geometry(
            &self.taffy,
            &self.nodes,
            &mut self.computed,
            root_id,
            0.0,
            0.0,
        );
    }

    /// 查询节点最近一次计算得到的全局逻辑坐标 `ComputedGeometry`。
    pub fn geometry(&self, id: WidgetId) -> Option<ComputedGeometry> {
        self.computed.get(&id).copied()
    }

    /// 当前布局树中注册的节点总数。
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// 布局树是否为空。
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    fn ensure_placeholder_node(&mut self, id: WidgetId) -> taffy::NodeId {
        if let Some(entry) = self.nodes.get(&id) {
            return entry.taffy_node;
        }
        let taffy_node = self
            .taffy
            .new_leaf(to_taffy_style(None, false))
            .expect("taffy new_leaf placeholder should succeed");
        self.nodes.insert(
            id,
            NodeEntry {
                taffy_node,
                style: None,
                parent: None,
                children: Vec::new(),
                parent_is_stack: false,
            },
        );
        taffy_node
    }

    fn remove_child_reference(&mut self, parent_id: WidgetId, child_id: WidgetId) {
        let (parent_taffy, remaining_ids) = {
            let Some(parent) = self.nodes.get_mut(&parent_id) else {
                return;
            };
            parent.children.retain(|c| *c != child_id);
            (parent.taffy_node, parent.children.clone())
        };
        let remaining: Vec<taffy::NodeId> = remaining_ids
            .iter()
            .filter_map(|cid| self.nodes.get(cid).map(|e| e.taffy_node))
            .collect();
        let _ = self.taffy.set_children(parent_taffy, &remaining);
    }

    fn detach_children(&mut self, children: &[WidgetId], parent_was_stack: bool) {
        for &child_id in children {
            if let Some(entry) = self.nodes.get_mut(&child_id) {
                entry.parent = None;
                if parent_was_stack && entry.parent_is_stack {
                    entry.parent_is_stack = false;
                    let taffy_node = entry.taffy_node;
                    let refreshed = to_taffy_style(entry.style.as_ref(), false);
                    let _ = self.taffy.set_style(taffy_node, refreshed);
                }
            }
        }
    }

    fn update_child_parent(
        &mut self,
        child_id: WidgetId,
        parent_id: Option<WidgetId>,
        parent_is_stack: bool,
    ) {
        if let Some(entry) = self.nodes.get_mut(&child_id) {
            entry.parent = parent_id;
            if entry.parent_is_stack != parent_is_stack {
                entry.parent_is_stack = parent_is_stack;
                let taffy_node = entry.taffy_node;
                let refreshed = to_taffy_style(entry.style.as_ref(), parent_is_stack);
                let _ = self.taffy.set_style(taffy_node, refreshed);
            }
        }
    }

    fn restore_constrained_root(&mut self) {
        let Some(prev_root_id) = self.constrained_root.take() else {
            return;
        };
        if let Some(entry) = self.nodes.get(&prev_root_id) {
            let base_style = to_taffy_style(entry.style.as_ref(), entry.parent_is_stack);
            let _ = self.taffy.set_style(entry.taffy_node, base_style);
        }
    }

    fn collect_computed_geometry(
        taffy: &taffy::TaffyTree<NodeContext>,
        nodes: &HashMap<WidgetId, NodeEntry>,
        computed: &mut HashMap<WidgetId, ComputedGeometry>,
        widget_id: WidgetId,
        parent_x: f32,
        parent_y: f32,
    ) {
        let Some(entry) = nodes.get(&widget_id) else {
            return;
        };
        let Ok(layout) = taffy.layout(entry.taffy_node) else {
            return;
        };

        let global_x = parent_x + layout.location.x;
        let global_y = parent_y + layout.location.y;
        computed.insert(
            widget_id,
            ComputedGeometry::new(Rect::new(
                global_x,
                global_y,
                layout.size.width,
                layout.size.height,
            )),
        );

        for &child_id in &entry.children {
            Self::collect_computed_geometry(taffy, nodes, computed, child_id, global_x, global_y);
        }
    }
}

impl Default for LayoutTree {
    fn default() -> Self {
        Self::new()
    }
}
