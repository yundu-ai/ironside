//! On-demand lazy asset handles, LRU memory-budgeted cache, and read-only on-demand asset pack
//! providers (ADR-0043 §3.2).

pub mod cache;
pub mod pack;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex};

use ironside_core::scene::ImageId;
use ironside_core::semantic::{VectorGraphicData, VectorPrimitive};

use crate::bitmap::DecodedBitmap;

pub use cache::LazyAssetManager;
pub use pack::{
    AssetPackDescriptor, AssetPackError, AssetPackStatus, MemoryAssetPackProvider,
    OnDemandAssetPackProvider,
};

/// Default LRU resident memory budget for decoded lazy assets (64 MiB).
pub const DEFAULT_MAX_RESIDENT_ASSET_BYTES: usize = 64 * 1024 * 1024;

/// Opaque handle identifying a lazily registered asset inside [`LazyAssetManager`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LazyAssetId(pub u64);

impl LazyAssetId {
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl fmt::Display for LazyAssetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "asset#{}", self.0)
    }
}

/// Logical category of a lazily loaded asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssetKind {
    BitmapRgba,
    VectorGraphic,
    FontBytes,
}

/// Lightweight cold-start metadata registered without decoding or allocating asset payloads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetSpec {
    pub kind: AssetKind,
    pub uri: String,
    pub estimated_bytes: usize,
    pub linked_image_id: Option<ImageId>,
}

impl AssetSpec {
    pub fn new(kind: AssetKind, uri: impl Into<String>) -> Self {
        Self {
            kind,
            uri: uri.into(),
            estimated_bytes: 0,
            linked_image_id: None,
        }
    }

    pub fn with_estimated_bytes(mut self, bytes: usize) -> Self {
        self.estimated_bytes = bytes;
        self
    }

    pub fn with_image_id(mut self, image_id: ImageId) -> Self {
        self.linked_image_id = Some(image_id);
        self
    }
}

/// Decoded payload held in resident memory once a lazy asset becomes visible.
#[derive(Debug, Clone, PartialEq)]
pub enum AssetPayload {
    BitmapRgba(DecodedBitmap),
    VectorGraphic(Arc<VectorGraphicData>),
    FontBytes(Arc<[u8]>),
}

impl AssetPayload {
    pub fn kind(&self) -> AssetKind {
        match self {
            Self::BitmapRgba(_) => AssetKind::BitmapRgba,
            Self::VectorGraphic(_) => AssetKind::VectorGraphic,
            Self::FontBytes(_) => AssetKind::FontBytes,
        }
    }

    /// Returns the estimated resident heap footprint of the decoded payload in bytes.
    pub fn byte_size(&self) -> usize {
        match self {
            Self::BitmapRgba(bitmap) => bitmap.rgba().len(),
            Self::VectorGraphic(graphic) => estimate_vector_graphic_bytes(graphic),
            Self::FontBytes(bytes) => bytes.len(),
        }
    }
}

/// Lifecycle state of a registered lazy asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetState {
    Unloaded,
    Loading,
    Resident {
        byte_size: usize,
        last_used_frame: u64,
    },
    Evicted,
    Failed(String),
}

/// Memory budget configuration governing LRU eviction and OS memory-warning reclamation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AssetBudgetConfig {
    /// Maximum total decoded resident bytes before LRU evicts non-visible assets (default 64 MiB).
    pub max_resident_bytes: usize,
    /// Target fraction of `max_resident_bytes` retained for non-visible assets when
    /// [`LazyAssetManager::on_memory_warning`] fires.
    ///
    /// Defaults to `0.0`, which immediately evicts **all** non-visible resident assets on a memory
    /// warning while protecting currently visible assets.
    pub evict_to_ratio_on_warning: f32,
}

impl Default for AssetBudgetConfig {
    fn default() -> Self {
        Self {
            max_resident_bytes: DEFAULT_MAX_RESIDENT_ASSET_BYTES,
            evict_to_ratio_on_warning: 0.0,
        }
    }
}

impl AssetBudgetConfig {
    pub fn with_max_resident_bytes(mut self, bytes: usize) -> Self {
        self.max_resident_bytes = bytes;
        self
    }

    pub fn with_evict_to_ratio_on_warning(mut self, ratio: f32) -> Self {
        self.evict_to_ratio_on_warning = ratio.clamp(0.0, 1.0);
        self
    }
}

