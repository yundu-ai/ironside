//! Standalone glitch-free reactive graph kernel for Ironside.
//!
//! **Stability Tier:** Tier 1 (1.0 stabilization priority — strict SemVer & >=1-minor deprecation window; see `docs/STABILITY.md`).

mod arena;
mod graph;
mod observer;
mod scope;
mod signal;
mod subscription;

#[cfg(test)]
mod tests;

pub use graph::{Effect, Memo, batch};
pub use observer::{untrack, with_observer};
pub use scope::{Scope, on_cleanup, unscoped};
pub use signal::{ReadSignal, Signal, WriteSignal, signal, split_signal};
pub use subscription::Subscription;
