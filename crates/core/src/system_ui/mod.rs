//! First-class cross-platform System UI, WindowInsets, SafeArea, SystemBars, EdgeToEdge,
//! Display, WindowDecorations, SystemAppearance, Haptics, and PlatformCapabilities contracts.
//!
//! Pure data models with zero OS SDK dependencies (Layer 2).

mod bars;
mod display;
mod insets;
#[cfg(test)]
mod tests;

pub use bars::{
    EdgeToEdgeMode, SystemAppearance, SystemBarStyle, SystemBarsConfig, TitleBarMode,
    WindowDecorations,
};
pub use display::{DisplayInfo, HapticFeedbackKind, PlatformCapabilities, ScreenOrientation};
pub use insets::{KeyboardInsets, SafeAreaInsets, WindowInsets};
