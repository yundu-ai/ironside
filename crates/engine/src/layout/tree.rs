use std::collections::{HashMap, HashSet};

use ironside_core::geometry::{Point, Rect};
use ironside_core::style::Style;
use ironside_core::types::WidgetId;

use super::geometry::{ComputedGeometry, Constraints};
use super::taffy_map::{
    constraints_to_available_space, is_stack_layout, to_root_taffy_style, to_taffy_style,
};
use super::text::TextMeasurer;

#[derive(Debug, Clone)]
struct NodeContext {
    text: String,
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
    text_nodes: HashSet<WidgetId>,
    computed: HashMap<WidgetId, ComputedGeometry>,
    pub(crate) transparent_aliases: HashMap<WidgetId, WidgetId>,
    root: Option<WidgetId>,
    constrained_root: Option<WidgetId>,
    last_measurer_fingerprint: Option<u64>,
}

impl LayoutTree {
    /// 创建空的布局树（关闭像素取整以保持逻辑坐标精度）。
    pub fn new() -> Self {
        let mut taffy = taffy::TaffyTree::new();
        taffy.disable_rounding();

        Self {
            taffy,
            nodes: HashMap::new(),
            text_nodes: HashSet::new(),
            computed: HashMap::new(),
            transparent_aliases: HashMap::new(),
            root: None,
            constrained_root: None,
            last_measurer_fingerprint: None,
        }
    }

    /// 插入或更新叶子节点（可选附着样式与待测文本）。
    pub fn upsert_leaf(&mut self, id: WidgetId, style: Option<Style>, text: Option<String>) {
        let context = text.map(|content| NodeContext {
            text: content,
            style: style.clone(),
        });
        if context.is_some() {
            self.text_nodes.insert(id);
        } else {
            self.text_nodes.remove(&id);
        }

        if let Some(existing) = self.nodes.get(&id).cloned() {
            if !existing.children.is_empty() {
                self.detach_children(&existing.children);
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
        self.text_nodes.remove(&id);
        let new_is_stack = is_stack_layout(style.as_ref());

        // 若旧子节点被移出容器，先解除其父子关系和 Stack 子项标记。
        if let Some(existing) = self.nodes.get(&id).cloned() {
            let removed_children: Vec<WidgetId> = existing
                .children
                .into_iter()
                .filter(|old_child| !children.contains(old_child))
                .collect();
            if !removed_children.is_empty() {
                self.detach_children(&removed_children);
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
        self.transparent_aliases.remove(&id);
        let Some(entry) = self.nodes.remove(&id) else {
            return;
        };
        self.text_nodes.remove(&id);

        let parent_taffy = entry.parent.and_then(|parent_id| {
            let parent = self.nodes.get_mut(&parent_id)?;
            parent.children.retain(|child| *child != id);
            Some(parent.taffy_node)
        });

        self.detach_children(&entry.children);

        let _ = self.taffy.remove(entry.taffy_node);
        if let Some(parent_taffy) = parent_taffy {
            // Taffy 0.5 的 remove() 不会自动标脏父节点缓存，需显式 mark_dirty。
            let _ = self.taffy.mark_dirty(parent_taffy);
        }
        self.computed.remove(&id);
        self.transparent_aliases
            .retain(|wrapper, target| *wrapper != id && *target != id);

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

    /// 在给定约束（或视口尺寸）和文本测量器下计算整棵树的布局，产出所有可达节点的全局逻辑坐标。
    pub fn compute(&mut self, constraints: impl Into<Constraints>, measurer: &dyn TextMeasurer) {
        let constraints = constraints.into();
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

        // 若文本测量器变化（或未提供稳定度量指纹），失效已有文本节点缓存以确保重新测量。
        let fingerprint = measurer.metrics_fingerprint();
        let measurer_changed =
            fingerprint.is_none() || fingerprint != self.last_measurer_fingerprint;
        if measurer_changed {
            for text_id in &self.text_nodes {
                if let Some(entry) = self.nodes.get(text_id) {
                    let _ = self.taffy.mark_dirty(entry.taffy_node);
                }
            }
        }
        self.last_measurer_fingerprint = fingerprint;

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
            |inputs, _node_id, node_context, taffy_style| {
                taffy::compute_leaf_layout(
                    inputs,
                    taffy_style,
                    |_, _| 0.0,
                    |known_dimensions, available_space| {
                        let Some(ctx) = node_context.as_deref() else {
                            return taffy::Size::ZERO;
                        };

                        let explicit_width = match taffy_style.size.width.expand() {
                            taffy::ExpandedDimension::Length(w) => Some(w.max(0.0)),
                            _ => None,
                        };
                        let max_width = match (
                            known_dimensions.width,
                            explicit_width,
                            available_space.width,
                        ) {
                            (Some(w), _, _) => Some(w.max(0.0)),
                            (None, Some(w), _) => Some(w),
                            (None, None, taffy::AvailableSpace::Definite(w)) => Some(w.max(0.0)),
                            (None, None, taffy::AvailableSpace::MinContent) => Some(0.0),
                            (None, None, taffy::AvailableSpace::MaxContent) => None,
                        };

                        let measured = measurer.measure(&ctx.text, ctx.style.as_ref(), max_width);
                        taffy::Size {
                            width: known_dimensions.width.unwrap_or(measured.width),
                            height: known_dimensions.height.unwrap_or(measured.height),
                        }
                    },
                )
            },
        );

        Self::collect_computed_geometry(
            &self.taffy,
            &self.nodes,
            &mut self.computed,
            root_id,
            Point::new(0.0, 0.0),
        );
    }

    /// 查询节点最近一次计算得到的全局逻辑坐标 `ComputedGeometry`。
    ///
    /// 若 `id` 为透明 `WidgetKind::Component` 包装节点，则返回其内部具体布局目标的几何结果。
    pub fn geometry(&self, id: WidgetId) -> Option<ComputedGeometry> {
        self.computed
            .get(&id)
            .or_else(|| {
                self.transparent_aliases
                    .get(&id)
                    .and_then(|target| self.computed.get(target))
            })
            .copied()
    }

    /// 当前布局树中注册的节点总数。
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// 布局树是否为空。
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub(crate) fn contains_node(&self, id: WidgetId) -> bool {
        self.nodes.contains_key(&id)
    }

    pub(crate) fn node_parent(&self, id: WidgetId) -> Option<WidgetId> {
        self.nodes.get(&id).and_then(|entry| entry.parent)
    }

    pub(crate) fn node_ids(&self) -> Vec<WidgetId> {
        self.nodes.keys().copied().collect()
    }

    pub(crate) fn clear_computed(&mut self) {
        self.computed.clear();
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

    fn detach_children(&mut self, children: &[WidgetId]) {
        for &child_id in children {
            self.update_child_parent(child_id, None, false);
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
        parent_offset: Point<f32>,
    ) {
        let Some(entry) = nodes.get(&widget_id) else {
            return;
        };
        let Ok(layout) = taffy.layout(entry.taffy_node) else {
            return;
        };

        let origin = Point::new(
            parent_offset.x + layout.location.x,
            parent_offset.y + layout.location.y,
        );
        computed.insert(
            widget_id,
            ComputedGeometry::new(Rect::new(
                origin.x,
                origin.y,
                layout.size.width,
                layout.size.height,
            )),
        );

        for &child_id in &entry.children {
            Self::collect_computed_geometry(taffy, nodes, computed, child_id, origin);
        }
    }
}

impl Default for LayoutTree {
    fn default() -> Self {
        Self::new()
    }
}
