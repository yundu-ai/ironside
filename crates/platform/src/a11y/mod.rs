//! Platform accessibility host abstraction, offline mock host, and optional AccessKit bridge
//! (`feature = "a11y-accesskit"`).
//!
//! Strictly adheres to the layer-4 boundary: depends only on `ironside-core`, optional `winit`
//! (`feature = "winit-host"`), and optional AccessKit crates (zero engine or kernel dependency).

#[cfg(feature = "a11y-accesskit")]
pub mod convert;
#[cfg(test)]
mod tests;
#[cfg(all(feature = "a11y-accesskit", feature = "winit-host"))]
pub mod winit_adapter;

use std::collections::VecDeque;

pub use ironside_core::a11y::{
    A11yActionKind, A11yActionPayload, A11yActionRequestDto, A11yNodeId, AccessibilityTree,
    AccessibilityTreeUpdate,
};

#[cfg(feature = "a11y-accesskit")]
pub use accesskit;
#[cfg(all(feature = "a11y-accesskit", feature = "winit-host"))]
pub use accesskit_winit;
#[cfg(feature = "a11y-accesskit")]
pub use convert::{
    from_accesskit_action, from_accesskit_node_id, map_role, to_accesskit_node,
    to_accesskit_node_id, to_accesskit_update,
};
#[cfg(all(feature = "a11y-accesskit", feature = "winit-host"))]
pub use winit_adapter::{AccessKitAdapterEvent, WinitAccessKitAdapter};

/// Platform-independent host interface for pushing incremental accessibility updates and
/// draining inbound assistive technology actions.
pub trait AccessibilityHost {
    /// Returns `true` when an assistive technology consumer is currently attached.
    fn is_active(&self) -> bool;

    /// Pushes a full or minimal incremental tree update to the platform bridge.
    fn push_update(&mut self, update: AccessibilityTreeUpdate);

    /// Drains all pending assistive action requests queued by the platform host.
    fn drain_actions(&mut self) -> Vec<A11yActionRequestDto>;
}

/// Deterministic offline [`AccessibilityHost`] for headless CI and end-to-end protocol regression.
#[derive(Debug, Default)]
pub struct MockAccessibilityHost {
    active: bool,
    pushed_updates: Vec<AccessibilityTreeUpdate>,
    queued_actions: VecDeque<A11yActionRequestDto>,
}

impl MockAccessibilityHost {
    /// Creates an active offline mock host ready to record updates and replay assistive actions.
    pub fn new() -> Self {
        Self {
            active: true,
            pushed_updates: Vec::new(),
            queued_actions: VecDeque::new(),
        }
    }

    /// Creates an initially inactive offline mock host.
    pub fn inactive() -> Self {
        Self {
            active: false,
            pushed_updates: Vec::new(),
            queued_actions: VecDeque::new(),
        }
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn enqueue_action(&mut self, request: A11yActionRequestDto) {
        self.queued_actions.push_back(request);
    }

    pub fn pushed_updates(&self) -> &[AccessibilityTreeUpdate] {
        &self.pushed_updates
    }

    pub fn last_update(&self) -> Option<&AccessibilityTreeUpdate> {
        self.pushed_updates.last()
    }

    pub fn clear_updates(&mut self) {
        self.pushed_updates.clear();
    }
}

impl AccessibilityHost for MockAccessibilityHost {
    fn is_active(&self) -> bool {
        self.active
    }

    fn push_update(&mut self, update: AccessibilityTreeUpdate) {
        if self.active {
            self.pushed_updates.push(update);
        }
    }

    fn drain_actions(&mut self) -> Vec<A11yActionRequestDto> {
        self.queued_actions.drain(..).collect()
    }
}
