//! Platform-native read-only on-demand asset pack seam (iOS On-Demand Resources / Android Play
//! Asset Delivery) and deterministic in-memory implementation (ADR-0043 §3.2).

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex};

/// Immutable metadata describing an on-demand read-only asset pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetPackDescriptor {
    pub name: String,
    pub tags: Vec<String>,
    pub total_bytes: u64,
    pub read_only: bool,
}

/// Download and availability state of a platform asset pack.
#[derive(Debug, Clone, PartialEq)]
pub enum AssetPackStatus {
    NotDownloaded,
    Downloading { progress: f32 },
    Available,
    Failed(String),
}

/// Errors produced when querying, downloading, reading, or releasing an asset pack.
#[derive(Debug, Clone, PartialEq)]
pub enum AssetPackError {
    PackNotFound(String),
    AssetNotFound {
        pack: String,
        path: String,
    },
    PackUnavailable {
        pack: String,
        status: AssetPackStatus,
    },
    Io(String),
}

impl fmt::Display for AssetPackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PackNotFound(pack) => write!(f, "asset pack `{pack}` not found"),
            Self::AssetNotFound { pack, path } => {
                write!(f, "asset `{path}` not found in pack `{pack}`")
            }
            Self::PackUnavailable { pack, status } => {
                write!(f, "asset pack `{pack}` is unavailable (status: {status:?})")
            }
            Self::Io(reason) => write!(f, "asset pack I/O error: {reason}"),
        }
    }
}

impl std::error::Error for AssetPackError {}

/// Platform abstraction for read-only on-demand asset packs (e.g. iOS On-Demand Resources,
/// Android Play Asset Delivery, or Live Preview asset fetchers).
pub trait OnDemandAssetPackProvider: Send + Sync {
    /// Human-readable provider identifier (e.g. `"ios-odr"`, `"android-pad"`, `"memory"`).
    fn provider_name(&self) -> &'static str;

    /// Lists all asset packs known to this provider.
    fn list_packs(&self) -> Vec<AssetPackDescriptor>;

    /// Returns the current availability status of `pack_name`.
    fn pack_status(&self, pack_name: &str) -> AssetPackStatus;

    /// Requests that the platform fetch and pin `pack_name` for read-only access.
    fn request_pack(&self, pack_name: &str) -> Result<AssetPackStatus, AssetPackError>;

    /// Reads immutable bytes for `asset_path` inside an already-available `pack_name`.
    fn read_asset_bytes(
        &self,
        pack_name: &str,
        asset_path: &str,
    ) -> Result<Arc<[u8]>, AssetPackError>;

    /// Releases the host's pin on `pack_name`, allowing the OS to purge cached pack storage.
    fn release_pack(&self, pack_name: &str) -> Result<(), AssetPackError>;
}

#[derive(Debug, Clone)]
struct MemoryPackEntry {
    descriptor: AssetPackDescriptor,
    status: AssetPackStatus,
    files: BTreeMap<String, Arc<[u8]>>,
    request_count: u64,
    read_count: u64,
    release_count: u64,
}

#[derive(Debug, Default)]
struct MemoryPackStore {
    packs: BTreeMap<String, MemoryPackEntry>,
}

/// Deterministic, thread-safe in-memory [`OnDemandAssetPackProvider`] for unit tests, desktop
/// bundles, and offline Live Preview harnesses.
#[derive(Debug, Clone, Default)]
pub struct MemoryAssetPackProvider {
    store: Arc<Mutex<MemoryPackStore>>,
}

impl MemoryAssetPackProvider {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a read-only pack with `files`. Set `initially_available = false` to simulate
    /// un-fetched iOS ODR / Android PAD packs that must be requested before reading.
    pub fn register_pack(
        &self,
        name: impl Into<String>,
        tags: Vec<String>,
        initially_available: bool,
        files: BTreeMap<String, Vec<u8>>,
    ) {
        let name = name.into();
        let total_bytes: u64 = files.values().map(|v| v.len() as u64).sum();
        let shared_files: BTreeMap<String, Arc<[u8]>> = files
            .into_iter()
            .map(|(k, v)| (k, Arc::from(v.into_boxed_slice())))
            .collect();
        let entry = MemoryPackEntry {
            descriptor: AssetPackDescriptor {
                name: name.clone(),
                tags,
                total_bytes,
                read_only: true,
            },
            status: if initially_available {
                AssetPackStatus::Available
            } else {
                AssetPackStatus::NotDownloaded
            },
            files: shared_files,
            request_count: 0,
            read_count: 0,
            release_count: 0,
        };
        let mut store = self.store.lock().expect("memory asset pack lock");
        store.packs.insert(name, entry);
    }

