//! Bitmap RGBA8 representation, thread-safe texture registry, and optional PNG/JPEG decoder.

#[cfg(feature = "bitmap")]
mod decode;

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::{Arc, Mutex};

use ironside_core::scene::ImageId;

use crate::media::MAX_EXTERNAL_MEDIA_IMAGE_ID;

#[cfg(feature = "bitmap")]
pub use decode::{decode_bitmap, decode_bitmap_with_options};

/// Bit 62 partitions `BitmapTextureRegistry` IDs from `MediaTextureRegistry` while keeping bit 63
/// free for `GpuRenderer`'s internal vector raster cache.
const BITMAP_NAMESPACE_BIT: u64 = 1u64 << 62;
const BITMAP_SEQ_MASK: u64 = BITMAP_NAMESPACE_BIT - 1;

/// Default maximum compressed input size (16 MiB).
pub const DEFAULT_MAX_BITMAP_BYTES: usize = 16 * 1024 * 1024;
/// Default maximum decoded pixel count (16 megapixels = 64 MiB RGBA8).
pub const DEFAULT_MAX_BITMAP_PIXELS: u64 = 16 * 1024 * 1024;
/// Default maximum single edge length in pixels.
pub const DEFAULT_MAX_BITMAP_DIMENSION: u32 = 8192;

/// Resource limits applied when decoding untrusted PNG/JPEG bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BitmapDecodeOptions {
    pub max_bytes: usize,
    pub max_pixels: u64,
    pub max_dimension: u32,
}

impl Default for BitmapDecodeOptions {
    fn default() -> Self {
        Self {
            max_bytes: DEFAULT_MAX_BITMAP_BYTES,
            max_pixels: DEFAULT_MAX_BITMAP_PIXELS,
            max_dimension: DEFAULT_MAX_BITMAP_DIMENSION,
        }
    }
}

/// Errors produced during bitmap validation, decoding, or texture registry mutation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BitmapError {
    InputTooLarge {
        len: usize,
        max_bytes: usize,
    },
    ImageTooLarge {
        width: u32,
        height: u32,
        max_dimension: u32,
        max_pixels: u64,
    },
    InvalidDimensions {
        width: u32,
        height: u32,
    },
    InvalidRgbaLength {
        expected: usize,
        actual: usize,
    },
    UnsupportedFormat(String),
    Decode(String),
    UnknownImage(ImageId),
}

impl fmt::Display for BitmapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge { len, max_bytes } => {
                write!(f, "bitmap input size {len} exceeds limit {max_bytes} bytes")
            }
            Self::ImageTooLarge {
                width,
                height,
                max_dimension,
                max_pixels,
            } => write!(
                f,
                "bitmap dimensions {width}x{height} exceed limits (max_dimension={max_dimension}, max_pixels={max_pixels})"
            ),
            Self::InvalidDimensions { width, height } => {
                write!(
                    f,
                    "bitmap dimensions must be non-zero, got {width}x{height}"
                )
            }
            Self::InvalidRgbaLength { expected, actual } => write!(
                f,
                "invalid RGBA8 buffer length: expected {expected} bytes, got {actual}"
            ),
            Self::UnsupportedFormat(fmt_name) => {
                write!(f, "unsupported bitmap format: {fmt_name}")
            }
            Self::Decode(msg) => write!(f, "bitmap decode error: {msg}"),
            Self::UnknownImage(id) => write!(f, "unknown bitmap image id {}", id.0),
        }
    }
}

impl std::error::Error for BitmapError {}

/// Tightly packed Straight RGBA8 bitmap image with O(1) cloning via shared pixel storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedBitmap {
    width: u32,
    height: u32,
    rgba: Arc<[u8]>,
}