/// On-demand decoder closure invoked only when an asset enters the viewport or active route.
pub type AssetLoader = Arc<dyn Fn() -> Result<AssetPayload, String> + Send + Sync>;

/// Host wakeup callback invoked when a background async asset load finishes.
pub type AssetWakeCallback = Arc<dyn Fn() + Send + Sync>;

/// Summary of assets evicted by LRU enforcement or [`LazyAssetManager::on_memory_warning`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct EvictionReport {
    pub evicted_ids: Vec<LazyAssetId>,
    pub evicted_image_ids: Vec<ImageId>,
    pub freed_bytes: usize,
}

impl EvictionReport {
    pub fn is_empty(&self) -> bool {
        self.evicted_ids.is_empty()
    }
}

/// Summary returned by [`LazyAssetManager::poll_completed`] when background loads commit on the UI
/// thread.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PollCompletedReport {
    pub loaded: Vec<LazyAssetId>,
    pub failed: Vec<(LazyAssetId, String)>,
    pub eviction: EvictionReport,
}

impl PollCompletedReport {
    pub fn is_empty(&self) -> bool {
        self.loaded.is_empty() && self.failed.is_empty() && self.eviction.is_empty()
    }
}

/// Observability counters describing the current [`LazyAssetManager`] residency and budget state.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AssetCacheMetrics {
    pub registered_count: usize,
    pub unloaded_count: usize,
    pub loading_count: usize,
    pub resident_count: usize,
    pub evicted_count: usize,
    pub failed_count: usize,
    pub resident_bytes: usize,
    pub max_resident_bytes: usize,
    pub total_loads: u64,
    pub total_evictions: u64,
}

pub(crate) struct CompletedLoad {
    pub(crate) id: LazyAssetId,
    pub(crate) generation: u64,
    pub(crate) frame_seq: u64,
    pub(crate) result: Result<AssetPayload, String>,
}

/// Self-contained `Send + 'static` background decode job produced by
/// [`LazyAssetManager::schedule_load_if_visible`].
///
/// Hosts execute [`AssetLoadJob::run`] on any worker thread, thread pool, or async runtime;
/// finished results enqueue thread-safely for UI-thread delivery via
/// [`LazyAssetManager::poll_completed`].
pub struct AssetLoadJob {
    pub(crate) id: LazyAssetId,
    pub(crate) generation: u64,
    pub(crate) frame_seq: u64,
    pub(crate) loader: AssetLoader,
    pub(crate) completed_queue: Arc<Mutex<VecDeque<CompletedLoad>>>,
    pub(crate) wakeup: Arc<Mutex<Option<AssetWakeCallback>>>,
}

impl AssetLoadJob {
    pub fn asset_id(&self) -> LazyAssetId {
        self.id
    }

    pub fn frame_seq(&self) -> u64 {
        self.frame_seq
    }

    /// Executes the asset decoder, pushes its result into the thread-safe completion queue, and
    /// invokes any installed host wakeup callback.
    pub fn run(self) {
        let result = (self.loader)();
        if let Ok(mut queue) = self.completed_queue.lock() {
            queue.push_back(CompletedLoad {
                id: self.id,
                generation: self.generation,
                frame_seq: self.frame_seq,
                result,
            });
        }
        let cb = self.wakeup.lock().ok().and_then(|g| g.clone());
        if let Some(wake) = cb {
            wake();
        }
    }
}

fn estimate_vector_graphic_bytes(data: &VectorGraphicData) -> usize {
    let base = std::mem::size_of::<VectorGraphicData>()
        + data.title.len()
        + data.description.as_ref().map_or(0, String::len);
    let primitives_bytes: usize = data
        .primitives
        .iter()
        .map(|primitive| {
            std::mem::size_of::<VectorPrimitive>()
                + match primitive {
                    VectorPrimitive::Path { d, label, .. } => {
                        d.len() + label.as_ref().map_or(0, String::len)
                    }
                    VectorPrimitive::Polyline { points, label, .. }
                    | VectorPrimitive::Polygon { points, label, .. } => {
                        points.len() * std::mem::size_of::<[f32; 2]>()
                            + label.as_ref().map_or(0, String::len)
                    }
                    VectorPrimitive::Text { content, .. } => content.len(),
                    _ => 0,
                }
        })
        .sum();
    base + primitives_bytes
}