    /// Overrides the status of an existing pack (useful for testing `Downloading` or `Failed`).
    pub fn set_pack_status(
        &self,
        pack_name: &str,
        status: AssetPackStatus,
    ) -> Result<(), AssetPackError> {
        let mut store = self.store.lock().expect("memory asset pack lock");
        let entry = store
            .packs
            .get_mut(pack_name)
            .ok_or_else(|| AssetPackError::PackNotFound(pack_name.to_string()))?;
        entry.status = status;
        Ok(())
    }

    pub fn request_count(&self, pack_name: &str) -> u64 {
        self.store
            .lock()
            .expect("memory asset pack lock")
            .packs
            .get(pack_name)
            .map_or(0, |p| p.request_count)
    }

    pub fn read_count(&self, pack_name: &str) -> u64 {
        self.store
            .lock()
            .expect("memory asset pack lock")
            .packs
            .get(pack_name)
            .map_or(0, |p| p.read_count)
    }

    pub fn release_count(&self, pack_name: &str) -> u64 {
        self.store
            .lock()
            .expect("memory asset pack lock")
            .packs
            .get(pack_name)
            .map_or(0, |p| p.release_count)
    }
}

impl OnDemandAssetPackProvider for MemoryAssetPackProvider {
    fn provider_name(&self) -> &'static str {
        "memory"
    }

    fn list_packs(&self) -> Vec<AssetPackDescriptor> {
        self.store
            .lock()
            .expect("memory asset pack lock")
            .packs
            .values()
            .map(|entry| entry.descriptor.clone())
            .collect()
    }

    fn pack_status(&self, pack_name: &str) -> AssetPackStatus {
        self.store
            .lock()
            .expect("memory asset pack lock")
            .packs
            .get(pack_name)
            .map_or(AssetPackStatus::NotDownloaded, |p| p.status.clone())
    }

    fn request_pack(&self, pack_name: &str) -> Result<AssetPackStatus, AssetPackError> {
        let mut store = self.store.lock().expect("memory asset pack lock");
        let entry = store
            .packs
            .get_mut(pack_name)
            .ok_or_else(|| AssetPackError::PackNotFound(pack_name.to_string()))?;
        entry.request_count += 1;
        match &entry.status {
            AssetPackStatus::Available => Ok(AssetPackStatus::Available),
            AssetPackStatus::Downloading { progress } => Ok(AssetPackStatus::Downloading {
                progress: *progress,
            }),
            AssetPackStatus::NotDownloaded | AssetPackStatus::Failed(_) => {
                entry.status = AssetPackStatus::Available;
                Ok(AssetPackStatus::Available)
            }
        }
    }

    fn read_asset_bytes(
        &self,
        pack_name: &str,
        asset_path: &str,
    ) -> Result<Arc<[u8]>, AssetPackError> {
        let mut store = self.store.lock().expect("memory asset pack lock");
        let entry = store
            .packs
            .get_mut(pack_name)
            .ok_or_else(|| AssetPackError::PackNotFound(pack_name.to_string()))?;
        if entry.status != AssetPackStatus::Available {
            return Err(AssetPackError::PackUnavailable {
                pack: pack_name.to_string(),
                status: entry.status.clone(),
            });
        }
        let bytes =
            entry
                .files
                .get(asset_path)
                .cloned()
                .ok_or_else(|| AssetPackError::AssetNotFound {
                    pack: pack_name.to_string(),
                    path: asset_path.to_string(),
                })?;
        entry.read_count += 1;
        Ok(bytes)
    }

    fn release_pack(&self, pack_name: &str) -> Result<(), AssetPackError> {
        let mut store = self.store.lock().expect("memory asset pack lock");
        let entry = store
            .packs
            .get_mut(pack_name)
            .ok_or_else(|| AssetPackError::PackNotFound(pack_name.to_string()))?;
        entry.release_count += 1;
        entry.status = AssetPackStatus::NotDownloaded;
        Ok(())
    }
}

impl super::LazyAssetManager {
    /// Registers an asset backed by an [`OnDemandAssetPackProvider`].
    ///
    /// Neither pack download nor asset decoding runs until the handle becomes visible.
    pub fn register_from_pack<P: OnDemandAssetPackProvider + 'static>(
        &mut self,
        spec: super::AssetSpec,
        provider: Arc<P>,
        pack_name: impl Into<String>,
        asset_path: impl Into<String>,
        decoder: impl Fn(&[u8]) -> Result<super::AssetPayload, String> + Send + Sync + 'static,
    ) -> super::LazyAssetId {
        let pack_name = pack_name.into();
        let asset_path = asset_path.into();
        self.register(spec, move || {
            if provider.pack_status(&pack_name) != AssetPackStatus::Available {
                let status = provider
                    .request_pack(&pack_name)
                    .map_err(|err| err.to_string())?;
                if status != AssetPackStatus::Available {
                    return Err(format!(
                        "asset pack `{pack_name}` is not ready (status: {status:?})"
                    ));
                }
            }
            let bytes = provider
                .read_asset_bytes(&pack_name, &asset_path)
                .map_err(|err| err.to_string())?;
            decoder(&bytes)
        })
    }
}
