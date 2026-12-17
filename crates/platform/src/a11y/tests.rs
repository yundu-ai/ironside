use ironside_core::a11y::{A11yActionKind, A11yActionRequestDto, AccessibilityTree};
use ironside_core::semantic::{
    ActionBinding, LiveRegionPoliteness, SemanticKey, SemanticNodeDraft, SemanticRole,
    SemanticState, SemanticTree, SemanticTreeBuilder,
};

use super::{AccessibilityHost, MockAccessibilityHost};

fn sample_tree(include_second_item: bool) -> SemanticTree {
    let mut b = SemanticTreeBuilder::new();
    let root = b
        .set_root(
            SemanticNodeDraft::new(SemanticKey::new("doc").unwrap(), SemanticRole::Document)
                .with_label("Demo Window"),
        )
        .unwrap();
    b.add_child(
        root,
        SemanticNodeDraft::new(
            SemanticKey::new("doc/title").unwrap(),
            SemanticRole::Heading,
        )
        .with_label("Title")
        .with_state(SemanticState {
            heading_level: Some(1),
            ..SemanticState::default()
        }),
    )
    .unwrap();
    b.add_child(
        root,
        SemanticNodeDraft::new(
            SemanticKey::new("doc/input").unwrap(),
            SemanticRole::TextInput,
        )
        .with_label("Search")
        .with_value("abc")
        .with_action(ActionBinding::new("search.submit").with_trigger("submit")),
    )
    .unwrap();
    b.add_child(
        root,
        SemanticNodeDraft::new(
            SemanticKey::new("doc/check").unwrap(),
            SemanticRole::Checkbox,
        )
        .with_label("Remember")
        .with_state(SemanticState {
            checked: Some(true),
            ..SemanticState::default()
        })
        .with_action(ActionBinding::new("check.toggle").with_trigger("press")),
    )
    .unwrap();
    b.add_child(
        root,
        SemanticNodeDraft::new(SemanticKey::new("doc/alert").unwrap(), SemanticRole::Alert)
            .with_value("Saved")
            .with_state(SemanticState {
                live_region: LiveRegionPoliteness::Assertive,
                ..SemanticState::default()
            }),
    )
    .unwrap();
    if include_second_item {
        b.add_child(
            root,
            SemanticNodeDraft::new(
                SemanticKey::new("doc/slider").unwrap(),
                SemanticRole::Slider,
            )
            .with_label("Volume")
            .with_value("50")
            .with_action(ActionBinding::new("vol.set").with_trigger("change")),
        )
        .unwrap();
    }
    b.build().unwrap()
}

#[test]
fn mock_accessibility_host_records_updates_when_active_and_drains_actions() {
    let mut host = MockAccessibilityHost::inactive();
    let tree = AccessibilityTree::from_semantic_tree(&sample_tree(true));
    let update = AccessibilityTree::diff(None, &tree);

    host.push_update(update.clone());
    assert!(host.pushed_updates().is_empty());

    host.set_active(true);
    host.push_update(update);
    assert_eq!(host.pushed_updates().len(), 1);

    let req = A11yActionRequestDto::by_key(
        SemanticKey::new("doc/check").unwrap(),
        A11yActionKind::Click,
    );
    host.enqueue_action(req.clone());
    assert_eq!(host.drain_actions(), vec![req]);
    assert!(host.drain_actions().is_empty());
}

#[cfg(feature = "a11y-accesskit")]
mod accesskit_tests {
    use std::collections::BTreeMap;

    use ironside_core::a11y::A11yProjectionInput;
    use ironside_core::agent::Revision;
    use ironside_core::geometry::Rect;

    use super::*;
    use crate::a11y::{
        A11yActionPayload, from_accesskit_action, to_accesskit_node_id, to_accesskit_update,
    };

