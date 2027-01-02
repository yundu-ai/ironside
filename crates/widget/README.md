# ironside-widget

Standard UI component library (`controls`) and `SemanticTree` default rendering projection (`semantic_surface`) for the [Ironside](https://github.com/yundu-ai/ironside) framework (ADR-0015). For authoring declarative views, **prefer the `rsx!` proc-macro from [`ironside-widget-macros`](../widget-macros/README.md)** (re-exported here as `ironside_widget::rsx!` and via `ironside::prelude::*`).

> **Note on crates.io history**: In Ironside 0.2.0, `ironside-widget` was a low-level widget tree node crate retired during ADR-0012 consolidation. Starting in 0.5.0, this crate name is repurposed for the Layer 4 standard component library and `semantic_surface` adapter; its API and contents are completely different from 0.2.0.
