use ironside_core::style::{LayoutDirection, Style};
use ironside_core::types::WidgetId;

use crate::layout::taffy_map::to_taffy_style_with_direction;

use super::LayoutTree;

#[inline]
pub(super) fn effective_direction(
    style: Option<&Style>,
    inherited: LayoutDirection,
) -> LayoutDirection {
    style
        .and_then(|s| s.direction)
        .unwrap_or(LayoutDirection::Inherit)
        .resolve(inherited)
}

impl LayoutTree {
    /// Returns the resolved [`LayoutDirection`] (`Ltr` or `Rtl`) for `id`, resolving
    /// [`LayoutDirection::Inherit`] / `None` from the nearest ancestor (defaulting to `Ltr`).
    pub fn resolved_direction(&self, id: WidgetId) -> LayoutDirection {
        let entry = self.nodes.get(&id).or_else(|| {
            self.transparent_aliases
                .get(&id)
                .and_then(|alias| self.nodes.get(alias))
        });
        match entry {
            Some(node) => effective_direction(node.style.as_ref(), node.inherited_direction),
            None => LayoutDirection::Ltr,
        }
    }

    /// Propagates the inherited [`LayoutDirection`] into an overlay root and its descendants.
    pub(super) fn sync_overlay_direction(
        &mut self,
        overlay_id: WidgetId,
        inherited: LayoutDirection,
    ) {
        let resolved_inherited = inherited.resolve(LayoutDirection::Ltr);
        self.update_child_parent(overlay_id, None, false, resolved_inherited);
    }

    pub(super) fn detach_children(&mut self, children: &[WidgetId]) {
        for &child_id in children {
            self.update_child_parent(child_id, None, false, LayoutDirection::Ltr);
        }
    }

    pub(super) fn update_child_parent(
        &mut self,
        child_id: WidgetId,
        parent_id: Option<WidgetId>,
        parent_is_stack: bool,
        inherited_direction: LayoutDirection,
    ) {
        let propagate = if let Some(entry) = self.nodes.get_mut(&child_id) {
            entry.parent = parent_id;
            let stack_changed = entry.parent_is_stack != parent_is_stack;
            let dir_changed = entry.inherited_direction != inherited_direction;
            if stack_changed || dir_changed {
                let prev_effective =
                    effective_direction(entry.style.as_ref(), entry.inherited_direction);
                entry.parent_is_stack = parent_is_stack;
                entry.inherited_direction = inherited_direction;
                let taffy_node = entry.taffy_node;
                let refreshed = to_taffy_style_with_direction(
                    entry.style.as_ref(),
                    parent_is_stack,
                    inherited_direction,
                );
                let _ = self.taffy.set_style(taffy_node, refreshed);
                let next_effective = effective_direction(entry.style.as_ref(), inherited_direction);
                (prev_effective != next_effective && !entry.children.is_empty())
                    .then(|| (entry.children.clone(), next_effective))
            } else {
                None
            }
        } else {
            None
        };
        if let Some((grandchildren, next_dir)) = propagate {
            self.propagate_inherited_direction(&grandchildren, next_dir);
        }
    }

    fn propagate_inherited_direction(&mut self, children: &[WidgetId], inherited: LayoutDirection) {
        let mut stack: Vec<(WidgetId, LayoutDirection)> =
            children.iter().map(|&cid| (cid, inherited)).collect();
        while let Some((node_id, dir)) = stack.pop() {
            if let Some(entry) = self.nodes.get_mut(&node_id) {
                if entry.inherited_direction == dir {
                    continue;
                }
                let prev_effective =
                    effective_direction(entry.style.as_ref(), entry.inherited_direction);
                entry.inherited_direction = dir;
                let taffy_node = entry.taffy_node;
                let refreshed =
                    to_taffy_style_with_direction(entry.style.as_ref(), entry.parent_is_stack, dir);
                let _ = self.taffy.set_style(taffy_node, refreshed);
                let next_effective = effective_direction(entry.style.as_ref(), dir);
                if prev_effective != next_effective {
                    for &gc in &entry.children {
                        stack.push((gc, next_effective));
                    }
                }
            }
        }
    }
}
