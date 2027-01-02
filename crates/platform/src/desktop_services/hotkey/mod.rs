//! Cross-platform global hotkey specifications, keycode mappers, and OS registration hooks.

pub mod keymap;
mod native;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use crate::Modifiers;

pub use keymap::{
    MACOS_CMD_KEY, MACOS_CONTROL_KEY, MACOS_OPTION_KEY, MACOS_SHIFT_KEY, WIN_MOD_ALT,
    WIN_MOD_CONTROL, WIN_MOD_NOREPEAT, WIN_MOD_SHIFT, WIN_MOD_WIN, X11_MOD_ALT, X11_MOD_CONTROL,
    X11_MOD_META, X11_MOD_SHIFT, map_macos_keycode, map_macos_modifiers, map_windows_modifiers,
    map_windows_virtual_key, map_x11_keysym, map_x11_modifiers,
};

/// Declarative specification for a system-wide global hotkey binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalHotkeySpec {
    pub id: u32,
    pub modifiers: Modifiers,
    pub key: String,
}

impl GlobalHotkeySpec {
    pub fn new(id: u32, modifiers: Modifiers, key: impl Into<String>) -> Self {
        Self {
            id,
            modifiers,
            key: key.into(),
        }
    }
}

/// Event emitted when a registered global hotkey is activated by the host OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobalHotkeyEvent {
    pub id: u32,
}

enum HotkeyBackend {
    Native(Box<native::NativeHotkeyBackend>),
    InMemory(Vec<u32>),
}

/// Cross-platform registry and OS hook coordinator for system-wide global hotkeys.
///
/// Automatically unregisters all live OS hotkeys when dropped.
pub struct GlobalHotkeyManager {
    specs: BTreeMap<u32, GlobalHotkeySpec>,
    backend: HotkeyBackend,
}

impl GlobalHotkeyManager {
    /// Creates a manager backed by the active host OS global hotkey API.
    pub fn new() -> Self {
        Self {
            specs: BTreeMap::new(),
            backend: HotkeyBackend::Native(Box::default()),
        }
    }

    /// Creates an in-memory registry-only manager for deterministic tests without grabbing live OS keys.
    pub fn in_memory() -> Self {
        Self {
            specs: BTreeMap::new(),
            backend: HotkeyBackend::InMemory(Vec::new()),
        }
    }

    /// Injects a synthetic trigger for an in-memory manager (returns `true` if `id` is registered).
    pub fn emit_synthetic(&mut self, id: u32) -> bool {
        if !self.specs.contains_key(&id) {
            return false;
        }
        if let HotkeyBackend::InMemory(queue) = &mut self.backend {
            queue.push(id);
            return true;
        }
        false
    }

    /// Non-blockingly polls OS or synthetic global hotkey activations triggered since the last call.
    pub fn poll_events(&mut self) -> Vec<GlobalHotkeyEvent> {
        let ids = match &mut self.backend {
            HotkeyBackend::Native(native) => native.poll_events(),
            HotkeyBackend::InMemory(queue) => std::mem::take(queue),
        };
        ids.into_iter()
            .filter(|id| self.specs.contains_key(id))
            .map(|id| GlobalHotkeyEvent { id })
            .collect()
    }

    /// Validates and registers a global hotkey specification.
    pub fn register(&mut self, spec: GlobalHotkeySpec) -> Result<(), String> {
        let normalized_key = keymap::normalize_key(&spec.key)?;
        // Validate across all desktop keymaps so invalid keys fail consistently on every target.
        let _ = map_windows_virtual_key(&normalized_key)?;
        let _ = map_macos_keycode(&normalized_key)?;
        let _ = map_x11_keysym(&normalized_key)?;

        if self.specs.contains_key(&spec.id) {
            return Err(format!("hotkey id {} is already registered", spec.id));
        }
        if self.specs.values().any(|existing| {
            existing.modifiers == spec.modifiers
                && existing.key.eq_ignore_ascii_case(&normalized_key)
        }) {
            return Err(format!(
                "hotkey binding for key `{normalized_key}` with the same modifiers is already registered"
            ));
        }

        let stored = GlobalHotkeySpec {
            id: spec.id,
            modifiers: spec.modifiers,
            key: normalized_key,
        };
        if let HotkeyBackend::Native(native) = &mut self.backend {
            native.register(&stored)?;
        }
        self.specs.insert(stored.id, stored);
        Ok(())
    }

    /// Unregisters a hotkey by ID, returning `Ok(true)` if it existed or `Ok(false)` otherwise.
    pub fn unregister(&mut self, id: u32) -> Result<bool, String> {
        if self.specs.remove(&id).is_none() {
            return Ok(false);
        }
        if let HotkeyBackend::Native(native) = &mut self.backend {
            native.unregister(id)?;
        }
        Ok(true)
    }

    /// Lists all registered hotkeys in deterministic ascending ID order.
    pub fn list(&self) -> Vec<GlobalHotkeySpec> {
        self.specs.values().cloned().collect()
    }

    pub fn get(&self, id: u32) -> Option<&GlobalHotkeySpec> {
        self.specs.get(&id)
    }

    pub fn len(&self) -> usize {
        self.specs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }

    /// Unregisters every registered hotkey and clears the registry.
    pub fn clear(&mut self) {
        let ids: Vec<u32> = self.specs.keys().copied().collect();
        self.specs.clear();
        if let HotkeyBackend::Native(native) = &mut self.backend {
            for id in ids {
                let _ = native.unregister(id);
            }
        }
    }
}

impl Default for GlobalHotkeyManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for GlobalHotkeyManager {
    fn drop(&mut self) {
        self.clear();
    }
}
