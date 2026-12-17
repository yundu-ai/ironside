use ironside_core::semantic::{
    NodeId, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetTree;

use super::Runtime;

/// Projects all semantically annotated widgets in `tree` into a [`SemanticTree`].
///
/// Unannotated widgets are skipped and their annotated descendants attach directly to the nearest
/// annotated ancestor. If the root widget is unannotated, a synthetic [`SemanticRole::Document`]
/// root with `fallback_root_key` and `fallback_root_label` wraps top-level annotated subtrees.
pub fn project_widget_tree_to_semantic_tree(
    tree: &WidgetTree,
    fallback_root_key: SemanticKey,
    fallback_root_label: impl Into<String>,
) -> Result<SemanticTree, SemanticTreeError> {
    let mut builder = SemanticTreeBuilder::new();
    let root_widget = tree.root();

    if let Some(sem) = root_widget.semantics() {
        let root_node = builder.set_root(draft_from_semantics(sem))?;
        for &child_id in root_widget.children() {
            project_subtree(tree, child_id, root_node, &mut builder)?;
        }
    } else {
        let root_node = builder.set_root(
            SemanticNodeDraft::new(fallback_root_key, SemanticRole::Document)
                .with_label(fallback_root_label),
        )?;
        for &child_id in root_widget.children() {
            project_subtree(tree, child_id, root_node, &mut builder)?;
        }
    }

    builder.build()
}

fn project_subtree(
    tree: &WidgetTree,
    widget_id: WidgetId,
    parent_semantic: NodeId,
    builder: &mut SemanticTreeBuilder,
) -> Result<(), SemanticTreeError> {
    let Some(widget) = tree.get(widget_id) else {
        return Ok(());
    };
    let next_parent = if let Some(sem) = widget.semantics() {
        builder.add_child(parent_semantic, draft_from_semantics(sem))?
    } else {
        parent_semantic
    };
    for &child_id in widget.children() {
        project_subtree(tree, child_id, next_parent, builder)?;
    }
    Ok(())
}

fn draft_from_semantics(sem: &ironside_core::component::WidgetSemantics) -> SemanticNodeDraft {
    let mut draft = SemanticNodeDraft::new(sem.key.clone(), sem.role).with_state(sem.state.clone());
    if let Some(label) = &sem.label {
        draft = draft.with_label(label.clone());
    }
    if let Some(value) = &sem.value {
        draft = draft.with_value(value.clone());
    }
    for action in &sem.actions {
        draft = draft.with_action(action.clone());
    }
    draft
}

impl Runtime {
    /// Projects the currently mounted `WidgetTree` into a [`SemanticTree`] (ADR-0015 §4).
    pub fn project_semantic_tree(
        &self,
        fallback_root_key: SemanticKey,
        fallback_root_label: impl Into<String>,
    ) -> Result<Option<SemanticTree>, SemanticTreeError> {
        let Some(tree) = self.widget_tree() else {
            return Ok(None);
        };
        project_widget_tree_to_semantic_tree(tree, fallback_root_key, fallback_root_label).map(Some)
    }
}
