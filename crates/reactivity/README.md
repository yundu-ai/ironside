# ironside-reactivity

**English** | [简体中文](README.zh-CN.md)

Zero-dependency reactive state primitives (`Signal`, `ReadSignal`, `WriteSignal`, `Observer`, and `Subscription`) for the [Ironside](https://github.com/yundu-ai/ironside) framework.

`ironside-reactivity` sits at **Layer 1** of the Ironside workspace architecture with zero dependencies by default (zero external runtime dependencies and zero internal crate dependencies; enabling the optional `debug` feature pulls in `ironside-debug` for zero-residue signal telemetry), making it usable either inside Ironside or as a standalone Rust reactivity kernel.

## Key Capabilities

- **Fine-grained signals**: Create mutable signals via `Signal::new` or `signal`, and split read/write capabilities with `split_signal`.
- **Automatic dependency tracking**: `with_observer` captures signal reads executed inside a closure, deduplicates repeated reads of the same signal, and isolates nested observer scopes.
- **RAII subscription lifecycle**: Subscriptions cancel notifications either via `Subscription::unsubscribe()` or automatically on `Drop`, without keeping dropped signals alive.
- **Re-entrant & panic-safe notifications**: Subscribers can read, mutate, subscribe, or cancel other subscriptions during notification; panics inside `with_observer` restore the observer stack and clean up partial subscriptions.
- **No `'static` value bound**: Signals work with borrowed, non-`'static` data as well as owned types.

## Public API

| Symbol                        | Role                                                                          |
| ----------------------------- | ----------------------------------------------------------------------------- |
| `Signal<T>` / `signal(value)` | Owned read/write reactive signal                                              |
| `ReadSignal<T>`               | Read-only handle to a signal (readable and subscribable)                      |
| `WriteSignal<T>`              | Write-only handle to a signal                                                 |
| `split_signal(sig)`           | Splits a `Signal<T>` into `(ReadSignal<T>, WriteSignal<T>)`                   |
| `with_observer(on_notify, f)` | Runs `f` while tracking all signal reads and returns `(result, Subscription)` |
| `Subscription`                | RAII guard that unsubscribes on `unsubscribe()` or `Drop`                     |

## Usage

```rust
use std::cell::Cell;
use std::rc::Rc;

use ironside_reactivity::{signal, split_signal, with_observer};

let count = signal(1);
let (read_count, write_count) = split_signal(count);

let notifications = Rc::new(Cell::new(0));
let hits = Rc::clone(&notifications);

let (doubled, sub) = with_observer(
    move || hits.set(hits.get() + 1),
    || read_count.get() * 2,
);
assert_eq!(doubled, 2);

write_count.set(5);
assert_eq!(read_count.get(), 5);
assert_eq!(notifications.get(), 1);

sub.unsubscribe();
write_count.set(6);
assert_eq!(notifications.get(), 1);
```

## Testing & Benchmarks

```bash
# Run unit and property-based tests
cargo test -p ironside-reactivity --locked

# Run hot-path benchmarks
cargo bench -p ironside-reactivity --bench reactivity_hotpaths
```

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
