use std::path::PathBuf;
use std::rc::Rc;

use ironside_core::agent::{
    ActionRequest, Actor, ApprovalDecision, ApprovalStatus, DispatchOutcome,
};
use ironside_core::geometry::Size;
use ironside_core::text::TextEditor;
use ironside_kernel::{AgentKernel, KernelHandle, replay_action_log_ndjson};
use ironside_widget::UiTestHarness;
use serde_json::json;

use crate::kernel_app::{TaskRunnerKernelApp, runner_default_kernel_config};
use crate::recipe::{JobGroup, JobSpec, PipelineRecipe, discover_project_jobs, split_args};
use crate::runner::{JobStatus, run_batch_blocking};
use crate::state::RunnerState;
use crate::view::RunnerRoot;

#[test]
fn recipe_roundtrips_json_and_splits_quoted_args() {
    assert_eq!(
        split_args("test --workspace -- \"hello world\" 'a b'"),
        vec!["test", "--workspace", "--", "hello world", "a b"]
    );
    let recipe = PipelineRecipe {
        name: "nightly".into(),
        max_concurrency: 4,
        skip_succeeded: true,
        jobs: vec![JobSpec {
            id: "j1".into(),
            name: "Version".into(),
            group: JobGroup::Check,
            program: "rustc".into(),
            args: vec!["--version".into()],
            working_dir: ".".into(),
            enabled: true,
        }],
    };
    let json = recipe.to_pretty_json().expect("serialize");
    let parsed = PipelineRecipe::from_json(&json).expect("parse");
    assert_eq!(parsed, recipe);
}

#[test]
fn real_batch_runner_executes_concurrent_subprocesses_and_captures_output() {
    let jobs = vec![
        JobSpec {
            id: "rustc-ver".into(),
            name: "rustc version".into(),
            group: JobGroup::Check,
            program: "rustc".into(),
            args: vec!["--version".into()],
            working_dir: String::new(),
            enabled: true,
        },
        JobSpec {
            id: "cargo-ver".into(),
            name: "cargo version".into(),
            group: JobGroup::Check,
            program: "cargo".into(),
            args: vec!["--version".into()],
            working_dir: String::new(),
            enabled: true,
        },
        JobSpec {
            id: "missing-bin".into(),
            name: "missing binary".into(),
            group: JobGroup::Custom,
            program: "__definitely_nonexistent_ironside_binary__".into(),
            args: vec![],
            working_dir: String::new(),
            enabled: true,
        },
    ];

    let results = run_batch_blocking(jobs, 2);
    assert_eq!(results.len(), 3);
    assert_eq!(results[0].status, JobStatus::Succeeded);
    assert!(results[0].log_lines >= 2);
    assert_eq!(results[1].status, JobStatus::Succeeded);
    assert_eq!(results[2].status, JobStatus::Failed);
}

#[test]
fn agent_custom_command_registration_requires_human_approval_and_replays() {
    let jobs = discover_project_jobs(&PathBuf::from("."));
    let kernel = AgentKernel::mount_with_config(
        TaskRunnerKernelApp::new(".".into(), jobs.clone(), 3),
        runner_default_kernel_config(),
    )
    .expect("mount");
    let handle = KernelHandle::local(kernel);

    // Agent can tune concurrency (`Write`).
    let tuned = handle
        .dispatch(ActionRequest::new(
            Actor::agent("ci-bot"),
            "runner.set_concurrency",
            json!({ "max_concurrency": 4, "skip_succeeded": false }),
        ))
        .wait()
        .expect("tune");
    assert!(matches!(tuned, DispatchOutcome::Applied(_)));

    // Registering arbitrary command by Agent must pause for human Approval.
    let pending = handle
        .dispatch(ActionRequest::new(
            Actor::agent("ci-bot"),
            "runner.add_job",
            json!({
                "id": "agent-custom",
                "name": "Run rustc",
                "program": "rustc",
                "args": "--version",
                "group": "custom"
            }),
        ))
        .wait()
        .expect("add_job");
    let approval_id = match pending {
        DispatchOutcome::PendingApproval(rec) => {
            assert_eq!(rec.status, ApprovalStatus::Pending);
            rec.id
        }
        other => panic!("expected PendingApproval, got {other:?}"),
    };

    handle
        .decide_approval(
            approval_id,
            Actor::human("maintainer"),
            ApprovalDecision::Approve {
                reason: Some("verified safe command".into()),
            },
        )
        .wait()
        .expect("approve");

    let ndjson = handle.export_action_log_ndjson().wait().expect("ndjson");
    let replayed = replay_action_log_ndjson(
        TaskRunnerKernelApp::new(".".into(), jobs, 3),
        runner_default_kernel_config(),
        &ndjson,
    )
    .expect("replay");
    assert_eq!(replayed.revision(), handle.snapshot().wait().revision);
}

#[test]
fn ui_harness_renders_queue_modal_and_approval_console() {
    let dir = PathBuf::from(".");
    let jobs = discover_project_jobs(&dir);
    let kernel = AgentKernel::mount_with_config(
        TaskRunnerKernelApp::new(dir.display().to_string(), jobs.clone(), 2),
        runner_default_kernel_config(),
    )
    .expect("mount");
    let handle = KernelHandle::local(kernel);
    let state = RunnerState::new(dir, jobs, 2, handle, None);

    let mut harness = UiTestHarness::mount(
        RunnerRoot {
            state: Rc::clone(&state),
            table_height: 580.0,
        },
        Size::new(1320.0, 780.0),
    );
    let texts = harness.rendered_texts();
    assert!(texts.iter().any(|t| t.contains("Task Runner")));
    assert!(texts.iter().any(|t| t.contains("全部运行")));

    // Open add-job modal and create a real custom job.
    state.add_dialog_open.set(true);
    harness.update();
    assert!(harness.runtime().has_modal_overlay());
    state.form_name.set(TextEditor::with_text("测试自定义作业"));
    state.form_program.set(TextEditor::with_text("rustc"));
    state.form_args.set(TextEditor::with_text("--version"));
    assert!(state.submit_add_job());
    harness.update();
    assert!(!harness.runtime().has_modal_overlay());
    assert!(
        harness
            .rendered_texts()
            .iter()
            .any(|t| t.contains("测试自定义作业"))
    );

    // Simulate Agent approval flow inside UI.
    state.simulate_agent_custom_job();
    harness.update();
    assert_eq!(state.pending_approval_count(), 1);
    assert!(harness.rendered_texts().iter().any(|t| t.contains("批准")));
}
