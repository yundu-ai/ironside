//! End-to-end offline integration tests for desktop auto-updating and Agent Kernel governance.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ironside_core::agent::{
    ActionError, ActionLogOutcome, Actor, ApprovalDecision, ApprovalStatus,
};
use ironside_core::semantic::SemanticKey;
use ironside_kernel::AgentKernel;
use ironside_ui::todo_app::TodoKernelApp;
use ironside_ui::updater::{
    ACTION_UPDATE_APPLY, ACTION_UPDATE_BOOT_HEALTH, ACTION_UPDATE_CHECK, ACTION_UPDATE_DEFER,
    ACTION_UPDATE_DOWNLOAD, ACTION_UPDATE_ROLLBACK, ApplyDecision, GovernedAppUpdater,
    GovernedUpdaterError,
};
use ironside_updater::{
    AppUpdater, AppUpdaterConfig, BootRecoveryOutcome, InstallJournalStatus, LinuxUpdaterAdapter,
    MacOsUpdaterAdapter, MemoryUpdateTransport, PlatformUpdaterAdapter, SignedManifest,
    UpdateApplyOutcome, UpdateCheckOutcome, UpdateManifest, UpdateTargetArtifact, UpdaterError,
    WindowsUpdaterAdapter, backup_path_for, ed25519_public_key_from_seed, ed25519_sign,
    encode_block_delta, hex_encode, sha256_hex,
};

mod part_1;
mod part_2;

use std::collections::BTreeMap;

static E2E_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_dir(name: &str) -> PathBuf {
    let seq = E2E_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ironside-updater-e2e-{name}-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn signed_release(
    seed: &[u8; 32],
    version: &str,
    target_key: &str,
    artifact_url: &str,
    delta_url: Option<&str>,
    format: &str,
    payload: &[u8],
) -> (UpdateManifest, SignedManifest) {
    let mut targets = BTreeMap::new();
    targets.insert(
        target_key.to_string(),
        UpdateTargetArtifact {
            url: artifact_url.to_string(),
            delta_url: delta_url.map(str::to_string),
            sha256: sha256_hex(payload),
            signature_ed25519: hex_encode(&ed25519_sign(seed, payload)),
            format: format.to_string(),
        },
    );
    let manifest = UpdateManifest {
        version: version.to_string(),
        release_notes: format!("Ironside {version} desktop release"),
        published_at: "2026-12-25T12:00:00Z".to_string(),
        targets,
    };
    let signed = SignedManifest {
        manifest_json: manifest.to_json(),
        signature_ed25519: manifest.sign_manifest(seed),
    };
    (manifest, signed)
}

#[allow(clippy::too_many_arguments)]
fn make_governed<A: PlatformUpdaterAdapter>(
    root: &Path,
    tag: &str,
    current_version: &str,
    target_key: &str,
    manifest_url: &str,
    public_key: [u8; 32],
    install_path: PathBuf,
    prefer_delta: bool,
    transport: MemoryUpdateTransport,
    adapter: A,
) -> GovernedAppUpdater<MemoryUpdateTransport, A> {
    let cfg = AppUpdaterConfig {
        current_version: current_version.to_string(),
        target_key: target_key.to_string(),
        manifest_url: manifest_url.to_string(),
        public_key_ed25519: public_key,
        install_path,
        staging_root: root.join(format!("staging-{tag}")),
        state_dir: root.join(format!("state-{tag}")),
        prefer_delta,
    };
    GovernedAppUpdater::new(AppUpdater::new(cfg, transport, adapter)).expect("mount governed")
}
