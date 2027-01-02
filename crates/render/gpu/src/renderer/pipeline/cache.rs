//! Persistent versioned GPU pipeline cache session and six-platform standard cache directory
//! resolution (ADR-0029).

use std::path::{Path, PathBuf};

use super::super::cache_codec::{
    ENVELOPE_VERSION, EnvelopeReadResult, atomic_write_file, decode_envelope, encode_envelope,
    fnv1a_64, purge_stale_slot_files, sanitize_slug,
};

pub(crate) use super::super::cache_codec::combined_wgsl_hash;

/// Platform-neutral versioned key uniquely identifying a compiled GPU pipeline set.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PipelineCacheKey {
    pub vendor: u32,
    pub device: u32,
    pub driver_hash: u64,
    pub format_name: String,
    pub msaa_samples: u32,
    pub wgsl_hash: u64,
    pub crate_version: String,
}

impl PipelineCacheKey {
    pub(crate) fn from_adapter_info(
        info: &wgpu::AdapterInfo,
        format: wgpu::TextureFormat,
        msaa_samples: u32,
        wgsl_hash: u64,
        driver_override: Option<&str>,
    ) -> Self {
        let driver_fingerprint = match driver_override {
            Some(custom) => custom.to_string(),
            None => format!(
                "{:?}:{}:{}:{}",
                info.backend, info.name, info.driver, info.driver_info
            ),
        };
        Self {
            vendor: info.vendor,
            device: info.device,
            driver_hash: fnv1a_64(driver_fingerprint.as_bytes()),
            format_name: format!("{format:?}"),
            msaa_samples,
            wgsl_hash,
            crate_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    /// Computes a deterministic 64-bit hash covering every field of this key.
    pub fn fingerprint_hash(&self) -> u64 {
        let mut buf = Vec::with_capacity(64);
        buf.extend_from_slice(&self.vendor.to_le_bytes());
        buf.extend_from_slice(&self.device.to_le_bytes());
        buf.extend_from_slice(&self.driver_hash.to_le_bytes());
        buf.extend_from_slice(self.format_name.as_bytes());
        buf.push(0);
        buf.extend_from_slice(&self.msaa_samples.to_le_bytes());
        buf.extend_from_slice(&self.wgsl_hash.to_le_bytes());
        buf.extend_from_slice(self.crate_version.as_bytes());
        fnv1a_64(&buf)
    }

    /// Filename prefix shared by all versions targeting the same adapter, format, and MSAA level.
    pub fn slot_prefix(&self) -> String {
        format!(
            "ironside-gpu-cache-{:04x}-{:04x}-{}-msaa{}-",
            self.vendor,
            self.device,
            sanitize_slug(&self.format_name),
            self.msaa_samples
        )
    }

    /// Generates a deterministic, filesystem-safe cache filename for this key.
    pub fn cache_file_name(&self) -> String {
        format!("{}{:016x}.bin", self.slot_prefix(), self.fingerprint_hash())
    }
}

/// Configuration controlling persistent GPU pipeline caching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineCacheConfig {
    /// Master switch for disk pipeline caching (enabled by default).
    pub enabled: bool,
    /// Optional explicit directory override (uses OS standard cache dir when `None`).
    pub cache_dir: Option<PathBuf>,
    /// When `true`, skips file-level fallback envelopes on adapters lacking
    /// `Features::PIPELINE_CACHE` and reports [`PipelineCacheStatus::UnsupportedAdapter`].
    pub require_hardware_cache: bool,
    /// Optional WGSL hash override (useful for deterministic invalidation testing).
    pub wgsl_override_hash: Option<u64>,
    /// Optional driver version string override (useful for driver-upgrade testing).
    pub driver_override: Option<String>,
}

impl Default for PipelineCacheConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            cache_dir: None,
            require_hardware_cache: false,
            wgsl_override_hash: None,
            driver_override: None,
        }
    }
}

impl PipelineCacheConfig {
    /// Returns a configuration with disk pipeline caching disabled.
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            ..Self::default()
        }
    }

    /// Returns an enabled configuration storing cache files under `dir`.
    pub fn with_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            enabled: true,
            cache_dir: Some(dir.into()),
            ..Self::default()
        }
    }
}

