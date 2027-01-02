//! Flagship tactile tracker & Agent collaboration dogfooding app (**Daypulse**, Ticket 06).

mod archive;
mod audit;
mod bridge;
mod chrome;
mod kernel_app;
mod model;
mod sheet;
mod types;
mod view;

#[cfg(test)]
mod tests;

pub use archive::{
    HISTORY_OVERSCAN_ROWS, HISTORY_SHORT_ROW_HEIGHT, HISTORY_TALL_ROW_HEIGHT,
    HISTORY_VIEWPORT_HEIGHT, HistoryRowItem,
};
pub use audit::{ActionAuditItem, ActionLogSummary, DaypulseReplayReport};
pub use kernel_app::{DaypulseKernelApp, daypulse_default_kernel_config};
pub use model::{DaypulseState, DaypulseTab, HobbyCategory, RECAP_ROW_STRIDE_PX, SessionEntry};
pub use view::DaypulseApp;
