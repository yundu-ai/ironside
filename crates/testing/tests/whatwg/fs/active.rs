//! Active conformance tests exercising real shipped Ironside file capability & governance APIs:
//! - `ironside_core::os_capabilities` (`CAP_PICKER_OPEN`, `OsPermission::Files`,
//!   `MemoryOsCapabilities::{pick_files, pick_media, save_file}`, full permission state machine,
//!   error injection, and invocation accounting)
//! - `ironside_kernel::os_capabilities::{OsCapabilityGateway, os_capability_default_deny_policy,
//!   os_capability_agent_governed_policy, domain_semantic_key}` (Default-Deny, Human direct apply,
//!   Agent approval gating with Approve/Reject resolutions, and ActionLog audit records)
//! - `ironside_platform::desktop_services::dialogs::{FileDialogFilter, FileDialogRequest}`

use std::path::PathBuf;

use ironside_core::agent::{ActionError, ActionRisk, Actor, ApprovalDecision, DispatchOutcome};
use ironside_core::os_capabilities::{
    CAP_PICKER_OPEN, FileFilterSpec, FilePickerRequest, MediaKind, MediaPickerRequest,
    MemoryOsCapabilities, OsCapabilityDomain, OsCapabilityError, OsCapabilityHost, OsPermission,
    PermissionRequest, PermissionStatus, PickedItem, SaveFileRequest, capability_domain,
    default_capability_risk, is_high_sensitivity_capability,
};
use ironside_kernel::os_capabilities::{
    OsCapabilityAuditVerdict, OsCapabilityGateway, domain_semantic_key,
    os_capability_agent_governed_policy, os_capability_default_deny_policy,
};
use ironside_platform::desktop_services::dialogs::{FileDialogFilter, FileDialogRequest};

fn sample_picked(path: &str, name: &str, mime: &str, size: u64) -> PickedItem {
    PickedItem {
        path_or_uri: path.into(),
        display_name: Some(name.into()),
        mime_type: Some(mime.into()),
        size_bytes: Some(size),
    }
}

#[test]
fn capability_metadata_and_files_permission_state_machine() {
    assert_eq!(
        capability_domain(CAP_PICKER_OPEN),
        Some(OsCapabilityDomain::ShareAndPicker)
    );
    assert_eq!(
        default_capability_risk(CAP_PICKER_OPEN),
        Some(ActionRisk::Write)
    );
    assert!(!is_high_sensitivity_capability(CAP_PICKER_OPEN));
    assert!(domain_semantic_key(CAP_PICKER_OPEN).is_some());

    let host = MemoryOsCapabilities::new();
    let perm = OsPermission::Files;

    // Initial state is NotDetermined -> requesting transitions to Granted.
    assert_eq!(
        host.permission_query(perm).unwrap(),
        PermissionStatus::NotDetermined
    );
    assert_eq!(
        host.permission_request(&PermissionRequest::new(perm))
            .unwrap(),
        PermissionStatus::Granted
    );
    assert_eq!(
        host.permission_query(perm).unwrap(),
        PermissionStatus::Granted
    );

    // Verify every non-granted status branch maps to its normative error or passthrough.
    let status_matrix = [
        (PermissionStatus::Limited, Ok(PermissionStatus::Limited)),
        (PermissionStatus::Denied, Err(OsCapabilityError::Denied)),
        (
            PermissionStatus::Restricted,
            Err(OsCapabilityError::Restricted),
        ),
        (
            PermissionStatus::PermanentlyDenied,
            Err(OsCapabilityError::PermanentlyDenied),
        ),
        (
            PermissionStatus::Unsupported,
            Err(OsCapabilityError::Unsupported),
        ),
    ];
    for (status, expected) in status_matrix {
        host.set_permission_status(perm, status);
        assert_eq!(
            host.permission_request(&PermissionRequest::new(perm)),
            expected,
            "permission status {status:?} must produce {expected:?}"
        );
    }

    // Scripted override and query error injection.
    host.set_permission_request_outcome(perm, Ok(PermissionStatus::Granted));
    assert_eq!(
        host.permission_request(&PermissionRequest::new(perm))
            .unwrap(),
        PermissionStatus::Granted
    );
    host.set_permission_query_error(Some(OsCapabilityError::Unavailable));
    assert_eq!(
        host.permission_query(perm),
        Err(OsCapabilityError::Unavailable)
    );
}

