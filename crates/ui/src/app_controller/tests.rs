use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use ironside_core::agent::{
    ActionRequest, Actor, ApprovalDecision, ApprovalStatus, DispatchOutcome, Revision,
};
use ironside_core::geometry::Size;
use ironside_core::semantic::SemanticKey;
use ironside_core::widget::WidgetKind;
use ironside_kernel::{AgentKernel, KernelHandle};
use ironside_widget::semantic_surface::{KernelSurface, SemanticRenderMetrics};
use serde_json::json;

use crate::desktop_host::DesktopApp;
use crate::todo_app::{
    TodoApp, TodoKernelApp, TodoMetrics, TodoState, todo_default_kernel_config, todo_view_overrides,
};

use super::{AppController, AppLifecycleState, TouchPhase};

fn spawn_todo_kernel() -> KernelHandle {
    let kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        todo_default_kernel_config(),
    )
    .expect("mount TodoKernelApp");
    KernelHandle::spawn(kernel)
}

fn find_widget_center_physical(controller: &AppController, needle: &str) -> Option<(f32, f32)> {
    let app = controller.app()?;
    let tree = app.runtime().widget_tree()?;
    let scale = app.scale_factor();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let widget = tree.get(id)?;
        if let WidgetKind::Text(text) = widget.kind()
            && text.contains(needle)
        {
            let rect = app.layout().geometry(id)?.rect;
            return Some((
                (rect.x + rect.width * 0.5) * scale,
                (rect.y + rect.height * 0.5) * scale,
            ));
        }
        for &child in widget.children().iter().rev() {
            stack.push(child);
        }
    }
    None
}

#[test]
fn desktop_app_clear_focus_blurs_semantic_text_input_and_releases_edit_lease() {
    let handle = spawn_todo_kernel();
    let actor = Actor::human("mobile-user").with_session("mobile-clear-focus");
    let (surface, _sync) = KernelSurface::attach(
        handle.clone(),
        actor,
        SemanticRenderMetrics::mobile(),
        todo_view_overrides(),
    );
    let mut app = DesktopApp::new(surface, Size::new(390.0, 844.0), 3.0);
    assert!(handle.snapshot().wait().active_leases.is_empty());

    // Focusing the first focusable widget (`todo/input`) acquires an EditLease.
    assert!(app.focus_next().is_some());
    assert_eq!(handle.snapshot().wait().active_leases.len(), 1);

    // Clearing focus sends blur to SemanticTextInput and releases the lease immediately.
    assert!(app.clear_focus());
    assert!(handle.snapshot().wait().active_leases.is_empty());
    assert!(!app.clear_focus());
}

#[test]
fn standalone_component_mode_remains_backwards_compatible() {
    let mut ctrl = AppController::new();
    let state = TodoState::new();
    ctrl.start(TodoApp::with_state(state.clone()).with_metrics(TodoMetrics::desktop()));
    assert_eq!(ctrl.state(), AppLifecycleState::StartedNoSurface);
    assert!(ctrl.kernel_handle().is_none());
    assert!(ctrl.revision().is_none());
    assert!(ctrl.pending_approvals().is_empty());

    assert!(ctrl.on_text_input("回归项"));
    assert!(ctrl.handle_submit());
    assert_eq!(state.items().len(), 1);
    assert_eq!(state.items()[0].title, "回归项");
}

