//! Ironside core engine: reactive runtime, Taffy layout and hit testing, shared scene builder,
//! semantic surface projection, and memory renderer.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use ironside_core::types::WidgetId;

pub use ironside_kernel;
pub use serde_json;

pub mod layout;
pub mod media;
pub mod memory_renderer;
pub mod runtime;
pub mod semantic_surface;
#[cfg(feature = "svg")]
pub mod vector;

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
