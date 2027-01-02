//! WHATWG Console Living Standard conformance tests.
//!
//! Normative reference: <https://console.spec.whatwg.org/>
//!
//! Active tests exercise real shipped Ironside production APIs in `ironside_debug` and
//! `ironside_devtools` (severity levels, layer masks, bounded drop-oldest ring buffer,
//! thread-local span/trace/frame pipeline, `DebugSink`, `TraceRecorder` NDJSON,
//! `TerminalPrettySink`, and `collect_live_devtools_snapshot` -> `ConsolePanelDto`/`ConsoleLogDto`).
//! Unimplemented WHATWG Console Living Standard requirements (§2.2 `Formatter(args)` specifiers &
//! edge cases, §1.1 logging functions, §1.2 counting, §1.3 grouping stack, and §1.4 labeled timers)
//! are tracked as Option A `#[ignore = "spec gap: ..."]` table-driven WPT acceptance tests.

mod active;
mod formatter;
mod stateful;
