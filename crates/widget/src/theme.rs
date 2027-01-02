//! Reactive runtime theme switching built on `Signal<ThemeState>` (ADR-006, issue 33).

use std::cell::RefCell;

pub use ironside_core::a11y::{AccessibilityPreferences, ForcedColorPalette};
pub use ironside_core::theme::{SystemColorScheme, ThemeMode, ThemePalette, ThemeTokens};
use ironside_reactivity::Signal;

/// Reactive theme state combining user mode, host OS scheme, optional paired custom palette,
/// optional explicit single-palette override, and host accessibility preferences.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ThemeState {
    pub mode: ThemeMode,
    pub system: SystemColorScheme,
    pub palette: Option<ThemePalette>,
    pub custom: Option<ThemeTokens>,
    pub accessibility: AccessibilityPreferences,
}

impl ThemeState {
    pub const fn is_dark(&self) -> bool {
        match self.mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => matches!(self.system, SystemColorScheme::Dark),
        }
    }

    pub const fn resolve(&self) -> ThemeTokens {
        let base = if let Some(tokens) = self.custom {
            tokens
        } else if let Some(palette) = self.palette {
            palette.for_mode(self.mode, self.system)
        } else {
            ThemeTokens::for_mode(self.mode, self.system)
        };
        base.with_accessibility(self.accessibility, self.is_dark())
    }
}

thread_local! {
    static THEME_SIGNAL: RefCell<Signal<ThemeState>> = RefCell::new(Signal::new_unscoped(ThemeState::default()));
}

/// Returns the thread-local reactive theme signal.
pub fn theme_signal() -> Signal<ThemeState> {
    THEME_SIGNAL.with(|cell| *cell.borrow())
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
/// Unchanged schemes are ignored so multi-window `ThemeChanged` bursts avoid redundant rebuilds.
pub fn set_system_color_scheme(scheme: SystemColorScheme) {
    let sig = theme_signal();
    let mut state = sig.get();
    if state.system == scheme {
        return;
    }
    state.system = scheme;
    sig.set(state);
}

/// Registers a paired custom light/dark [`ThemePalette`] used across `Light`, `Dark`, and `System`
/// modes, clearing any single-palette override set by [`set_custom_theme`].
pub fn set_custom_theme_palette(palette: ThemePalette) {
    let sig = theme_signal();
    let mut state = sig.get();
    state.palette = Some(palette);
    state.custom = None;
    sig.set(state);
}

/// Clears any registered custom [`ThemePalette`], falling back to the built-in light/dark tokens.
pub fn clear_custom_theme_palette() {
    let sig = theme_signal();
    let mut state = sig.get();
    state.palette = None;
    sig.set(state);
}

/// Applies an explicit custom [`ThemeTokens`] palette at runtime.
pub fn set_custom_theme(tokens: ThemeTokens) {
    let sig = theme_signal();
    let mut state = sig.get();
    state.custom = Some(tokens);
    sig.set(state);
}

/// Updates host [`AccessibilityPreferences`] (high contrast, forced colors, font scale, reduced
/// transparency, reduced motion, screen reader) reactively across all subscribed widgets.
pub fn set_accessibility_preferences(prefs: AccessibilityPreferences) {
    let sig = theme_signal();
    let mut state = sig.get();
    if state.accessibility == prefs {
        return;
    }
    state.accessibility = prefs;
    sig.set(state);
}

/// Reads the currently active [`AccessibilityPreferences`], subscribing the active component build.
pub fn current_accessibility_preferences() -> AccessibilityPreferences {
    theme_signal().get().accessibility
}
