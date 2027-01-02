//! Ironside core engine: reactive runtime, Taffy layout and hit testing, shared scene builder,
//! semantic surface projection, and memory renderer.
//!
//! **Stability Tier:** Tier 2 (0.x convergence toward 1.0 freeze — see `docs/STABILITY.md`).

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use ironside_core::types::WidgetId;

pub use ironside_kernel;
pub use serde_json;

pub mod assets;
pub mod bitmap;
pub mod dirty_diff;
pub mod layout;
pub mod media;
pub mod memory_renderer;
#[cfg(test)]
mod memory_renderer_tests;
pub mod runtime;
#[cfg(feature = "svg")]
pub mod vector;

pub use assets::{
    AssetBudgetConfig, AssetCacheMetrics, AssetKind, AssetLoadJob, AssetPackDescriptor,
    AssetPackError, AssetPackStatus, AssetPayload, AssetSpec, AssetState,
    DEFAULT_MAX_RESIDENT_ASSET_BYTES, EvictionReport, LazyAssetId, LazyAssetManager,
    MemoryAssetPackProvider, OnDemandAssetPackProvider, PollCompletedReport,
};
pub use dirty_diff::{DEFAULT_MAX_DIRTY_RECTS, DirtyRegions, diff_render_scenes};

#[derive(Default)]
pub(crate) struct WidgetIdHasher(u64);

impl Hasher for WidgetIdHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = self
                .0
                .wrapping_mul(0x517cc1b727220a95)
                .wrapping_add(u64::from(b));
        }
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = i.wrapping_mul(0x517cc1b727220a95);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }
}

pub(crate) type WidgetMap<V> = HashMap<WidgetId, V, BuildHasherDefault<WidgetIdHasher>>;
pub(crate) type WidgetSet = HashSet<WidgetId, BuildHasherDefault<WidgetIdHasher>>;
