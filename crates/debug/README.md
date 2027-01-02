# ironside-debug

Zero-dependency Layer 1 debug event model, bounded thread-local ring buffer, `DebugSink` trait, and zero-residue instrumentation macros for [Ironside](https://github.com/yundu-ai/ironside) (ADR-0019).

## Design Guarantees

- **Zero dependencies**: Depends only on the Rust standard library and sits at Layer 1 alongside `ironside-reactivity`.
- **Zero release residue**: `debug_event!` expands **only** when both `feature = "debug"` and `debug_assertions` are active. Otherwise it expands to `()` without evaluating any argument expressions.
- **Lock-free thread-local ring buffer**: Bounded at `DEFAULT_CAPACITY = 65_536` events with drop-oldest overflow accounting (`dropped_count()`).
- **Environment filtering**: `parse_filter` parses `IRONSIDE_DEBUG=1` or `IRONSIDE_DEBUG=layout,render` into a `LayerMask`.

## Usage

```rust
use ironside_debug::{DebugEventKind, DebugLayer, debug_event};

debug_event!(DebugLayer::Layout, DebugEventKind::LayoutPass, "root", "pass complete", 42);
```

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
