# ironside-devtools

Publishable developer tools library and `ironside-inspector` CLI/TUI binary for [Ironside](https://github.com/yundu-ai/ironside) (ADR-0019).

## Capabilities

- **`TerminalPrettySink`**: ANSI-colored, layer-tagged, indented `DebugSink` implementation writing to any `std::io::Write` (defaulting to stderr).
- **`.ironside-trace` NDJSON & Perfetto export**: `TraceRecorder`, `read_trace_ndjson`, and `export_chrome_trace_json` producing Chrome Trace Event JSON directly openable in [Perfetto](https://ui.perfetto.dev) and `chrome://tracing`.
- **Automated UI & frame diagnostics (`doctor`)**: `TreeDoctor` (layout/touch-target/overlap audits), `WcagAuditor` (WCAG AA contrast checks), `FrameAnalyzer`, and `explain_frame` causal-chain analysis on `UiDebugSnapshot` or `.ironside-trace` files.
- **Headless testing & interaction replay (`harness`)**: `TestHarness`, `Locator`, `UiInteractionTrace`, `MemoryFrame` / `TerminalFrame` snapshots, and `project_semantic_tree_to_a11y` for deterministic UI automation.
- **Live mobile & embedded preview protocol (`preview`)**: `PreviewServer`, `PreviewClient`, `PreviewUri`, `PreviewAssetRegistry` / `PreviewAssetLru`, and `NativeControlSyncGuard` for streaming frames and input events during `is dev`.
- **7-panel loopback Web DevTools (`web_server`)**: `DevToolsWebServer` (`DevToolsWebConfig`, `DevToolsSnapshot`, `DEVTOOLS_PANELS`, `collect_live_devtools_snapshot`) serving the 7-panel browser inspector (`Elements`, `Performance`, `Console & ActionLog`, `Reactivity`, `Cache`, `Storage`, `Network`) over `127.0.0.1` HTTP + WebSocket (strictly isolated to Layer 5).
- **Read-only Revision time-travel**: `TimeTravelReplayer` replays `&[ActionLogEntry]` into a fresh headless `AgentKernel<A>` up to any target `Revision` without mutating a live app.
- **Local process discovery & live attach (`attach`)**: `DiscoveryRegistry` and `LocalAttachSession` manage per-PID JSON descriptors (`pid`, `app_name`, Unix socket / Windows named pipe `endpoint`) and read-only live queries.
- **`ironside-inspector` CLI, TUI & MCP stdio**: Subcommands `list`, `attach`, `doctor`, `mcp-stdio`, `trace-export`, `trace-summary`, `inspect-snapshot`, and `tui` (built with `ironside-widget` + `ironside-render-terminal`).

## CLI Examples

```bash
# List running Debug Mode apps
ironside-inspector list [--prune]

# Attach read-only to a running Debug Mode app (summary/events/frames/doctor/tree/explain-frame)
ironside-inspector attach [--pid <PID>] --mode doctor

# Run TreeDoctor / FrameAnalyzer on an offline UiDebugSnapshot JSON or .ironside-trace file
ironside-inspector doctor app.ironside-trace --json

# Serve the read-only MCP 2026-07-28 + JSON-RPC 2.0 Inspector protocol over stdio
ironside-inspector mcp-stdio [--pid <PID> | --trace app.ironside-trace --snapshot ui.json]

# Export NDJSON trace to Perfetto / Chrome Trace JSON
ironside-inspector trace-export app.ironside-trace app.perfetto.json

# Print per-layer event counts and durations
ironside-inspector trace-summary app.ironside-trace

# Inspect an ActionLog up to Revision 3
ironside-inspector inspect-snapshot actions.ndjson --revision 3

# Launch the TUI inspector (or render one frame headlessly)
ironside-inspector tui --headless-render
```

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
