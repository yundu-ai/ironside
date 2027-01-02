//! Screen-reader-gated incremental accessibility tree patches (`A11yTreeUpdateDto`) and
//! snapshot reconstruction helpers proving incremental/full equivalence (ADR-0040 §4).

use std::collections::BTreeMap;

use super::{
    A11yNodeDto, A11yNodeId, A11ySnapshotDto, A11yTreeUpdateDto, AccessibilityTree,
    AccessibilityTreeUpdate,
};

impl A11yNodeDto {
    /// Returns the stable native accessibility / UI-automation identifier derived from
    /// [`SemanticKey`] (mapped to iOS `accessibilityIdentifier`, Android `viewIdResourceName`,
    /// HarmonyOS `id`, and desktop AccessKit `author_id`).
    pub fn native_identifier(&self) -> Option<&str> {
        self.semantic_key.as_ref().map(|k| k.as_str())
    }
}

/// Screen-reader-gated tracker maintaining the last emitted [`AccessibilityTree`] so mobile and
/// HarmonyOS shells incur zero diffing/FFI work when no screen reader is active, and transmit
/// only minimal incremental node deltas + `LiveRegion` announcements when active.
#[derive(Debug, Default, Clone)]
pub struct IncrementalA11yTracker {
    screen_reader_active: bool,
    last_emitted: Option<AccessibilityTree>,
}

impl IncrementalA11yTracker {
    pub fn new(screen_reader_active: bool) -> Self {
        Self {
            screen_reader_active,
            last_emitted: None,
        }
    }

    pub const fn is_screen_reader_active(&self) -> bool {
        self.screen_reader_active
    }

    /// Toggles screen-reader gating; disabling immediately drops cached state so inactive sessions
    /// keep zero memory/CPU overhead, and re-enabling triggers a clean full bootstrap frame.
    pub fn set_screen_reader_active(&mut self, active: bool) {
        if self.screen_reader_active != active {
            self.screen_reader_active = active;
            self.last_emitted = None;
        }
    }

    /// Computes an incremental [`A11yTreeUpdateDto`] against the previously emitted tree.
    ///
    /// Returns `None` immediately when `screen_reader_active == false` (zero work) or when the
    /// tree produced no node/focus/live-region changes since the last emission.
    pub fn next_update(&mut self, current: &AccessibilityTree) -> Option<A11yTreeUpdateDto> {
        if !self.screen_reader_active {
            return None;
        }
        let update: AccessibilityTreeUpdate =
            AccessibilityTree::diff(self.last_emitted.as_ref(), current);
        if update.is_empty() {
            return None;
        }
        self.last_emitted = Some(current.clone());
        Some(A11yTreeUpdateDto::from(&update))
    }

    /// Variant that lazily constructs `AccessibilityTree` only when `screen_reader_active == true`,
    /// guaranteeing zero tree projection work while no screen reader is attached.
    pub fn next_update_lazy(
        &mut self,
        project_tree: impl FnOnce() -> Option<AccessibilityTree>,
    ) -> Option<A11yTreeUpdateDto> {
        if !self.screen_reader_active {
            return None;
        }
        let current = project_tree()?;
        self.next_update(&current)
    }
}

/// Applies an incremental [`A11yTreeUpdateDto`] onto an optional previous [`A11ySnapshotDto`],
/// reconstructing the exact full snapshot state (used by mobile shells and equivalence tests).
pub fn apply_a11y_update(
    previous: Option<&A11ySnapshotDto>,
    update: &A11yTreeUpdateDto,
) -> A11ySnapshotDto {
    let mut nodes: BTreeMap<A11yNodeId, A11yNodeDto> = if update.is_full_tree {
        BTreeMap::new()
    } else {
        previous
            .map(|snap| snap.nodes.iter().cloned().map(|n| (n.id, n)).collect())
            .unwrap_or_default()
    };

    for removed_id in &update.removed_nodes {
        nodes.remove(removed_id);
    }
    for updated in &update.updated_nodes {
        nodes.insert(updated.id, updated.clone());
    }

    A11ySnapshotDto {
        revision: update.revision,
        scale_factor: update.scale_factor,
        root_id: update.root_id,
        focus_id: update.focus_id,
        nodes: nodes.into_values().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a11y::A11yProjectionInput;
    use crate::agent::Revision;
    use crate::semantic::{
        LiveRegionPoliteness, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticState,
        SemanticTreeBuilder,
    };

    fn sample_tree(status_msg: &str, include_extra: bool) -> AccessibilityTree {
        let mut b = SemanticTreeBuilder::new();
        let root = b
            .set_root(
                SemanticNodeDraft::new(SemanticKey::new("app").unwrap(), SemanticRole::Document)
                    .with_label("App"),
            )
            .unwrap();
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("app/toast").unwrap(), SemanticRole::Status)
                .with_label("Toast")
                .with_value(status_msg)
                .with_state(SemanticState {
                    live_region: LiveRegionPoliteness::Assertive,
                    ..SemanticState::default()
                }),
        )
        .unwrap();
        if include_extra {
            b.add_child(
                root,
                SemanticNodeDraft::new(
                    SemanticKey::new("app/save_btn").unwrap(),
                    SemanticRole::Button,
                )
                .with_label("Save"),
            )
            .unwrap();
        }
        let sem = b.build().unwrap();
        AccessibilityTree::project(A11yProjectionInput::new(&sem).with_revision(Revision::new(1)))
    }

    #[test]
    fn screen_reader_gate_skips_projection_when_inactive_and_matches_full_snapshot_when_active() {
        let mut tracker = IncrementalA11yTracker::new(false);
        let mut project_calls = 0usize;
        assert!(
            tracker
                .next_update_lazy(|| {
                    project_calls += 1;
                    Some(sample_tree("Ready", true))
                })
                .is_none()
        );
        assert_eq!(
            project_calls, 0,
            "inactive reader must do zero projection work"
        );

        tracker.set_screen_reader_active(true);
        let t1 = sample_tree("Ready", true);
        let u1 = tracker.next_update(&t1).expect("initial full bootstrap");
        assert!(u1.is_full_tree);
        let snap1 = apply_a11y_update(None, &u1);
        assert!(
            snap1
                .nodes
                .iter()
                .any(|n| n.native_identifier() == Some("app/save_btn")),
            "SemanticKey must pass through as stable native_identifier"
        );

        // Unchanged frame emits None.
        assert!(tracker.next_update(&t1).is_none());

        // Mutated frame emits minimal incremental patch + assertive live announcement.
        let t2 = sample_tree("Saved!", false);
        let u2 = tracker.next_update(&t2).expect("incremental delta");
        assert!(!u2.is_full_tree);
        assert!(!u2.removed_nodes.is_empty());
        assert!(u2.live_announcements.iter().any(
            |a| a.message.contains("Saved!") && a.politeness == LiveRegionPoliteness::Assertive
        ));

        let reconstructed = apply_a11y_update(Some(&snap1), &u2);
        let full = A11ySnapshotDto::from(&t2);
        assert_eq!(reconstructed.root_id, full.root_id);
        assert_eq!(reconstructed.nodes.len(), full.nodes.len());
        for node in &full.nodes {
            assert!(
                reconstructed.nodes.contains(node),
                "reconstructed incremental snapshot must equal full snapshot"
            );
        }
    }
}