/// Lifecycle outcome recorded when initializing the persistent GPU pipeline cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineCacheStatus {
    /// No prior cache existed for this key; freshly compiled and persisted.
    ColdCreated,
    /// Matching intact cache file was loaded cleanly on startup.
    WarmLoaded,
    /// Existing cache file was truncated, corrupted, or failed checksum; safely rebuilt.
    RecoveredCorrupt,
    /// Prior cache belonged to an older envelope version, driver, or WGSL shader; rebuilt.
    InvalidatedVersion,
    /// Caching disabled, no cache directory available, or adapter lacks required hardware cache.
    UnsupportedAdapter,
}

/// Observability metrics describing the outcome of pipeline cache initialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineCacheMetrics {
    pub status: PipelineCacheStatus,
    pub hardware_cache_supported: bool,
    pub cache_path: Option<PathBuf>,
    pub key: PipelineCacheKey,
    pub loaded_bytes: usize,
    pub persisted_bytes: usize,
    pub persisted_write: bool,
}

/// Resolves the standard per-platform cache directory across all six native targets.
pub fn default_pipeline_cache_dir() -> Option<PathBuf> {
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Caches")
                .join("ironside")
                .join("gpu-pipeline-cache")
        })
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("TEMP"))
            .map(|base| {
                PathBuf::from(base)
                    .join("ironside")
                    .join("gpu-pipeline-cache")
            })
    }
    #[cfg(any(target_os = "android", target_env = "ohos"))]
    {
        std::env::var_os("XDG_CACHE_HOME")
            .or_else(|| std::env::var_os("TMPDIR"))
            .map(|base| {
                PathBuf::from(base)
                    .join("ironside")
                    .join("gpu-pipeline-cache")
            })
    }
    #[cfg(all(
        unix,
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "android",
            target_env = "ohos"
        ))
    ))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
            return Some(
                PathBuf::from(xdg)
                    .join("ironside")
                    .join("gpu-pipeline-cache"),
            );
        }
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join(".cache")
                .join("ironside")
                .join("gpu-pipeline-cache")
        })
    }
}

pub(crate) struct PipelineCacheSession {
    key: PipelineCacheKey,
    hardware_supported: bool,
    cache_path: Option<PathBuf>,
    status: PipelineCacheStatus,
    loaded_payload: Option<Vec<u8>>,
    loaded_bytes: usize,
    wgpu_cache: Option<wgpu::PipelineCache>,
    can_persist: bool,
}