#[test]
fn memory_host_pick_files_pick_media_and_save_file_outcomes() {
    let host = MemoryOsCapabilities::new();
    assert_eq!(host.invocation_count(), 0);

    // Default empty outcomes.
    assert!(
        host.pick_files(&FilePickerRequest::default())
            .unwrap()
            .is_empty()
    );
    assert!(
        host.pick_media(&MediaPickerRequest::default())
            .unwrap()
            .is_empty()
    );
    assert!(
        host.save_file(&SaveFileRequest::default())
            .unwrap()
            .is_none()
    );
    assert_eq!(host.invocation_count(), 3);

    // Multi-file selection with filters.
    let items = vec![
        sample_picked("/sandbox/a.json", "a.json", "application/json", 128),
        sample_picked("/sandbox/b.txt", "b.txt", "text/plain", 64),
    ];
    host.set_pick_files_outcome(Ok(items.clone()));
    let picked = host
        .pick_files(&FilePickerRequest {
            title: Some("Select Workspace Files".into()),
            multiple: true,
            filters: vec![FileFilterSpec {
                label: "Data".into(),
                extensions: vec!["json".into(), "txt".into()],
            }],
            ..FilePickerRequest::default()
        })
        .unwrap();
    assert_eq!(picked, items);

    // Media picker and save dialog.
    let media = vec![sample_picked(
        "/sandbox/photo.png",
        "photo.png",
        "image/png",
        4096,
    )];
    host.set_pick_media_outcome(Ok(media.clone()));
    assert_eq!(
        host.pick_media(&MediaPickerRequest {
            kind: MediaKind::Image,
            multiple: false,
            max_items: Some(1),
            ..MediaPickerRequest::default()
        })
        .unwrap(),
        media
    );

    let saved_item = sample_picked("/sandbox/export.csv", "export.csv", "text/csv", 512);
    host.set_save_file_outcome(Ok(Some(saved_item.clone())));
    assert_eq!(
        host.save_file(&SaveFileRequest {
            title: Some("Export CSV".into()),
            suggested_name: Some("export.csv".into()),
            ..SaveFileRequest::default()
        })
        .unwrap(),
        Some(saved_item)
    );

    // Cancellation & denial errors propagate cleanly.
    host.set_pick_files_outcome(Err(OsCapabilityError::Cancelled));
    assert_eq!(
        host.pick_files(&FilePickerRequest::default()),
        Err(OsCapabilityError::Cancelled)
    );
    host.set_save_file_outcome(Err(OsCapabilityError::Denied));
    assert_eq!(
        host.save_file(&SaveFileRequest::default()),
        Err(OsCapabilityError::Denied)
    );
}

#[test]
fn kernel_os_capability_gateway_default_deny_and_agent_approval_pipeline() {
    // 1. Default-Deny blocks all actors.
    let mut deny_gw = OsCapabilityGateway::new(
        MemoryOsCapabilities::new(),
        os_capability_default_deny_policy(),
    )
    .expect("mount default-deny gateway");
    assert!(matches!(
        deny_gw.pick_files(Actor::agent("assistant"), &FilePickerRequest::default()),
        Err(ActionError::PermissionDenied { .. })
    ));
    assert_eq!(deny_gw.host().invocation_count(), 0);

    // 2. Production governed policy: Human applies directly; Agent requires approval; Plugin denied.
    let host = MemoryOsCapabilities::new();
    host.set_pick_files_outcome(Ok(vec![sample_picked(
        "/sandbox/doc.md",
        "doc.md",
        "text/markdown",
        256,
    )]));
    host.set_save_file_outcome(Ok(Some(sample_picked(
        "/sandbox/out.json",
        "out.json",
        "application/json",
        99,
    ))));
    let mut gw = OsCapabilityGateway::new(host, os_capability_agent_governed_policy())
        .expect("mount governed gateway");

    // Plugin is denied by default.
    assert!(matches!(
        gw.pick_files(Actor::plugin("ext.fs"), &FilePickerRequest::default()),
        Err(ActionError::PermissionDenied { .. })
    ));

    // Human directly executes pick_files and produces an audit record.
    let human_res = gw
        .pick_files(Actor::human("alice"), &FilePickerRequest::default())
        .expect("human pick_files");
    assert!(matches!(human_res, DispatchOutcome::Applied { .. }));
    assert_eq!(gw.host().invocation_count(), 1);

    // Agent save_file is gated behind PendingApproval until human approves.
    let agent_res = gw
        .save_file(
            Actor::agent("copilot"),
            &SaveFileRequest {
                suggested_name: Some("out.json".into()),
                ..SaveFileRequest::default()
            },
        )
        .expect("agent save_file queued");
    let approval_id = match agent_res {
        DispatchOutcome::PendingApproval(approval) => approval.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    assert_eq!(
        gw.host().invocation_count(),
        1,
        "host not called before approval"
    );
    assert_eq!(gw.pending_approvals().len(), 1);

    // Approve and verify execution + audit trail.
    gw.decide_approval(
        approval_id,
        Actor::human("alice"),
        ApprovalDecision::Approve {
            reason: Some("verified export path".into()),
        },
    )
    .expect("approve save_file");
    assert_eq!(gw.host().invocation_count(), 2);
    assert!(gw.pending_approvals().is_empty());

    // Rejected agent pick_files must never invoke host.
    let pending_reject = gw
        .pick_files(Actor::agent("copilot"), &FilePickerRequest::default())
        .expect("agent pick_files queued");
    let reject_id = match pending_reject {
        DispatchOutcome::PendingApproval(approval) => approval.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    gw.decide_approval(
        reject_id,
        Actor::human("alice"),
        ApprovalDecision::Reject {
            reason: "untrusted read".into(),
        },
    )
    .expect("reject pick_files");
    assert_eq!(gw.host().invocation_count(), 2);

    let audits = gw.audit_records().expect("audit records");
    assert!(
        audits
            .iter()
            .any(|a| a.verdict == OsCapabilityAuditVerdict::Applied)
    );
    assert!(
        audits
            .iter()
            .any(|a| a.verdict == OsCapabilityAuditVerdict::PendingApproval)
    );
}

#[test]
fn desktop_file_dialog_request_builder_contract() {
    let req = FileDialogRequest::new()
        .title("Export Archive")
        .default_file_name("bundle.tar.gz")
        .default_directory(PathBuf::from("/tmp"))
        .filter(FileDialogFilter::new("Archives", ["tar", "gz"]))
        .filter(FileDialogFilter::new("All Files", ["*"]));

    assert_eq!(req.title.as_deref(), Some("Export Archive"));
    assert_eq!(req.default_file_name.as_deref(), Some("bundle.tar.gz"));
    assert_eq!(req.default_directory, Some(PathBuf::from("/tmp")));
    assert_eq!(req.filters.len(), 2);
    assert_eq!(req.filters[0].name, "Archives");
    assert_eq!(req.filters[0].extensions, vec!["tar", "gz"]);
}
