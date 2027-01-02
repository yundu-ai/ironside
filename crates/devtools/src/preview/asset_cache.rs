//! Asset deduplication registry (host) and bounded LRU cache (client) for
//! `ImageId` bitmaps and `VectorGraphicData` content hashes (ADR-0042).

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use ironside_core::scene::{DrawCall, ImageId, RenderScene};
use ironside_core::semantic::VectorGraphicData;
use serde::{Deserialize, Serialize};

/// Content-addressed key for assets transferred on demand during live preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "asset_kind", rename_all = "snake_case")]
pub enum PreviewAssetKey {
    Image { id: u64, content_hash: u64 },
    VectorGraphic { content_hash: u64 },
}

/// Asset payload delivered in response to `PreviewClientMsg::RequestAsset`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "payload_kind", rename_all = "snake_case")]
pub enum AssetPayload {
    ImageRgba {
        width: u32,
        height: u32,
        rgba_base64: String,
    },
    VectorGraphic {
        data: VectorGraphicData,
    },
}

/// Computes a deterministic 64-bit FNV-1a hash for asset content deduplication.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Host-side registry storing static bitmap and vector graphic assets keyed by content hash.
#[derive(Debug, Default)]
pub struct PreviewAssetRegistry {
    image_hashes: HashMap<u64, u64>,
    payloads: HashMap<PreviewAssetKey, AssetPayload>,
}

impl PreviewAssetRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers raw RGBA image bytes under an `ImageId` and returns its deduplicated key.
    pub fn register_image(
        &mut self,
        id: ImageId,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> PreviewAssetKey {
        let hash = fnv1a_64(rgba);
        let key = PreviewAssetKey::Image {
            id: id.0,
            content_hash: hash,
        };
        self.image_hashes.insert(id.0, hash);
        self.payloads
            .entry(key)
            .or_insert_with(|| AssetPayload::ImageRgba {
                width,
                height,
                rgba_base64: crate::inspector::encode_base64(rgba),
            });
        key
    }

    /// Registers a `VectorGraphicData` by content hash and returns its deduplicated key.
    pub fn register_vector_graphic(&mut self, data: &VectorGraphicData) -> PreviewAssetKey {
        let encoded = serde_json::to_vec(data).unwrap_or_default();
        let hash = fnv1a_64(&encoded);
        let key = PreviewAssetKey::VectorGraphic { content_hash: hash };
        self.payloads
            .entry(key)
            .or_insert_with(|| AssetPayload::VectorGraphic { data: data.clone() });
        key
    }

    /// Scans a `RenderScene`, registers any inline `VectorGraphic` entries, strips inline
    /// vector primitives from the wire scene, and returns `(stripped_scene, required_assets, vector_refs)`.
    pub fn strip_scene_assets(
        &mut self,
        scene: &RenderScene,
    ) -> (RenderScene, Vec<PreviewAssetKey>, Vec<(usize, u64)>) {
        let mut stripped = scene.clone();
        let mut keys = Vec::new();
        let mut vector_refs = Vec::new();
        let placeholder = Arc::new(VectorGraphicData {
            title: String::new(),
            description: None,
            view_box: [0.0, 0.0, 0.0, 0.0],
            primitives: Vec::new(),
        });

        for (idx, call) in stripped.draw_calls.iter_mut().enumerate() {
            match call {
                DrawCall::Image { image_id, .. } => {
                    if let Some(&hash) = self.image_hashes.get(&image_id.0) {
                        let key = PreviewAssetKey::Image {
                            id: image_id.0,
                            content_hash: hash,
                        };
                        if !keys.contains(&key) {
                            keys.push(key);
                        }
                    }
                }
                DrawCall::VectorGraphic { data, .. } => {
                    let key = self.register_vector_graphic(data.as_ref());
                    if let PreviewAssetKey::VectorGraphic { content_hash } = key {
                        vector_refs.push((idx, content_hash));
                    }
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                    *data = Arc::clone(&placeholder);
                }
                _ => {}
            }
        }
        (stripped, keys, vector_refs)
    }

    /// Scans a `RenderScene`, registers any inline `VectorGraphic` entries, and returns the
    /// deduplicated list of asset keys referenced by this frame.
    pub fn collect_scene_assets(&mut self, scene: &RenderScene) -> Vec<PreviewAssetKey> {
        self.strip_scene_assets(scene).1
    }

    /// Looks up a previously registered asset payload for on-demand serving.
    pub fn get(&self, key: &PreviewAssetKey) -> Option<&AssetPayload> {
        self.payloads.get(key)
    }

    pub fn len(&self) -> usize {
        self.payloads.len()
    }

    pub fn is_empty(&self) -> bool {
        self.payloads.is_empty()
    }
}

/// Client-side bounded LRU cache avoiding repeated network fetches for static assets.
#[derive(Debug)]
pub struct PreviewAssetLru {
    capacity: usize,
    entries: HashMap<PreviewAssetKey, AssetPayload>,
    order: VecDeque<PreviewAssetKey>,
}

impl PreviewAssetLru {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn contains(&self, key: &PreviewAssetKey) -> bool {
        self.entries.contains_key(key)
    }

    pub fn get(&mut self, key: &PreviewAssetKey) -> Option<&AssetPayload> {
        if self.entries.contains_key(key) {
            self.touch(*key);
        }
        self.entries.get(key)
    }

    pub fn insert(&mut self, key: PreviewAssetKey, payload: AssetPayload) {
        if let Some(existing) = self.entries.get_mut(&key) {
            *existing = payload;
            self.touch(key);
            return;
        }
        if self.entries.len() >= self.capacity
            && let Some(evicted) = self.order.pop_front()
        {
            self.entries.remove(&evicted);
        }
        self.order.push_back(key);
        self.entries.insert(key, payload);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Hydrates stripped `DrawCall::VectorGraphic` entries in `scene` from cached payloads.
    /// Returns `true` when all referenced vectors were found and restored.
    pub fn hydrate_scene_vectors(
        &mut self,
        scene: &mut RenderScene,
        vector_refs: &[(usize, u64)],
    ) -> bool {
        let mut all_hydrated = true;
        for &(idx, content_hash) in vector_refs {
            let key = PreviewAssetKey::VectorGraphic { content_hash };
            if let Some(AssetPayload::VectorGraphic { data }) = self.get(&key) {
                if let Some(DrawCall::VectorGraphic {
                    data: slot_data, ..
                }) = scene.draw_calls.get_mut(idx)
                {
                    *slot_data = Arc::new(data.clone());
                }
            } else {
                all_hydrated = false;
            }
        }
        all_hydrated
    }

    fn touch(&mut self, key: PreviewAssetKey) {
        if let Some(pos) = self.order.iter().position(|k| k == &key) {
            self.order.remove(pos);
        }
        self.order.push_back(key);
    }
}
