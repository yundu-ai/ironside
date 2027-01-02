//! Mobile touch/gesture input, safe-area/IME viewport offsets, and scroll/overscroll physics.

mod controls;
mod ime;
mod input;
mod physics;

pub use ime::{ImeRectDto, ImeSnapshot, ImeTextContextDto};
pub(super) use input::MobileInputState;
pub use input::{SafeAreaInsets, SoftKeyboardCallback};
pub use physics::{
    HapticCallback, HapticFeedbackKind, OVERSCROLL_MAX_LOGICAL_PX, OVERSCROLL_RESISTANCE,
    OVERSCROLL_SETTLE_THRESHOLD_PX, OVERSCROLL_SPRING_DECAY_PER_SEC, OrientationCallback,
    ScreenOrientation,
};
