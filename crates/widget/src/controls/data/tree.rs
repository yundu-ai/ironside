//! Virtualized [`TreeView`] with expand/collapse, keyboard navigation, and tri-state parent-child
//! checkbox synchronization (issue 23).

use std::collections::HashSet;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{CursorShape, Style};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

use super::virtual_list::{VirtualList, VirtualListSource};

/// Tri-state checkbox status for a tree node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Unchecked,
    Indeterminate,
    Checked,
}

/// Hierarchical data node for [`TreeView`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    pub id: String,
    pub label: String,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn leaf(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            children: Vec::new(),
        }
    }

    pub fn branch(
        id: impl Into<String>,
        label: impl Into<String>,
        children: Vec<TreeNode>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            children,
        }
    }

    pub fn is_branch(&self) -> bool {
        !self.children.is_empty()
    }
}

/// Flattened visible tree row produced by [`TreeState::flatten_visible`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatTreeRow {
    pub id: String,
    pub label: String,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    pub parent_id: Option<String>,
    pub check_state: CheckState,
}

/// Interactive expansion, selection, and tri-state checked state for [`TreeView`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeState {
    pub expanded: HashSet<String>,
    pub checked_leaves: HashSet<String>,
    pub focused: Option<String>,
}

impl TreeState {
    pub fn toggle_expand(&mut self, id: &str) {
        if !self.expanded.remove(id) {
            self.expanded.insert(id.to_string());
        }
    }

    pub fn expand(&mut self, id: &str) {
        self.expanded.insert(id.to_string());
    }

    pub fn collapse(&mut self, id: &str) {
        self.expanded.remove(id);
    }

    /// Computes tri-state checkbox status for `id` with parent-child rollup.
    pub fn check_state(&self, roots: &[TreeNode], id: &str) -> CheckState {
        let Some(node) = find_node(roots, id) else {
            return CheckState::Unchecked;
        };
        node_check_state(node, &self.checked_leaves)
    }

    /// Toggles `id`: for a branch node, checks all descendant leaves unless all are already
    /// checked (in which case unchecks all descendant leaves).
    pub fn toggle_check(&mut self, roots: &[TreeNode], id: &str) {
        let Some(node) = find_node(roots, id) else {
            return;
        };
        let current = node_check_state(node, &self.checked_leaves);
        let target_checked = current != CheckState::Checked;
        let mut leaves = Vec::new();
        collect_leaf_ids(node, &mut leaves);
        for leaf_id in leaves {
            if target_checked {
                self.checked_leaves.insert(leaf_id);
            } else {
                self.checked_leaves.remove(&leaf_id);
            }
        }
    }

    /// Flattens currently visible (expanded) nodes into linear rows for virtualization.
    pub fn flatten_visible(&self, roots: &[TreeNode]) -> Vec<FlatTreeRow> {
        let mut out = Vec::new();
        for root in roots {
            flatten_node(root, 0, None, self, &mut out);
        }
        out
    }
}

fn find_node<'a>(nodes: &'a [TreeNode], id: &str) -> Option<&'a TreeNode> {
    for n in nodes {
        if n.id == id {
            return Some(n);
        }
        if let Some(found) = find_node(&n.children, id) {
            return Some(found);
        }
    }
    None
}

fn collect_leaf_ids(node: &TreeNode, out: &mut Vec<String>) {
    if node.children.is_empty() {
        out.push(node.id.clone());
    } else {
        for child in &node.children {
            collect_leaf_ids(child, out);
        }
    }
}

fn node_check_state(node: &TreeNode, checked_leaves: &HashSet<String>) -> CheckState {
    if node.children.is_empty() {
        return if checked_leaves.contains(&node.id) {
            CheckState::Checked
        } else {
            CheckState::Unchecked
        };
    }
    let mut any_checked = false;
    let mut any_unchecked = false;
    for child in &node.children {
        match node_check_state(child, checked_leaves) {
            CheckState::Checked => any_checked = true,
            CheckState::Unchecked => any_unchecked = true,
            CheckState::Indeterminate => return CheckState::Indeterminate,
        }
    }
    match (any_checked, any_unchecked) {
        (true, false) => CheckState::Checked,
        (false, true) | (false, false) => CheckState::Unchecked,
        (true, true) => CheckState::Indeterminate,
    }
}

fn flatten_node(
    node: &TreeNode,
    depth: usize,
    parent_id: Option<String>,
    state: &TreeState,
    out: &mut Vec<FlatTreeRow>,
) {
    let expanded = state.expanded.contains(&node.id);
    out.push(FlatTreeRow {
        id: node.id.clone(),
        label: node.label.clone(),
        depth,
        has_children: node.is_branch(),
        expanded,
        parent_id,
        check_state: node_check_state(node, &state.checked_leaves),
    });
    if expanded {
        for child in &node.children {
            flatten_node(child, depth + 1, Some(node.id.clone()), state, out);
        }
    }
}

struct TreeRowItem {
    row: FlatTreeRow,
    is_focused: bool,
    roots: Rc<Vec<TreeNode>>,
    state: Signal<TreeState>,
    semantic_key: Option<SemanticKey>,
}

impl Component for TreeRowItem {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let id = self.row.id.clone();
        let has_children = self.row.has_children;
        let depth = self.row.depth;
        let roots = Rc::clone(&self.roots);
        let state_sig = self.state;
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                let mut st = state_sig.get();
                st.focused = Some(id.clone());
                let chevron_hit_end = 8.0 + (depth as f32 * 16.0) + 20.0;
                if has_children && p.local_position().0 < chevron_hit_end {
                    st.toggle_expand(&id);
                } else {
                    st.toggle_check(&roots, &id);
                }
                state_sig.set(st);
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let chevron = if !self.row.has_children {
            "  "
        } else if self.row.expanded {
            "▾ "
        } else {
            "▸ "
        };
        let check_mark = match self.row.check_state {
            CheckState::Checked => "☑",
            CheckState::Indeterminate => "⊟",
            CheckState::Unchecked => "☐",
        };
        let indent = "  ".repeat(self.row.depth);
        let line = format!("{indent}{chevron}{check_mark} {}", self.row.label);

