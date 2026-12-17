//! Standard reusable UI controls decoupled from `AgentKernel` (ADR-0015).

pub mod progress;

pub use progress::{CircularProgress, ProgressBar, ProgressSegment, SegmentedProgressBar};