impl PipelineCacheSession {
    pub(crate) fn open(
        device: &wgpu::Device,
        hardware_supported: bool,
        key: PipelineCacheKey,
        config: &PipelineCacheConfig,
    ) -> Self {
        let resolved_dir = if config.enabled {
            config.cache_dir.clone().or_else(default_pipeline_cache_dir)
        } else {
            None
        };

        if !config.enabled
            || resolved_dir.is_none()
            || (config.require_hardware_cache && !hardware_supported)
        {
            return Self {
                key,
                hardware_supported,
                cache_path: None,
                status: PipelineCacheStatus::UnsupportedAdapter,
                loaded_payload: None,
                loaded_bytes: 0,
                wgpu_cache: None,
                can_persist: false,
            };
        }

        let cache_dir = resolved_dir.expect("checked Some above");
        let cache_path = cache_dir.join(key.cache_file_name());
        let expected_hash = key.fingerprint_hash();
        let (status, loaded_payload, loaded_is_hw, loaded_bytes) =
            read_and_validate_cache(&cache_dir, &cache_path, &key, expected_hash);

        let initial_hw_data = if hardware_supported && loaded_is_hw {
            loaded_payload.as_deref()
        } else {
            None
        };

        let wgpu_cache = if hardware_supported {
            // SAFETY: `initial_hw_data` is only `Some` when decoded from a CRC32-verified
            // hardware blob matching this exact adapter/driver/format/WGSL key, and `fallback`
            // is unconditionally `true` so drivers safely discard incompatible data.
            #[allow(unsafe_code)]
            let cache = unsafe {
                device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
                    label: Some("ironside-gpu-pipeline-cache"),
                    data: initial_hw_data,
                    fallback: true,
                })
            };
            Some(cache)
        } else {
            None
        };

        Self {
            key,
            hardware_supported,
            cache_path: Some(cache_path),
            status,
            loaded_payload,
            loaded_bytes,
            wgpu_cache,
            can_persist: true,
        }
    }

    pub(crate) fn wgpu_cache(&self) -> Option<&wgpu::PipelineCache> {
        self.wgpu_cache.as_ref()
    }

    pub(crate) fn persist_snapshot(&mut self) -> PipelineCacheMetrics {
        if !self.can_persist {
            return PipelineCacheMetrics {
                status: self.status,
                hardware_cache_supported: self.hardware_supported,
                cache_path: self.cache_path.clone(),
                key: self.key.clone(),
                loaded_bytes: self.loaded_bytes,
                persisted_bytes: 0,
                persisted_write: false,
            };
        }

        let (is_hw_blob, payload) = match self.wgpu_cache.as_ref().and_then(|c| c.get_data()) {
            Some(hw_data) if !hw_data.is_empty() => (true, hw_data),
            _ => (false, build_metadata_fallback_payload(&self.key)),
        };

        let unchanged = self.status == PipelineCacheStatus::WarmLoaded
            && self.loaded_payload.as_deref() == Some(payload.as_slice());

        let mut persisted_bytes = 0usize;
        let mut persisted_write = false;

        if !unchanged && let Some(path) = self.cache_path.as_ref() {
            let encoded = encode_envelope(
                ENVELOPE_VERSION,
                self.key.fingerprint_hash(),
                is_hw_blob,
                &payload,
            );
            if atomic_write_file(path, &encoded).is_ok() {
                persisted_bytes = encoded.len();
                persisted_write = true;
                self.loaded_payload = Some(payload);
            }
        }

        PipelineCacheMetrics {
            status: self.status,
            hardware_cache_supported: self.hardware_supported,
            cache_path: self.cache_path.clone(),
            key: self.key.clone(),
            loaded_bytes: self.loaded_bytes,
            persisted_bytes,
            persisted_write,
        }
    }
}

fn read_and_validate_cache(
    cache_dir: &Path,
    cache_path: &Path,
    key: &PipelineCacheKey,
    expected_hash: u64,
) -> (PipelineCacheStatus, Option<Vec<u8>>, bool, usize) {
    match std::fs::read(cache_path) {
        Ok(bytes) => match decode_envelope(&bytes, expected_hash) {
            EnvelopeReadResult::Valid {
                is_hardware_blob,
                payload,
            } => (
                PipelineCacheStatus::WarmLoaded,
                Some(payload),
                is_hardware_blob,
                bytes.len(),
            ),
            EnvelopeReadResult::VersionMismatch => {
                (PipelineCacheStatus::InvalidatedVersion, None, false, 0)
            }
            EnvelopeReadResult::Corrupt => (PipelineCacheStatus::RecoveredCorrupt, None, false, 0),
        },
        Err(_) => {
            let purged = purge_stale_slot_files(cache_dir, &key.slot_prefix(), cache_path);
            let status = if purged > 0 {
                PipelineCacheStatus::InvalidatedVersion
            } else {
                PipelineCacheStatus::ColdCreated
            };
            (status, None, false, 0)
        }
    }
}

fn build_metadata_fallback_payload(key: &PipelineCacheKey) -> Vec<u8> {
    let mut out = Vec::with_capacity(48);
    out.extend_from_slice(&key.fingerprint_hash().to_le_bytes());
    out.extend_from_slice(&key.wgsl_hash.to_le_bytes());
    out.extend_from_slice(&key.driver_hash.to_le_bytes());
    out.extend_from_slice(&key.msaa_samples.to_le_bytes());
    out.extend_from_slice(key.format_name.as_bytes());
    out
}
