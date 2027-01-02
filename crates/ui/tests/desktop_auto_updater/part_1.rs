use super::*;

#[test]
fn e2e_governed_https_upgrade_respects_edit_lease_approval_and_action_log() {
    let root = temp_dir("governed-upgrade");
    let install_path = root.join("Ironside.app");
    fs::write(&install_path, b"macos-v1.0.0-stable").expect("seed v1.0.0");

    let seed = [0xA1u8; 32];
    let pk = ed25519_public_key_from_seed(&seed);
    let manifest_url = "https://releases.ironside.dev/desktop/latest.json";
    let artifact_url = "https://releases.ironside.dev/desktop/Ironside-1.2.0.app";
    let new_binary = b"macos-v1.2.0-signed-payload";
    let (_m, signed) = signed_release(
        &seed,
        "1.2.0",
        "macos-aarch64",
        artifact_url,
        None,
        "macos-app",
        new_binary,
    );
    let mut governed = make_governed(
        &root,
        "main",
        "1.0.0",
        "macos-aarch64",
        manifest_url,
        pk,
        install_path.clone(),
        false,
        MemoryUpdateTransport::new()
            .with_manifest(manifest_url, signed)
            .with_artifact(artifact_url, new_binary.to_vec()),
        MacOsUpdaterAdapter::direct_distribution(),
    );

    // Unauthorized plugin is blocked under Default-Deny and recorded in ActionLog.
    assert!(matches!(
        governed.check_for_updates(Actor::plugin("untrusted-ext")),
        Err(GovernedUpdaterError::Kernel(
            ActionError::PermissionDenied { .. }
        ))
    ));

    // Background agent checks & downloads verified HTTPS update.
    let agent = Actor::agent("release-watcher");
    assert!(matches!(
        governed.check_for_updates(agent.clone()).expect("check"),
        UpdateCheckOutcome::UpdateAvailable { ref manifest, .. } if manifest.version == "1.2.0"
    ));
    let receipt = governed.download_update(agent.clone()).expect("download");
    assert_eq!(receipt.sha256, sha256_hex(new_binary));

    // Active EditLease on the user's TodoKernelApp prevents interrupting active writing.
    let mut todo_kernel = AgentKernel::mount(TodoKernelApp::new()).expect("mount todo kernel");
    let human = Actor::human("alice");
    let edit_target = SemanticKey::new("todo/input").expect("semantic key");
    todo_kernel
        .acquire_edit_lease(edit_target.clone(), human.clone(), 60)
        .expect("acquire lease");

    assert!(matches!(
        governed
            .request_apply_for_kernel(agent.clone(), &todo_kernel)
            .expect("defer"),
        ApplyDecision::DeferredByActiveEditLease { ref leases }
            if leases.len() == 1 && leases[0].target == edit_target
    ));
    assert_eq!(fs::read(&install_path).expect("v1"), b"macos-v1.0.0-stable");

    // Release EditLease -> update.apply parks for explicit Approval.
    assert!(todo_kernel.release_edit_lease(&edit_target, &human));
    let approval_id = match governed
        .request_apply_for_kernel(agent.clone(), &todo_kernel)
        .expect("park")
    {
        ApplyDecision::PendingApproval(rec) => {
            assert_eq!(rec.status, ApprovalStatus::Pending);
            rec.id
        }
        other => panic!("expected PendingApproval, got {other:?}"),
    };

    // Agent cannot self-approve.
    assert!(matches!(
        governed.decide_apply_approval_for_kernel(
            approval_id,
            agent,
            ApprovalDecision::Approve { reason: None },
            &todo_kernel,
        ),
        Err(GovernedUpdaterError::Kernel(
            ActionError::PermissionDenied { .. }
        ))
    ));

    // If user starts editing again mid-approval, approval is deferred without consuming approval_id.
    todo_kernel
        .acquire_edit_lease(edit_target.clone(), human.clone(), 30)
        .expect("re-acquire lease");
    assert!(matches!(
        governed
            .decide_apply_approval_for_kernel(
                approval_id,
                human.clone(),
                ApprovalDecision::Approve { reason: None },
                &todo_kernel,
            )
            .expect("mid-approval defer"),
        ApplyDecision::DeferredByActiveEditLease { .. }
    ));
    assert!(todo_kernel.release_edit_lease(&edit_target, &human));

    // Human approves after lease release -> atomic swap executes and clears staging.
    let applied = governed
        .decide_apply_approval_for_kernel(
            approval_id,
            human,
            ApprovalDecision::Approve {
                reason: Some("ready to restart".to_string()),
            },
            &todo_kernel,
        )
        .expect("human approve");
    assert!(matches!(
        applied,
        ApplyDecision::Applied(UpdateApplyOutcome::AppliedPendingRestart {
            ref from_version,
            ref to_version,
            ..
        }) if from_version == "1.0.0" && to_version == "1.2.0"
    ));
    assert_eq!(fs::read(&install_path).expect("v1.2"), new_binary);
    assert!(backup_path_for(&install_path).exists());
    assert!(
        fs::read_dir(root.join("staging-main"))
            .expect("staging")
            .next()
            .is_none()
    );

    // First boot confirms healthy and deletes `.prev`.
    assert_eq!(
        governed
            .confirm_boot_healthy(Actor::system("boot-probe"))
            .expect("confirm"),
        BootRecoveryOutcome::ConfirmedHealthy {
            version: "1.2.0".to_string()
        }
    );
    assert!(!backup_path_for(&install_path).exists());

    // ActionLog contains full deterministic audit trail and exports valid NDJSON.
    let log = governed.action_log().expect("action log");
    let actions: Vec<&str> = log.iter().map(|e| e.action.as_str()).collect();
    for expected in [
        ACTION_UPDATE_CHECK,
        ACTION_UPDATE_DOWNLOAD,
        ACTION_UPDATE_DEFER,
        ACTION_UPDATE_APPLY,
        ACTION_UPDATE_BOOT_HEALTH,
    ] {
        assert!(
            actions.contains(&expected),
            "missing `{expected}` in ActionLog"
        );
    }
    assert!(log.iter().any(|e| matches!(
        &e.outcome,
        ActionLogOutcome::ApprovalDecided {
            status: ApprovalStatus::Approved,
            ..
        }
    )));
    assert_eq!(
        governed
            .export_action_log_ndjson()
            .expect("ndjson")
            .lines()
            .count(),
        log.len()
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn e2e_security_rejects_http_tampered_manifest_wrong_pubkey_and_corrupt_payload() {
    let root = temp_dir("security-hardening");
    let install_path = root.join("Ironside.exe");
    fs::write(&install_path, b"v1.0.0-clean").expect("seed v1");
    let seed = [0xB2u8; 32];
    let pk = ed25519_public_key_from_seed(&seed);
    let wrong_pk = ed25519_public_key_from_seed(&[0xC3u8; 32]);
    let manifest_url = "https://releases.ironside.dev/latest.json";
    let artifact_url = "https://releases.ironside.dev/ironside-1.3.0.msi";

    // 1. Plaintext HTTP manifest URL rejected.
    let mut http_gov = make_governed(
        &root,
        "http",
        "1.0.0",
        "windows-x86_64",
        "http://releases.ironside.dev/latest.json",
        pk,
        install_path.clone(),
        false,
        MemoryUpdateTransport::new(),
        WindowsUpdaterAdapter::new(),
    );
    assert!(matches!(
        http_gov.check_for_updates(Actor::system("bg")),
        Err(GovernedUpdaterError::Updater(
            UpdaterError::InsecureUrl { .. }
        ))
    ));
    assert!(
        http_gov
            .action_log()
            .expect("log")
            .iter()
            .any(|e| matches!(e.outcome, ActionLogOutcome::Rejected { .. }))
    );

    // 2. Tampered manifest JSON rejected.
    let (mut manifest, signed) = signed_release(
        &seed,
        "1.3.0",
        "windows-x86_64",
        artifact_url,
        None,
        "windows-msi",
        b"authentic-msi",
    );
    manifest.release_notes.push_str(" [tampered]");
    let tampered = SignedManifest {
        manifest_json: manifest.to_json(),
        signature_ed25519: signed.signature_ed25519.clone(),
    };
    let mut tamper_gov = make_governed(
        &root,
        "tamper",
        "1.0.0",
        "windows-x86_64",
        manifest_url,
        pk,
        install_path.clone(),
        false,
        MemoryUpdateTransport::new().with_manifest(manifest_url, tampered),
        WindowsUpdaterAdapter::new(),
    );
    assert!(matches!(
        tamper_gov.check_for_updates(Actor::system("bg")),
        Err(GovernedUpdaterError::Updater(
            UpdaterError::InvalidSignature { .. }
        ))
    ));

    // 3. Wrong pinned public key rejected.
    let mut wrong_pk_gov = make_governed(
        &root,
        "wrong-pk",
        "1.0.0",
        "windows-x86_64",
        manifest_url,
        wrong_pk,
        install_path.clone(),
        false,
        MemoryUpdateTransport::new().with_manifest(manifest_url, signed.clone()),
        WindowsUpdaterAdapter::new(),
    );
    assert!(matches!(
        wrong_pk_gov.check_for_updates(Actor::system("bg")),
        Err(GovernedUpdaterError::Updater(
            UpdaterError::InvalidSignature { .. }
        ))
    ));

    // 4. Corrupted download fails SHA-256 and leaves zero files in staging.
    let mut corrupt_gov = make_governed(
        &root,
        "corrupt",
        "1.0.0",
        "windows-x86_64",
        manifest_url,
        pk,
        install_path.clone(),
        false,
        MemoryUpdateTransport::new()
            .with_manifest(manifest_url, signed)
            .with_artifact(artifact_url, b"corrupted-msi".to_vec()),
        WindowsUpdaterAdapter::new(),
    );
    corrupt_gov
        .check_for_updates(Actor::system("bg"))
        .expect("check");
    assert!(matches!(
        corrupt_gov.download_update(Actor::system("bg")),
        Err(GovernedUpdaterError::Updater(
            UpdaterError::ChecksumMismatch { .. }
        ))
    ));
    assert!(
        fs::read_dir(root.join("staging-corrupt"))
            .expect("staging")
            .next()
            .is_none()
    );
    assert_eq!(
        fs::read(&install_path).expect("v1 untouched"),
        b"v1.0.0-clean"
    );

    let _ = fs::remove_dir_all(&root);
}
