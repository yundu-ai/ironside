//! Headless UI tree diagnostics (`TreeDoctor`), frame performance profiling (`FrameAnalyzer`),
//! and single-frame causal narrative synthesis (`explain_frame`).

pub mod frame;
pub mod tree;
pub mod wcag;

pub use frame::{CausalStep, FrameAnalyzer, FrameCausalChain, FrameReport, explain_frame};
pub use tree::{
    DoctorFinding, DoctorSeverity, TreeDoctor, UiDebugSnapshot, UiNodeSnapshot, capture_ui_snapshot,
};
pub use wcag::{
    MIN_TOUCH_TARGET_LP, WCAG_AA_LARGE_AND_UI_CONTRAST, WCAG_AA_TEXT_CONTRAST, WcagAuditor,
    WcagReport, WcagRule, WcagViolation, composite_over, contrast_ratio, relative_luminance,
};