    #[test]
    fn to_accesskit_update_scales_hidpi_bounds_and_preserves_incremental_removals() {
        let mut bounds = BTreeMap::new();
        bounds.insert(
            SemanticKey::new("doc").unwrap(),
            Rect::new(0.0, 0.0, 400.0, 300.0),
        );
        bounds.insert(
            SemanticKey::new("doc/title").unwrap(),
            Rect::new(10.0, 20.0, 120.0, 30.0),
        );
        bounds.insert(
            SemanticKey::new("doc/input").unwrap(),
            Rect::new(10.0, 60.0, 200.0, 40.0),
        );
        bounds.insert(
            SemanticKey::new("doc/check").unwrap(),
            Rect::new(10.0, 110.0, 150.0, 28.0),
        );
        bounds.insert(
            SemanticKey::new("doc/alert").unwrap(),
            Rect::new(10.0, 150.0, 180.0, 24.0),
        );
        bounds.insert(
            SemanticKey::new("doc/slider").unwrap(),
            Rect::new(10.0, 180.0, 200.0, 24.0),
        );

        let focus_key = SemanticKey::new("doc/input").unwrap();
        let tree1 = AccessibilityTree::project(
            A11yProjectionInput::new(&sample_tree(true))
                .with_revision(Revision::new(1))
                .with_scale_factor(2.0)
                .with_bounds(&bounds)
                .with_focused_key(Some(&focus_key)),
        );
        let full = AccessibilityTree::diff(None, &tree1);
        let ak_full = to_accesskit_update(&full, 2.0);

        assert_eq!(ak_full.tree_id, accesskit::TreeId::ROOT);
        let info = ak_full.tree.as_ref().expect("full update carries TreeInfo");
        assert_eq!(info.root, to_accesskit_node_id(tree1.root_id.unwrap()));
        assert_eq!(info.toolkit_name.as_deref(), Some("Ironside"));
        assert_eq!(ak_full.focus, to_accesskit_node_id(tree1.focus_id.unwrap()));
        assert_eq!(ak_full.nodes.len(), tree1.nodes.len());

        let title_id = to_accesskit_node_id(
            tree1
                .id_for_key(&SemanticKey::new("doc/title").unwrap())
                .unwrap(),
        );
        let (_, title_node) = ak_full
            .nodes
            .iter()
            .find(|(id, _)| *id == title_id)
            .expect("title node present");
        assert_eq!(title_node.role(), accesskit::Role::Heading);
        assert_eq!(title_node.level(), Some(0)); // 1-based h1 -> 0-based AccessKit level
        assert_eq!(
            title_node.bounds(),
            Some(accesskit::Rect {
                x0: 20.0,
                y0: 40.0,
                x1: 260.0,
                y1: 100.0,
            })
        );

        let check_id = to_accesskit_node_id(
            tree1
                .id_for_key(&SemanticKey::new("doc/check").unwrap())
                .unwrap(),
        );
        let (_, check_node) = ak_full
            .nodes
            .iter()
            .find(|(id, _)| *id == check_id)
            .expect("checkbox node present");
        assert_eq!(check_node.toggled(), Some(accesskit::Toggled::True));

        let alert_id = to_accesskit_node_id(
            tree1
                .id_for_key(&SemanticKey::new("doc/alert").unwrap())
                .unwrap(),
        );
        let (_, alert_node) = ak_full
            .nodes
            .iter()
            .find(|(id, _)| *id == alert_id)
            .expect("alert node present");
        assert_eq!(alert_node.live(), Some(accesskit::Live::Assertive));
        assert!(alert_node.is_live_atomic());

        // Remove `doc/slider`: incremental TreeUpdate omits TreeInfo and excludes removed node.
        let slider_id = to_accesskit_node_id(
            tree1
                .id_for_key(&SemanticKey::new("doc/slider").unwrap())
                .unwrap(),
        );
        let tree2 = AccessibilityTree::project(
            A11yProjectionInput::new(&sample_tree(false))
                .with_revision(Revision::new(2))
                .with_scale_factor(2.0)
                .with_bounds(&bounds)
                .with_focused_key(Some(&focus_key)),
        );
        let delta = AccessibilityTree::diff(Some(&tree1), &tree2);
        let ak_delta = to_accesskit_update(&delta, 2.0);
        assert!(ak_delta.tree.is_none());
        assert!(ak_delta.nodes.iter().all(|(id, _)| *id != slider_id));
        assert_eq!(ak_delta.nodes.len(), 1); // only root's children list changed
        assert!(!ak_delta.nodes[0].1.children().contains(&slider_id));
    }

    #[test]
    fn from_accesskit_action_decodes_all_eight_actions_and_ignores_unknown_targets() {
        let tree = AccessibilityTree::from_semantic_tree(&sample_tree(true));
        let input_key = SemanticKey::new("doc/input").unwrap();
        let input_id = to_accesskit_node_id(tree.id_for_key(&input_key).unwrap());

        let cases = [
            (accesskit::Action::Focus, None, A11yActionKind::Focus, None),
            (accesskit::Action::Blur, None, A11yActionKind::Blur, None),
            (accesskit::Action::Click, None, A11yActionKind::Click, None),
            (
                accesskit::Action::SetValue,
                Some(accesskit::ActionData::Value("hello".into())),
                A11yActionKind::SetValue,
                Some(A11yActionPayload::Text {
                    value: "hello".into(),
                }),
            ),
            (
                accesskit::Action::SetValue,
                Some(accesskit::ActionData::NumericValue(42.5)),
                A11yActionKind::SetValue,
                Some(A11yActionPayload::Numeric { value: 42.5 }),
            ),
            (
                accesskit::Action::Increment,
                None,
                A11yActionKind::Increment,
                None,
            ),
            (
                accesskit::Action::Decrement,
                None,
                A11yActionKind::Decrement,
                None,
            ),
            (
                accesskit::Action::Expand,
                None,
                A11yActionKind::Expand,
                None,
            ),
            (
                accesskit::Action::Collapse,
                None,
                A11yActionKind::Collapse,
                None,
            ),
        ];

        for (ak_action, data, expected_kind, expected_payload) in cases {
            let req = accesskit::ActionRequest {
                action: ak_action,
                target_tree: accesskit::TreeId::ROOT,
                target_node: input_id,
                data,
            };
            let decoded = from_accesskit_action(&req, &tree).expect("valid action decodes");
            assert_eq!(decoded.target_key.as_ref(), Some(&input_key));
            assert_eq!(decoded.action, expected_kind);
            assert_eq!(decoded.payload, expected_payload);
        }

        // Unknown node ID is safely ignored.
        let unknown = accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: accesskit::NodeId(0xdead_beef),
            data: None,
        };
        assert!(from_accesskit_action(&unknown, &tree).is_none());

        // Unsupported action kind is safely ignored.
        let unsupported = accesskit::ActionRequest {
            action: accesskit::Action::ShowContextMenu,
            target_tree: accesskit::TreeId::ROOT,
            target_node: input_id,
            data: None,
        };
        assert!(from_accesskit_action(&unsupported, &tree).is_none());
    }
}
