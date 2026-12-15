//! Ironside 核心引擎：响应式 Runtime、Taffy 布局与 Hit Test、共享 SceneBuilder、
//! 语义默认渲染映射面（`semantic_surface`）以及内存渲染器。

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use ironside_core::types::WidgetId;

pub mod layout;
pub mod memory_renderer;
pub mod runtime;
pub mod semantic_surface;

/// 针对密集单调 `WidgetId(u64)` 键的轻量零依赖快速哈希器（供 `layout` 与 `runtime` 共享）。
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
