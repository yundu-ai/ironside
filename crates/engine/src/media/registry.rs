use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use ironside_core::scene::ImageId;
use ironside_core::semantic::SemanticKey;

/// Upper bound for external/media `ImageId` values; bit 63 (`1u64 << 63`) is reserved for `GpuRenderer`'s vector raster cache.
pub const MAX_EXTERNAL_MEDIA_IMAGE_ID: u64 = (1u64 << 63) - 1;

#[derive(Debug, Default)]
struct RegistryInner {
    key_to_id: BTreeMap<SemanticKey, ImageId>,
    id_to_key: BTreeMap<u64, SemanticKey>,
    next_id: u64,
}

/// Thread-safe bidirectional registry mapping `SemanticKey` to stable external-namespace `ImageId` values (`1..=MAX_EXTERNAL_MEDIA_IMAGE_ID`).
#[derive(Debug, Clone, Default)]
pub struct MediaTextureRegistry {
    inner: Arc<Mutex<RegistryInner>>,
}

impl MediaTextureRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_or_allocate(&self, key: &SemanticKey) -> ImageId {
        let mut inner = self.inner.lock().expect("media texture registry lock");
        if let Some(&id) = inner.key_to_id.get(key) {
            return id;
        }
        let next = inner.next_id.wrapping_add(1).max(1) & MAX_EXTERNAL_MEDIA_IMAGE_ID;
        let id = ImageId::new(if next == 0 { 1 } else { next });
        inner.next_id = id.0;
        inner.key_to_id.insert(key.clone(), id);
        inner.id_to_key.insert(id.0, key.clone());
        id
    }

    pub fn lookup(&self, key: &SemanticKey) -> Option<ImageId> {
        let inner = self.inner.lock().expect("media texture registry lock");
        inner.key_to_id.get(key).copied()
    }

    pub fn key_for(&self, id: ImageId) -> Option<SemanticKey> {
        let inner = self.inner.lock().expect("media texture registry lock");
        inner.id_to_key.get(&id.0).cloned()
    }

    pub fn remove(&self, key: &SemanticKey) -> Option<ImageId> {
        let mut inner = self.inner.lock().expect("media texture registry lock");
        let id = inner.key_to_id.remove(key)?;
        inner.id_to_key.remove(&id.0);
        Some(id)
    }

    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .expect("media texture registry lock")
            .key_to_id
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns a snapshot of all mappings ordered by `SemanticKey`.
    pub fn entries(&self) -> Vec<(SemanticKey, ImageId)> {
        let inner = self.inner.lock().expect("media texture registry lock");
        inner
            .key_to_id
            .iter()
            .map(|(k, &v)| (k.clone(), v))
            .collect()
    }
}
