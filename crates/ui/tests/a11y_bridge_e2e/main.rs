//! Offline 3-Seam E2E verification for Phase 3C:
//! - Seam 1: All 8 semantic families + MediaTrack + VectorGraphic + Approval -> layout geometry + DTO Schema + AccessKit TreeUpdate
//! - Seam 2: TodoKernelApp focus shift, list head deletion ID stability, and Assertive Approval live announcement
//! - Seam 3: MockAccessibilityHost + DesktopApp + AppController action replay driving TodoKernelApp + error notice flush

use std::collections::HashSet;

use common::{RichStudioApp, assert_schema, mount_todo_desktop, sk, spawn_todo_kernel};
use ironside_core::a11y::{
    A11yActionKind, A11yActionRequestDto, A11ySnapshotDto, A11yTreeUpdateDto, APPROVALS_ROOT_KEY,
    Role, approval_action_key,
};
use ironside_core::agent::{
    ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector, ApprovalStatus,
    CapabilityPolicy, CapabilityRule, DispatchOutcome, Revision,
};
use ironside_core::geometry::Size;
use ironside_core::semantic::{LiveRegionPoliteness, SemanticFamily, SemanticKey};
use ironside_kernel::{AgentKernel, KernelConfig, KernelHandle};
use ironside_platform::MockAccessibilityHost;
use ironside_protocol::schema::CoreSchemaName;
use ironside_ui::todo_app::todo_view_overrides;
use ironside_ui::{AppController, AppLifecycleState, DesktopApp};
use ironside_widget::semantic_surface::{
    A11yDispatchResult, KernelSurface, SemanticRenderMetrics, ViewOverrideRegistry,
};
use serde_json::json;

mod part_1;
mod part_2;

#[allow(dead_code)]
mod common {
    include!("../common/mod.rs");
}

#[cfg(feature = "a11y-accesskit")]
fn verify_accesskit_tree_integrity(
    full: &ironside_core::a11y::AccessibilityTreeUpdate,
    delta: &ironside_core::a11y::AccessibilityTreeUpdate,
) {
    use ironside_platform::a11y::accesskit;
    use ironside_ui::to_accesskit_update;
    use std::collections::HashMap;

    let ak_full = to_accesskit_update(full, 2.0);
    assert_eq!(ak_full.tree_id, accesskit::TreeId::ROOT);
    let root_ak = ak_full.tree.as_ref().expect("TreeInfo on full tree").root;
    let by_id: HashMap<_, _> = ak_full.nodes.iter().map(|(id, n)| (*id, n)).collect();
    let (mut reachable, mut stack) = (HashSet::new(), vec![root_ak]);
    while let Some(id) = stack.pop() {
        assert!(by_id.contains_key(&id), "missing child {id:?}");
        if reachable.insert(id) {
            stack.extend_from_slice(by_id[&id].children());
        }
    }
    assert_eq!(reachable.len(), by_id.len(), "zero orphan nodes");

    let play = full
        .updated_nodes
        .iter()
        .find(|n| n.semantic_key.as_ref().map(SemanticKey::as_str) == Some("studio/play"))
        .unwrap();
    let b = by_id[&accesskit::NodeId(play.id.value())].bounds().unwrap();
    assert!((b.x0 - f64::from(play.bounds.x) * 2.0).abs() < 1e-3);
    assert!((b.y0 - f64::from(play.bounds.y) * 2.0).abs() < 1e-3);
    assert!((b.x1 - f64::from(play.bounds.x + play.bounds.width) * 2.0).abs() < 1e-3);
    assert!((b.y1 - f64::from(play.bounds.y + play.bounds.height) * 2.0).abs() < 1e-3);

    let ak_delta = to_accesskit_update(delta, 2.0);
    assert!(ak_delta.tree.is_none() && ak_delta.nodes.len() == 1);
}

fn decode_or_direct_click(app: &DesktopApp, key: &SemanticKey) -> A11yActionRequestDto {
    #[cfg(feature = "a11y-accesskit")]
    {
        use ironside_platform::a11y::accesskit;
        use ironside_ui::from_accesskit_action;
        let tree = app.current_a11y_tree().unwrap();
        let node_id = tree.id_for_key(key).unwrap();
        let ak_req = accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: accesskit::NodeId(node_id.value()),
            data: None,
        };
        from_accesskit_action(&ak_req, tree).expect("AccessKit Click decodes")
    }
    #[cfg(not(feature = "a11y-accesskit"))]
    {
        let _ = app;
        A11yActionRequestDto::by_key(key.clone(), A11yActionKind::Click)
    }
}