        let mut node = WidgetNode::container(vec![WidgetNode::text(line).with_style(Style {
            color: Some(if self.is_focused {
                tokens.text_on_accent
            } else {
                tokens.text_primary
            }),
            ..Style::empty()
        })])
        .with_style(Style {
            padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
            background_color: Some(if self.is_focused {
                tokens.accent_primary
            } else {
                tokens.surface_canvas
            }),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let sem_state = SemanticState {
                selected: self.is_focused,
                expanded: self.row.has_children.then_some(self.row.expanded),
                checked: Some(self.row.check_state == CheckState::Checked),
                ..SemanticState::default()
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::TreeItem)
                    .with_label(self.row.label.clone())
                    .with_state(sem_state),
            );
        }
        node
    }
}

struct TreeVirtualSource {
    rows: Vec<FlatTreeRow>,
    focused_id: Option<String>,
    roots: Rc<Vec<TreeNode>>,
    state: Signal<TreeState>,
    base_key: Option<SemanticKey>,
}

impl VirtualListSource for TreeVirtualSource {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn row_key(&self, index: usize) -> String {
        format!("tree-row-{}", self.rows[index].id)
    }

    fn build_row(&self, index: usize, _ctx: &mut BuildContext) -> WidgetNode {
        let row = self.rows[index].clone();
        let is_focused = self.focused_id.as_deref() == Some(row.id.as_str());
        let item_key = self
            .base_key
            .as_ref()
            .and_then(|base| SemanticKey::new(format!("{}/item-{index}", base.as_str())).ok());
        WidgetNode::component(TreeRowItem {
            row,
            is_focused,
            roots: Rc::clone(&self.roots),
            state: self.state,
            semantic_key: item_key,
        })
    }
}

/// Virtualized tri-state checkable tree view mapped to `SemanticRole::Tree`.
pub struct TreeView {
    roots: Rc<Vec<TreeNode>>,
    state: Signal<TreeState>,
    scroll_y: Signal<f32>,
    row_height: f32,
    viewport_height: f32,
    width: Option<f32>,
    semantic_key: Option<SemanticKey>,
}

impl TreeView {
    pub fn new(
        roots: Vec<TreeNode>,
        state: Signal<TreeState>,
        row_height: f32,
        viewport_height: f32,
    ) -> Self {
        Self {
            roots: Rc::new(roots),
            state,
            scroll_y: Signal::new(0.0),
            row_height: row_height.max(16.0),
            viewport_height: viewport_height.max(32.0),
            width: None,
            semantic_key: None,
        }
    }

    pub fn scroll_y(mut self, scroll_y: Signal<f32>) -> Self {
        self.scroll_y = scroll_y;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width.max(40.0));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for TreeView {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let roots_ev = Rc::clone(&self.roots);
        let state_ev = self.state;
        ctx.on_event(move |event| {
            let Event::Keyboard(k) = event else {
                return EventPropagation::Continue;
            };
            let mut st = state_ev.get();
            let visible = st.flatten_visible(&roots_ev);
            if visible.is_empty() {
                return EventPropagation::Continue;
            }
            let cur_idx = st
                .focused
                .as_deref()
                .and_then(|f| visible.iter().position(|r| r.id == f))
                .unwrap_or(0);
            let cur_row = &visible[cur_idx];

            match &k.key {
                Key::ArrowDown => {
                    let next = (cur_idx + 1).min(visible.len() - 1);
                    st.focused = Some(visible[next].id.clone());
                }
                Key::ArrowUp => {
                    let next = cur_idx.saturating_sub(1);
                    st.focused = Some(visible[next].id.clone());
                }
                Key::ArrowRight => {
                    if cur_row.has_children {
                        if !cur_row.expanded {
                            st.expand(&cur_row.id);
                        } else if cur_idx + 1 < visible.len() {
                            st.focused = Some(visible[cur_idx + 1].id.clone());
                        }
                    }
                }
                Key::ArrowLeft => {
                    if cur_row.has_children && cur_row.expanded {
                        st.collapse(&cur_row.id);
                    } else if let Some(parent_id) = &cur_row.parent_id {
                        st.focused = Some(parent_id.clone());
                    }
                }
                Key::Enter | Key::Space => {
                    st.toggle_check(&roots_ev, &cur_row.id);
                }
                Key::Character(c) if c == " " => {
                    st.toggle_check(&roots_ev, &cur_row.id);
                }
                _ => return EventPropagation::Continue,
            }
            state_ev.set(st);
            EventPropagation::Stop
        });

        let snapshot = self.state.get();
        let rows = snapshot.flatten_visible(&self.roots);
        let source = Rc::new(TreeVirtualSource {
            rows,
            focused_id: snapshot.focused,
            roots: Rc::clone(&self.roots),
            state: self.state,
            base_key: self.semantic_key.clone(),
        });

        let mut list =
            VirtualList::new(source, self.row_height, self.viewport_height, self.scroll_y);
        if let Some(w) = self.width {
            list = list.width(w);
        }

        let mut node = WidgetNode::container(vec![WidgetNode::component(list)]);
        if let Some(key) = &self.semantic_key {
            node = node.semantics(WidgetSemantics::new(key.clone(), SemanticRole::Tree));
        }
        node
    }
}
