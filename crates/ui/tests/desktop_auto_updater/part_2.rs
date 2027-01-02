use super::*;

#[test]
fn e2e_approval_rejection_and_first_boot_failure_rollback_with_audit() {
    let root = temp_dir("rollback-and-reject");
    let install_path = root.join("Ironside.msi");
    fs::write(&install_path, b"v2.0.0-known-good").expect("seed v2.0.0");

    let seed = [0xD4u8; 32];
    let pk = ed25519_public_key_from_seed(&seed);
    let manifest_url = "https://releases.ironside.dev/win/latest.json";
    let artifact_url = "https://releases.ironside.dev/win/Ironside-2.1.0.msi";
    let broken_v21 = b"v2.1.0-broken-on-boot";
    let (_m, signed) = signed_release(
        &seed,
        "2.1.0",
        "windows-x86_64",
        artifact_url,
        None,
        "windows-msi",
        broken_v21,
    );

    let mut gov = make_governed(
        &root,
        "win",
        "2.0.0",
        "windows-x86_64",
        manifest_url,
        pk,
        install_path.clone(),
        false,
        MemoryUpdateTransport::new()
            .with_manifest(manifest_url, signed)
            .with_artifact(artifact_url, broken_v21.to_vec()),
        WindowsUpdaterAdapter::new(),
    );
    gov.check_for_updates(Actor::system("updater"))
        .expect("check");
    gov.download_update(Actor::system("updater"))
        .expect("download");

    // First approval request rejected by human -> installed file remains untouched.
    let first_id = match gov
        .request_apply(Actor::system("updater"), &[])
        .expect("req1")
    {
        ApplyDecision::PendingApproval(rec) => rec.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    let rejected = gov
        .decide_apply_approval(
            first_id,
            Actor::human("bob"),
            ApprovalDecision::Reject {
                reason: "postpone until after demo".to_string(),
            },
            &[],
        )
        .expect("reject");
    assert!(matches!(
        rejected,
        ApplyDecision::Rejected { ref approval } if approval.status == ApprovalStatus::Rejected
    ));
    assert_eq!(
        fs::read(&install_path).expect("still v2.0"),
        b"v2.0.0-known-good"
    );

    // Second request approved -> swaps binary -> first-boot probe fails -> atomic rollback to v2.0.0.
    let second_id = match gov
        .request_apply(Actor::system("updater"), &[])
        .expect("req2")
    {
        ApplyDecision::PendingApproval(rec) => rec.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    let applied = gov
        .decide_apply_approval(
            second_id,
            Actor::human("bob"),
            ApprovalDecision::Approve { reason: None },
            &[],
        )
        .expect("approve");
    assert!(matches!(
        applied,
        ApplyDecision::Applied(UpdateApplyOutcome::AppliedPendingRestart {
            relaunch_command: Some(ref cmd),
            ..
        }) if cmd.contains("msiexec /i") && cmd.contains("/qn /norestart")
    ));
    assert_eq!(fs::read(&install_path).expect("v2.1"), broken_v21);

    let recovered = gov
        .recover_or_rollback_on_boot(Actor::system("boot-watchdog"), |_| {
            Err("shader pipeline self-test failed".to_string())
        })
        .expect("rollback");
    assert_eq!(
        recovered,
        BootRecoveryOutcome::RolledBack {
            failed_version: "2.1.0".to_string(),
            restored_version: "2.0.0".to_string(),
            reason: "shader pipeline self-test failed".to_string(),
        }
    );
    assert_eq!(
        fs::read(&install_path).expect("v2.0 restored"),
        b"v2.0.0-known-good"
    );
    assert_eq!(
        gov.updater()
            .journal()
            .load()
            .expect("j")
            .expect("rec")
            .status,
        InstallJournalStatus::RolledBack
    );
    assert!(
        gov.action_log()
            .expect("log")
            .iter()
            .any(|e| e.action == ACTION_UPDATE_ROLLBACK)
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn e2e_macos_sandbox_disabled_linux_readonly_deb_and_appimage_delta() {
    let root = temp_dir("platform-policies");
    let seed = [0xE5u8; 32];
    let pk = ed25519_public_key_from_seed(&seed);
    let manifest_url = "https://releases.ironside.dev/latest.json";

    // 1. macOS App Sandbox disables self-update without touching transport or disk.
    let mut mas = make_governed(
        &root,
        "mas",
        "1.0.0",
        "macos-aarch64",
        manifest_url,
        pk,
        root.join("IronsideMAS.app"),
        false,
        MemoryUpdateTransport::new(),
        MacOsUpdaterAdapter {
            app_sandbox_disabled: true,
        },
    );
    assert!(matches!(
        mas.check_for_updates(Actor::human("carol")).expect("mas"),
        UpdateCheckOutcome::DisabledByPolicy { .. }
    ));

    // 2. Linux .deb / /usr package returns ReadOnlyPackageNotice without mutating disk.
    let deb_url = "https://releases.ironside.dev/ironside_1.5.0_amd64.deb";
    let (_dm, deb_signed) = signed_release(
        &seed,
        "1.5.0",
        "linux-x86_64",
        deb_url,
        None,
        "linux-deb",
        b"deb-archive-payload",
    );
    let mut deb = make_governed(
        &root,
        "deb",
        "1.4.0",
        "linux-x86_64",
        manifest_url,
        pk,
        Path::new("/usr/bin/ironside").to_path_buf(),
        false,
        MemoryUpdateTransport::new()
            .with_manifest(manifest_url, deb_signed)
            .with_artifact(deb_url, b"deb-archive-payload".to_vec()),
        LinuxUpdaterAdapter::new(),
    );
    deb.check_for_updates(Actor::system("bg")).expect("check");
    deb.download_update(Actor::system("bg")).expect("download");
    let deb_id = match deb.request_apply(Actor::system("bg"), &[]).expect("req") {
        ApplyDecision::PendingApproval(rec) => rec.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    assert!(matches!(
        deb.decide_apply_approval(
            deb_id,
            Actor::human("dave"),
            ApprovalDecision::Approve { reason: None },
            &[],
        )
        .expect("approve deb"),
        ApplyDecision::Applied(UpdateApplyOutcome::ReadOnlyPackageNotice {
            ref available_version,
            ..
        }) if available_version == "1.5.0"
    ));

    // 3. Linux writable .AppImage performs block-delta atomic upgrade.
    let appimage_path = root.join("Ironside.AppImage");
    let mut old_img = vec![0x10u8; 2048];
    old_img.extend_from_slice(&[0x20u8; 2048]);
    fs::write(&appimage_path, &old_img).expect("write old AppImage");
    let mut new_img = vec![0x10u8; 2048];
    new_img.extend_from_slice(&[0x99u8; 2048]);
    let delta_patch = encode_block_delta(&old_img, &new_img, 512);

    let full_url = "https://releases.ironside.dev/Ironside-1.5.0.AppImage";
    let delta_url = "https://releases.ironside.dev/Ironside-1.5.0.delta";
    let (_im, img_signed) = signed_release(
        &seed,
        "1.5.0",
        "linux-x86_64",
        full_url,
        Some(delta_url),
        "linux-appimage",
        &new_img,
    );
    let mut appimage = make_governed(
        &root,
        "appimage",
        "1.4.0",
        "linux-x86_64",
        manifest_url,
        pk,
        appimage_path.clone(),
        true,
        MemoryUpdateTransport::new()
            .with_manifest(manifest_url, img_signed)
            .with_artifact(delta_url, delta_patch),
        LinuxUpdaterAdapter::new(),
    );
    appimage
        .check_for_updates(Actor::system("bg"))
        .expect("check");
    assert!(
        appimage
            .download_update(Actor::system("bg"))
            .expect("delta")
            .used_delta
    );
    let img_id = match appimage
        .request_apply(Actor::system("bg"), &[])
        .expect("req")
    {
        ApplyDecision::PendingApproval(rec) => rec.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    assert!(matches!(
        appimage
            .decide_apply_approval(
                img_id,
                Actor::human("dave"),
                ApprovalDecision::Approve { reason: None },
                &[],
            )
            .expect("approve"),
        ApplyDecision::Applied(UpdateApplyOutcome::AppliedPendingRestart {
            used_delta: true,
            ..
        })
    ));
    assert_eq!(fs::read(&appimage_path).expect("new appimage"), new_img);

    let _ = fs::remove_dir_all(&root);
}
