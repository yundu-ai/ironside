//! Shared core data models and protocols for Ironside, independent of layout, rendering, and
//! platform runtimes.
//!
//! **Stability Tier:** Tier 1 (1.0 stabilization priority — strict SemVer & >=1-minor deprecation window; see `docs/STABILITY.md`).

pub mod a11y;
pub mod agent;
pub mod component;
pub mod geometry;
pub mod hardware;
pub mod i18n;
pub mod native_control;
pub mod native_island;
pub mod os_capabilities;
pub mod render;
pub mod rich_text;
pub mod scene;
pub mod semantic;
pub mod style;
pub mod system_ui;
pub mod text;
pub mod theme;
pub mod types;
pub mod viewport;
pub mod widget;
