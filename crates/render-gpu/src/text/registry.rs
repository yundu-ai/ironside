//! Shared thread-safe font registry synchronizing custom font bytes across text measurement
//! (`CosmicTextMeasurer`) and GPU glyph rasterization (`TextPipelineState`) (issue 35, ADR-0018 §4).

use std::sync::{Arc, Mutex, OnceLock};

use cosmic_text::FontSystem;

const BASE_FINGERPRINT: u64 = 0x434F_534D_4943_0001;

struct FontRegistryInner {
    chunks: Vec<Arc<Vec<u8>>>,
    generation: u64,
    fingerprint: u64,
}

/// Thread-safe font registry shared between layout measurers and GPU renderers.
///
/// Supports registering font bytes at any time — including asynchronously after host startup in
/// browser/wasm environments where system fonts are unavailable.
#[derive(Clone)]
pub struct SharedFontRegistry {
    inner: Arc<Mutex<FontRegistryInner>>,
}

impl SharedFontRegistry {
    /// Returns the process-wide default shared font registry.
    pub fn global() -> Self {
        static GLOBAL: OnceLock<SharedFontRegistry> = OnceLock::new();
        GLOBAL.get_or_init(Self::new).clone()
    }

    /// Creates an isolated font registry (useful for tests or per-window font sets).
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(FontRegistryInner {
                chunks: Vec::new(),
                generation: 0,
                fingerprint: BASE_FINGERPRINT,
            })),
        }
    }

    /// Registers TTF/OTF/TTC font bytes into this registry and returns the new generation counter.
    pub fn register_font_bytes(&self, bytes: impl Into<Vec<u8>>) -> u64 {
        let data = Arc::new(bytes.into());
        let len = data.len() as u64;
        let Ok(mut guard) = self.inner.lock() else {
            return 0;
        };
        guard.chunks.push(data);
        guard.generation = guard.generation.wrapping_add(1);
        guard.fingerprint = guard
            .fingerprint
            .wrapping_mul(31)
            .wrapping_add(len)
            .wrapping_add(guard.generation);
        guard.generation
    }

    pub fn generation(&self) -> u64 {
        self.inner.lock().map(|g| g.generation).unwrap_or(0)
    }

    pub fn fingerprint(&self) -> u64 {
        self.inner
            .lock()
            .map(|g| g.fingerprint)
            .unwrap_or(BASE_FINGERPRINT)
    }

    /// Synchronizes any newly registered font bytes since `synced_chunks` into `font_system`.
    /// Returns `true` when at least one new font chunk was loaded.
    pub(crate) fn sync_into(
        &self,
        font_system: &mut FontSystem,
        synced_chunks: &mut usize,
    ) -> bool {
        let pending: Vec<Arc<Vec<u8>>> = match self.inner.lock() {
            Ok(guard) if guard.chunks.len() > *synced_chunks => {
                guard.chunks[*synced_chunks..].to_vec()
            }
            _ => return false,
        };
        let count = pending.len();
        for chunk in pending {
            font_system.db_mut().load_font_data((*chunk).clone());
        }
        *synced_chunks += count;
        count > 0
    }
}

impl Default for SharedFontRegistry {
    fn default() -> Self {
        Self::global()
    }
}
