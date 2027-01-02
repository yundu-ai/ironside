use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_workspace(name: &str) -> PathBuf {
    let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ironside-updater-unit-{name}-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_signed_release(
    seed: &[u8; 32],
    version: &str,
    target_key: &str,
    url: &str,
    delta_url: Option<&str>,
    format: &str,
    payload: &[u8],
) -> (UpdateManifest, SignedManifest) {
    let mut targets = BTreeMap::new();
    targets.insert(
        target_key.to_string(),
        UpdateTargetArtifact {
            url: url.to_string(),
            delta_url: delta_url.map(str::to_string),
            sha256: sha256_hex(payload),
            signature_ed25519: hex_encode(&ed25519_sign(seed, payload)),
            format: format.to_string(),
        },
    );
    let manifest = UpdateManifest {
        version: version.to_string(),
        release_notes: format!("Release {version}"),
        published_at: "2026-12-25T00:00:00Z".to_string(),
        targets,
    };
    let signed = SignedManifest {
        manifest_json: manifest.to_json(),
        signature_ed25519: manifest.sign_manifest(seed),
    };
    (manifest, signed)
}

#[test]
fn semver_ordering_and_https_url_validation() {
    let a1 = SemVer::parse("1.2.0-alpha.1").expect("alpha.1");
    let a2 = SemVer::parse("1.2.0-alpha.2").expect("alpha.2");
    let beta = SemVer::parse("1.2.0-beta.1").expect("beta.1");
    let rel = SemVer::parse("1.2.0+build.42").expect("rel");
    assert!(a1 < a2 && a2 < beta && beta < rel);
    assert_eq!(rel, SemVer::parse("1.2.0").expect("1.2.0"));

    assert!(validate_https_url("https://updates.ironside.dev/latest.json").is_ok());
    for bad in [
        "http://updates.ironside.dev/latest.json",
        "file:///tmp/latest.json",
        "https://",
        "https://updates.ironside.dev/latest.json\n",
    ] {
        assert!(matches!(
            validate_https_url(bad),
            Err(UpdaterError::InsecureUrl { .. })
        ));
    }
}

#[test]
fn canonical_manifest_signing_rejects_tampering_wrong_key_and_http_artifact_url() {
    let seed = [0x11u8; 32];
    let pk = ed25519_public_key_from_seed(&seed);
    let wrong_pk = ed25519_public_key_from_seed(&[0x22u8; 32]);
    let (mut manifest, signed) = build_signed_release(
        &seed,
        "1.2.0",
        "macos-aarch64",
        "https://updates.ironside.dev/app-1.2.0.dmg",
        None,
        "macos-dmg",
        b"v1.2.0-binary",
    );

    let parsed = UpdateManifest::from_json(&signed.manifest_json).expect("parse manifest");
    assert_eq!(parsed, manifest);
    assert!(
        parsed
            .verify_manifest_signature(&pk, &signed.signature_ed25519)
            .is_ok()
    );
    assert!(matches!(
        parsed.verify_manifest_signature(&wrong_pk, &signed.signature_ed25519),
        Err(UpdaterError::InvalidSignature { .. })
    ));

    manifest.release_notes.push_str(" tampered");
    assert!(matches!(
        manifest.verify_manifest_signature(&pk, &signed.signature_ed25519),
        Err(UpdaterError::InvalidSignature { .. })
    ));

    manifest
        .targets
        .get_mut("macos-aarch64")
        .expect("target")
        .url = "http://updates.ironside.dev/app-1.2.0.dmg".to_string();
    assert!(matches!(
        manifest.validate(),
        Err(UpdaterError::InsecureUrl { .. })
    ));
}

#[test]
fn corrupted_or_interrupted_download_cleans_staging_dir_with_zero_residue() {
    let root = temp_workspace("staging-clean");
    let install_path = root.join("Ironside.app");
    fs::write(&install_path, b"v1.0.0-healthy").expect("write v1");
    let staging_root = root.join("staging");

    let seed = [0x33u8; 32];
    let pk = ed25519_public_key_from_seed(&seed);
    let manifest_url = "https://updates.ironside.dev/latest.json";
    let artifact_url = "https://updates.ironside.dev/app-1.1.0.app";
    let (_manifest, signed) = build_signed_release(
        &seed,
        "1.1.0",
        "macos-aarch64",
        artifact_url,
        None,
        "macos-app",
        b"v1.1.0-authentic",
    );

    // 1. Checksum mismatch removes staging directory completely.
    let mut updater = AppUpdater::new(
        AppUpdaterConfig {
            current_version: "1.0.0".to_string(),
            target_key: "macos-aarch64".to_string(),
            manifest_url: manifest_url.to_string(),
            public_key_ed25519: pk,
            install_path: install_path.clone(),
            staging_root: staging_root.clone(),
            state_dir: root.join("state1"),
            prefer_delta: false,
        },
        MemoryUpdateTransport::new()
            .with_manifest(manifest_url, signed.clone())
            .with_artifact(artifact_url, b"v1.1.0-CORRUPTED".to_vec()),
        MacOsUpdaterAdapter::direct_distribution(),
    );
    updater.check_for_updates().expect("check");
    assert!(matches!(
        updater.download_and_stage(),
        Err(UpdaterError::ChecksumMismatch { .. })
    ));
    assert!(
        fs::read_dir(&staging_root)
            .expect("staging")
            .next()
            .is_none()
    );

    // 2. Mid-download transport error also leaves zero staging residue.
    let mut interrupted = AppUpdater::new(
        AppUpdaterConfig {
            current_version: "1.0.0".to_string(),
            target_key: "macos-aarch64".to_string(),
            manifest_url: manifest_url.to_string(),
            public_key_ed25519: pk,
            install_path: install_path.clone(),
            staging_root: staging_root.clone(),
            state_dir: root.join("state2"),
            prefer_delta: false,
        },
        MemoryUpdateTransport::new()
            .with_manifest(manifest_url, signed)
            .with_artifact_error(artifact_url, "TLS connection reset"),
        MacOsUpdaterAdapter::direct_distribution(),
    );
    interrupted.check_for_updates().expect("check");
    assert!(matches!(
        interrupted.download_and_stage(),
        Err(UpdaterError::TransportFailed { .. })
    ));
    assert!(
        fs::read_dir(&staging_root)
            .expect("staging")
            .next()
            .is_none()
    );
    assert_eq!(fs::read(&install_path).expect("v1"), b"v1.0.0-healthy");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn atomic_swap_and_boot_health_or_crash_rollback_restore_previous_version() {
    let root = temp_workspace("rollback");
    let install_path = root.join("Ironside.exe");
    fs::write(&install_path, b"windows-v1.0.0-healthy").expect("write v1");

    let seed = [0x44u8; 32];
    let pk = ed25519_public_key_from_seed(&seed);
    let manifest_url = "https://updates.ironside.dev/latest.json";
    let artifact_url = "https://updates.ironside.dev/ironside-1.1.0.exe";
    let (_manifest, signed) = build_signed_release(
        &seed,
        "1.1.0",
        "windows-x86_64",
        artifact_url,
        None,
        "windows-velopack",
        b"windows-v1.1.0-crashy",
    );

    let mut updater = AppUpdater::new(
        AppUpdaterConfig {
            current_version: "1.0.0".to_string(),
            target_key: "windows-x86_64".to_string(),
            manifest_url: manifest_url.to_string(),
            public_key_ed25519: pk,
            install_path: install_path.clone(),
            staging_root: root.join("staging"),
            state_dir: root.join("state"),
            prefer_delta: false,
        },
        MemoryUpdateTransport::new()
            .with_manifest(manifest_url, signed)
            .with_artifact(artifact_url, b"windows-v1.1.0-crashy".to_vec()),
        WindowsUpdaterAdapter::new(),
    );

    updater.check_for_updates().expect("check");
    updater.download_and_stage().expect("stage");
    updater.apply_staged_update().expect("apply");
    assert!(backup_path_for(&install_path).exists());

    let recovery = updater
        .recover_or_rollback_on_boot(|_path| Err("gpu device init panic".to_string()))
        .expect("rollback");
    assert_eq!(
        recovery,
        BootRecoveryOutcome::RolledBack {
            failed_version: "1.1.0".to_string(),
            restored_version: "1.0.0".to_string(),
            reason: "gpu device init panic".to_string(),
        }
    );
    assert_eq!(
        fs::read(&install_path).expect("v1"),
        b"windows-v1.0.0-healthy"
    );
    assert!(!backup_path_for(&install_path).exists());

    // Directory bundle (.app) unconfirmed crash rollback on next launch.
    let bundle = root.join("Ironside.app");
    fs::create_dir_all(&bundle).expect("mkdir v1");
    fs::write(bundle.join("Info.plist"), b"v1").expect("v1 plist");
    let staged = root.join("staged-v2.app");
    fs::create_dir_all(&staged).expect("mkdir v2");
    fs::write(staged.join("Info.plist"), b"v2").expect("v2 plist");

    let journal = UpdateInstallJournal::new(root.join("bundle-state"));
    journal
        .commit_atomic_swap(&bundle, &staged, "1.0.0", "2.0.0")
        .expect("swap");
    journal.begin_boot_health_check().expect("begin");
    let crash_recovery = journal
        .recover_or_rollback_on_boot(|_| Ok(()))
        .expect("crash rollback");
    assert!(matches!(
        crash_recovery,
        BootRecoveryOutcome::RolledBack {
            ref failed_version,
            ref restored_version,
            ..
        } if failed_version == "2.0.0" && restored_version == "1.0.0"
    ));
    assert_eq!(fs::read(bundle.join("Info.plist")).expect("v1"), b"v1");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn linux_appimage_delta_readonly_deb_and_macos_sandbox_adapters() {
    let root = temp_workspace("adapters");
    let appimage = root.join("Ironside.AppImage");
    let mut old_bytes = vec![0xAAu8; 4096];
    old_bytes.extend_from_slice(&[0xBBu8; 4096]);
    fs::write(&appimage, &old_bytes).expect("write old");

    let mut new_bytes = vec![0xAAu8; 4096];
    new_bytes.extend_from_slice(&[0xCCu8; 4096]);
    let delta = encode_block_delta(&old_bytes, &new_bytes, 1024);
    assert!(delta.len() < new_bytes.len());
    assert_eq!(
        apply_block_delta(&old_bytes, &delta).expect("delta"),
        new_bytes
    );

    let seed = [0x55u8; 32];
    let pk = ed25519_public_key_from_seed(&seed);
    let manifest_url = "https://updates.ironside.dev/linux/latest.json";
    let full_url = "https://updates.ironside.dev/linux/Ironside-2.0.0.AppImage";
    let delta_url = "https://updates.ironside.dev/linux/Ironside-2.0.0.delta";
    let (_m, signed) = build_signed_release(
        &seed,
        "2.0.0",
        "linux-x86_64",
        full_url,
        Some(delta_url),
        "linux-appimage",
        &new_bytes,
    );

    let mut linux = AppUpdater::new(
        AppUpdaterConfig {
            current_version: "1.0.0".to_string(),
            target_key: "linux-x86_64".to_string(),
            manifest_url: manifest_url.to_string(),
            public_key_ed25519: pk,
            install_path: appimage.clone(),
            staging_root: root.join("staging"),
            state_dir: root.join("state"),
            prefer_delta: true,
        },
        MemoryUpdateTransport::new()
            .with_manifest(manifest_url, signed)
            .with_artifact(delta_url, delta),
        LinuxUpdaterAdapter::new(),
    );
    linux.check_for_updates().expect("check");
    assert!(linux.download_and_stage().expect("delta stage").used_delta);
    assert!(matches!(
        linux.apply_staged_update().expect("apply"),
        UpdateApplyOutcome::AppliedPendingRestart {
            used_delta: true,
            ..
        }
    ));
    assert_eq!(fs::read(&appimage).expect("updated"), new_bytes);
    assert_eq!(
        linux.confirm_boot_healthy().expect("confirm"),
        BootRecoveryOutcome::ConfirmedHealthy {
            version: "2.0.0".to_string()
        }
    );

    // Linux .deb system path returns ReadOnlyPackageNotice without modifying disk.
    let deb_url = "https://updates.ironside.dev/linux/ironside_2.1.0_amd64.deb";
    let (_dm, deb_signed) = build_signed_release(
        &seed,
        "2.1.0",
        "linux-x86_64",
        deb_url,
        None,
        "linux-deb",
        b"deb-bytes",
    );
    let mut deb = AppUpdater::new(
        AppUpdaterConfig {
            current_version: "2.0.0".to_string(),
            target_key: "linux-x86_64".to_string(),
            manifest_url: manifest_url.to_string(),
            public_key_ed25519: pk,
            install_path: Path::new("/usr/bin/ironside").to_path_buf(),
            staging_root: root.join("staging-deb"),
            state_dir: root.join("state-deb"),
            prefer_delta: false,
        },
        MemoryUpdateTransport::new()
            .with_manifest(manifest_url, deb_signed)
            .with_artifact(deb_url, b"deb-bytes".to_vec()),
        LinuxUpdaterAdapter::new(),
    );
    deb.check_for_updates().expect("check deb");
    deb.download_and_stage().expect("stage deb");
    assert!(matches!(
        deb.apply_staged_update().expect("apply deb"),
        UpdateApplyOutcome::ReadOnlyPackageNotice { .. }
    ));

    // macOS App Sandbox disables in-app self-update cleanly.
    let mut mas = AppUpdater::new(
        AppUpdaterConfig {
            current_version: "1.0.0".to_string(),
            target_key: "macos-aarch64".to_string(),
            manifest_url: manifest_url.to_string(),
            public_key_ed25519: pk,
            install_path: root.join("Sandboxed.app"),
            staging_root: root.join("staging-mas"),
            state_dir: root.join("state-mas"),
            prefer_delta: false,
        },
        MemoryUpdateTransport::new(),
        MacOsUpdaterAdapter::app_store_sandboxed(),
    );
    assert!(matches!(
        mas.check_for_updates().expect("mas check"),
        UpdateCheckOutcome::DisabledByPolicy { .. }
    ));

    let _ = fs::remove_dir_all(&root);
}
