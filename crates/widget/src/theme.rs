//! Reactive runtime theme switching built on `Signal<ThemeState>` (ADR-006, issue 33).

use std::cell::RefCell;

pub use ironside_core::theme::{SystemColorScheme, ThemeMode, ThemeTokens};
use ironside_reactivity::Signal;

/// Reactive theme state combining user mode, host OS scheme, and optional custom token override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ThemeState {
    pub mode: ThemeMode,
    pub system: SystemColorScheme,
    pub custom: Option<ThemeTokens>,
}

impl ThemeState {
    pub const fn resolve(&self) -> ThemeTokens {
        if let Some(tokens) = self.custom {
            tokens
        } else {
            ThemeTokens::for_mode(self.mode, self.system)
        }
    }
}

thread_local! {
    static THEME_SIGNAL: RefCell<Signal<ThemeState>> = RefCell::new(Signal::new(ThemeState::default()));
}

/// Returns the thread-local reactive theme signal.
pub fn theme_signal() -> Signal<ThemeState> {
    THEME_SIGNAL.with(|cell| cell.borrow().clone())
}

/// Reads the currently resolved [`ThemeTokens`], automatically subscribing the active component
/// build so theme switches trigger immediate incremental re-styling and redraw.
pub fn current_theme_tokens() -> ThemeTokens {
    theme_signal().get().resolve()
}

/// Switches the active [`ThemeMode`] (`Light`, `Dark`, or `System`) and clears custom override.
pub fn set_theme_mode(mode: ThemeMode) {
    let sig = theme_signal();
    let mut state = sig.get();
    state.mode = mode;
    state.custom = None;
    sig.set(state);
}

/// Updates the host-reported [`SystemColorScheme`]; takes effect immediately when in `System` mode.
pub fn set_system_color_scheme(scheme: SystemColorScheme) {
    let sig = theme_signal();
    let mut state = sig.get();
    state.system = scheme;
    sig.set(state);
}

/// Applies an explicit custom [`ThemeTokens`] palette at runtime.
pub fn set_custom_theme(tokens: ThemeTokens) {
    let sig = theme_signal();
    let mut state = sig.get();
    state.custom = Some(tokens);
    sig.set(state);
}
