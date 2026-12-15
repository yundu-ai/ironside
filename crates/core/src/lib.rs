//! Ironside 共享核心协议与纯数据模型。
//!
//! 零外部运行时依赖，按功能划分为 `types`、`geometry`、`style`、`theme`、
//! `component`、`widget`、`scene`、`render`、`text` 与 `a11y` 子模块。

pub mod a11y;
pub mod agent;
pub mod component;
pub mod geometry;
pub mod render;
pub mod scene;
pub mod semantic;
pub mod style;
pub mod text;
pub mod types;
pub mod widget;