#[test]
fn kernel_focus_input_edit_lease_and_coalesced_wakeup_with_background_silence() {
    let handle = spawn_todo_kernel();
    let actor = Actor::human("mobile-user").with_session("mobile-unit");
    let agent = Actor::agent("agent-bot").with_session("agent-unit");

    let mut ctrl = AppController::new();
    let wakes = Arc::new(AtomicUsize::new(0));
    let wakes_ref = Arc::clone(&wakes);
    ctrl.set_redraw_callback(move || {
        wakes_ref.fetch_add(1, Ordering::SeqCst);
    });

    ctrl.start_with_kernel(
        handle.clone(),
        actor,
        SemanticRenderMetrics::mobile(),
        todo_view_overrides(),
    );
    assert_eq!(ctrl.state(), AppLifecycleState::StartedNoSurface);
    assert_eq!(ctrl.revision(), Some(Revision::initial()));
    // Starting with kernel must NOT pre-focus the input or grab an EditLease prematurely.
    assert!(handle.snapshot().wait().active_leases.is_empty());

    // Coalescing: 3 back-to-back agent writes before UI sync produce only 1 wakeup.
    for idx in 1..=3 {
        handle
            .dispatch(ActionRequest::new(
                agent.clone(),
                "todo.add",
                json!({ "title": format!("burst-{idx}") }),
            ))
            .wait()
            .expect("agent add succeeds");
    }
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    assert!(ctrl.sync_from_kernel_if_dirty());
    assert_eq!(ctrl.revision(), Some(Revision::new(3)));
    assert!(!ctrl.sync_if_dirty());

    // After UI sync clears `wake_pending`, the next external write wakes again.
    handle
        .dispatch(ActionRequest::new(
            agent.clone(),
            "todo.add",
            json!({ "title": "after-sync" }),
        ))
        .wait()
        .expect("agent add 4 succeeds");
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
    assert!(ctrl.sync_if_dirty());
    assert_eq!(ctrl.revision(), Some(Revision::new(4)));

    // Attach headless surface, tap input to acquire lease, type + backspace + submit.
    ctrl.attach_headless_surface(1170, 2532, 3.0)
        .expect("attach 3x headless");
    let (in_x, in_y) = find_widget_center_physical(&ctrl, "输入待办").expect("input center");
    assert!(ctrl.on_touch(TouchPhase::Down, in_x, in_y));
    assert_eq!(handle.snapshot().wait().active_leases.len(), 1);

    assert!(!ctrl.on_text_input(""));
    assert!(!ctrl.on_text_input("\n"));
    assert!(ctrl.handle_text_input("手机输入X"));
    assert!(ctrl.handle_backspace());
    assert!(ctrl.handle_submit());
    assert_eq!(ctrl.revision(), Some(Revision::new(5)));
    assert!(
        handle
            .snapshot()
            .wait()
            .semantic_tree
            .nodes()
            .values()
            .any(|n| n.label.as_deref() == Some("手机输入"))
    );

    // Backgrounding clears focus, releases active leases, silences redraw wakeups, and keeps
    // `human_attached = true` so destructive agent actions queue pending approval.
    let wakes_before_bg = wakes.load(Ordering::SeqCst);
    ctrl.on_background();
    assert_eq!(ctrl.state(), AppLifecycleState::Paused);
    assert!(handle.snapshot().wait().active_leases.is_empty());

    let delete_outcome = handle
        .dispatch(
            ActionRequest::new(agent.clone(), "todo.delete", json!({ "id": 1 }))
                .with_target(SemanticKey::new("todo/list/item:1").unwrap()),
        )
        .wait()
        .expect("destructive delete queues approval");
    let approval_id = match delete_outcome {
        DispatchOutcome::PendingApproval(record) => record.id,
        other => panic!("expected PendingApproval while backgrounded, got {other:?}"),
    };
    assert_eq!(wakes.load(Ordering::SeqCst), wakes_before_bg);

    // Resuming recreates the surface and force-syncs pending approvals & latest revision.
    ctrl.resume_headless_surface(1170, 2532, 3.0)
        .expect("resume 3x headless");
    assert_eq!(ctrl.state(), AppLifecycleState::Active);
    let approvals = ctrl.pending_approvals();
    assert_eq!(approvals.len(), 1);
    assert_eq!(approvals[0].id, approval_id);

    let resolution = ctrl
        .decide_approval(
            approval_id,
            ApprovalDecision::Approve {
                reason: Some("approved on mobile".into()),
            },
        )
        .expect("decide approval succeeds");
    assert_eq!(resolution.approval.status, ApprovalStatus::Approved);
    assert_eq!(ctrl.revision(), Some(Revision::new(6)));
    assert!(ctrl.pending_approvals().is_empty());
}

#[test]
fn dropping_controller_unsubscribes_and_releases_active_leases() {
    let handle = spawn_todo_kernel();
    let actor = Actor::human("mobile-user").with_session("mobile-drop");
    let agent = Actor::agent("agent-bot").with_session("agent-drop");
    let wakes = Arc::new(AtomicUsize::new(0));

    {
        let mut ctrl = AppController::new();
        let wakes_ref = Arc::clone(&wakes);
        ctrl.set_redraw_callback(move || {
            wakes_ref.fetch_add(1, Ordering::SeqCst);
        });
        ctrl.start_with_kernel(
            handle.clone(),
            actor,
            SemanticRenderMetrics::mobile(),
            todo_view_overrides(),
        );
        assert!(ctrl.focus_next().is_some());
        assert_eq!(handle.snapshot().wait().active_leases.len(), 1);
    }

    // After Drop, active leases are zero and further kernel mutations do not invoke the callback.
    assert!(handle.snapshot().wait().active_leases.is_empty());
    let wakes_after_drop = wakes.load(Ordering::SeqCst);
    handle
        .dispatch(ActionRequest::new(
            agent,
            "todo.add",
            json!({ "title": "post-drop" }),
        ))
        .wait()
        .expect("add after drop");
    assert_eq!(wakes.load(Ordering::SeqCst), wakes_after_drop);
}
