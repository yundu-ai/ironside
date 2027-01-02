//! Public reproducible benchmark suite for Ironside (`docs/BENCHMARKS.md`).
//!
//! Run in release mode to reproduce published figures:
//! ```bash
//! cargo test --release -p ironside-testing --test public_benchmarks --locked -- --nocapture
//! ```

mod kernel;
mod render;
mod runtime;
mod support;