impl DecodedBitmap {
    /// Validates dimensions and RGBA8 byte length (`width * height * 4`).
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, BitmapError> {
        if width == 0 || height == 0 {
            return Err(BitmapError::InvalidDimensions { width, height });
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or(BitmapError::InvalidDimensions { width, height })?;
        if rgba.len() != expected {
            return Err(BitmapError::InvalidRgbaLength {
                expected,
                actual: rgba.len(),
            });
        }
        Ok(Self {
            width,
            height,
            rgba: Arc::from(rgba),
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}

/// Incremental upload and removal set computed for a single renderer cursor.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BitmapSyncDelta {
    pub uploads: Vec<(ImageId, DecodedBitmap)>,
    pub removals: Vec<ImageId>,
}

impl BitmapSyncDelta {
    pub fn is_empty(&self) -> bool {
        self.uploads.is_empty() && self.removals.is_empty()
    }
}

/// Non-mutating sync plan allowing callers to advance [`BitmapSyncState`] per item only after GPU
/// upload/removal succeeds.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BitmapSyncPlan {
    pub uploads: Vec<(ImageId, u64, DecodedBitmap)>,
    pub removals: Vec<ImageId>,
    pub target_revision: u64,
}

impl BitmapSyncPlan {
    pub fn is_empty(&self) -> bool {
        self.uploads.is_empty() && self.removals.is_empty()
    }
}

/// Per-renderer synchronization cursor tracking which `(ImageId, revision)` pairs are resident.
#[derive(Debug, Default, Clone)]
pub struct BitmapSyncState {
    uploaded_revisions: HashMap<ImageId, u64>,
    last_revision: u64,
    initialized: bool,
}

impl BitmapSyncState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resets tracked revisions so the next sync re-uploads every live bitmap (e.g. after Surface
    /// recreation) while preserving known IDs so removed bitmaps are still evicted.
    pub fn invalidate(&mut self) {
        for rev in self.uploaded_revisions.values_mut() {
            *rev = 0;
        }
        self.initialized = false;
    }

    /// Marks that the consumer switched to a different [`BitmapTextureRegistry`]; previously
    /// uploaded IDs not in the new registry will be emitted in `removals`, and colliding IDs will
    /// be re-uploaded with the new registry's pixel data.
    pub fn mark_registry_switched(&mut self) {
        self.invalidate();
    }

    /// Records that `id` at `revision` was uploaded to the renderer.
    pub fn mark_uploaded(&mut self, id: ImageId, revision: u64) {
        self.uploaded_revisions.insert(id, revision);
    }

    /// Records that `id` was evicted from the renderer.
    pub fn mark_removed(&mut self, id: ImageId) {
        self.uploaded_revisions.remove(&id);
    }

    /// Records that all operations in a [`BitmapSyncPlan`] up to `target_revision` succeeded.
    pub fn mark_synced(&mut self, target_revision: u64) {
        self.last_revision = target_revision;
        self.initialized = true;
    }
}

#[derive(Debug, Clone)]
struct BitmapEntry {
    revision: u64,
    bitmap: DecodedBitmap,
}

#[derive(Debug, Default)]
struct RegistryInner {
    entries: BTreeMap<u64, BitmapEntry>,
    next_seq: u64,
    revision: u64,
}

/// Thread-safe registry storing decoded RGBA8 bitmaps keyed by external-namespace [`ImageId`].
///
/// Multiple windows or renderers may share one registry; each consumer maintains its own
/// [`BitmapSyncState`] cursor so every GPU surface receives uploads, replacements, and removals.
#[derive(Debug, Clone, Default)]
pub struct BitmapTextureRegistry {
    inner: Arc<Mutex<RegistryInner>>,
}

impl BitmapTextureRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a bitmap and allocates a unique external-namespace [`ImageId`].
    pub fn insert(&self, bitmap: DecodedBitmap) -> ImageId {
        let mut inner = self.inner.lock().expect("bitmap texture registry lock");
        let id = allocate_id(&mut inner);
        inner.revision = inner.revision.wrapping_add(1).max(1);
        let revision = inner.revision;
        inner.entries.insert(id.0, BitmapEntry { revision, bitmap });
        id
    }

    /// Replaces pixel data for an existing [`ImageId`], bumping its revision so renderers re-upload.
    pub fn replace(&self, id: ImageId, bitmap: DecodedBitmap) -> Result<(), BitmapError> {
        let mut inner = self.inner.lock().expect("bitmap texture registry lock");
        if !inner.entries.contains_key(&id.0) {
            return Err(BitmapError::UnknownImage(id));
        }
        inner.revision = inner.revision.wrapping_add(1).max(1);
        let revision = inner.revision;
        inner.entries.insert(id.0, BitmapEntry { revision, bitmap });
        Ok(())
    }

    /// Removes a bitmap from the registry; returns `true` if the ID was present.
    pub fn remove(&self, id: ImageId) -> bool {
        let mut inner = self.inner.lock().expect("bitmap texture registry lock");
        if inner.entries.remove(&id.0).is_some() {
            inner.revision = inner.revision.wrapping_add(1).max(1);
            true
        } else {
            false
        }
    }

    /// Looks up a registered bitmap by [`ImageId`].
    pub fn get(&self, id: ImageId) -> Option<DecodedBitmap> {
        let inner = self.inner.lock().expect("bitmap texture registry lock");
        inner.entries.get(&id.0).map(|entry| entry.bitmap.clone())
    }

    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .expect("bitmap texture registry lock")
            .entries
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns `true` when this registry has uploads or removals not yet applied to `state`.
    pub fn has_pending_sync(&self, state: &BitmapSyncState) -> bool {
        let inner = self.inner.lock().expect("bitmap texture registry lock");
        if !state.initialized {
            return !inner.entries.is_empty() || !state.uploaded_revisions.is_empty();
        }
        state.last_revision != inner.revision
    }

    /// Computes uploads and removals without mutating `state`; callers commit each item via
    /// [`BitmapSyncState::mark_uploaded`], [`BitmapSyncState::mark_removed`], and
    /// [`BitmapSyncState::mark_synced`] after GPU operations succeed.
    pub fn plan_sync(&self, state: &BitmapSyncState, reupload_all: bool) -> BitmapSyncPlan {
        let inner = self.inner.lock().expect("bitmap texture registry lock");
        if !reupload_all && state.initialized && state.last_revision == inner.revision {
            return BitmapSyncPlan {
                uploads: Vec::new(),
                removals: Vec::new(),
                target_revision: inner.revision,
            };
        }

        let mut plan = BitmapSyncPlan {
            uploads: Vec::new(),
            removals: Vec::new(),
            target_revision: inner.revision,
        };

        for (&raw_id, entry) in &inner.entries {
            let id = ImageId::new(raw_id);
            if reupload_all || state.uploaded_revisions.get(&id) != Some(&entry.revision) {
                plan.uploads
                    .push((id, entry.revision, entry.bitmap.clone()));
            }
        }

        let mut stale: Vec<ImageId> = state
            .uploaded_revisions
            .keys()
            .copied()
            .filter(|id| !inner.entries.contains_key(&id.0))
            .collect();
        stale.sort_by_key(|id| id.0);
        plan.removals = stale;
        plan
    }

    /// Computes uploads and removals and immediately advances `state`.
    ///
    /// Pass `reupload_all = true` after GPU surface recreation to re-emit all live bitmaps while
    /// still evicting removed entries.
    pub fn sync_delta(&self, state: &mut BitmapSyncState, reupload_all: bool) -> BitmapSyncDelta {
        let plan = self.plan_sync(state, reupload_all);
        let mut delta = BitmapSyncDelta::default();
        for (id, rev, bitmap) in plan.uploads {
            state.mark_uploaded(id, rev);
            delta.uploads.push((id, bitmap));
        }
        for id in plan.removals {
            state.mark_removed(id);
            delta.removals.push(id);
        }
        state.mark_synced(plan.target_revision);
        delta
    }
}

fn allocate_id(inner: &mut RegistryInner) -> ImageId {
    loop {
        let seq = inner.next_seq.wrapping_add(1) & BITMAP_SEQ_MASK;
        let seq = if seq == 0 { 1 } else { seq };
        inner.next_seq = seq;
        let raw = (BITMAP_NAMESPACE_BIT | seq) & MAX_EXTERNAL_MEDIA_IMAGE_ID;
        if !inner.entries.contains_key(&raw) {
            return ImageId::new(raw);
        }
    }
}
