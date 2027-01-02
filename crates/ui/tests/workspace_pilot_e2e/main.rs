//! End-to-end Agent-First integration tests for the **Workspace Pilot** governance workbench:
//! 1. MCP `2026-07-28` (`McpServerAdapter`): `initialize` -> `tools/list` (Draft 2020-12 schema
//!    validation) -> `semantic.observe` (`resources/read` + `resources/subscribe`).
//! 2. Human `EditLease` conflict protection (`ERR_LEASE_CONFLICT`) and release.
//! 3. Agent `tools/call` triggering a high-risk destructive write (`pilot.execute_cleanup`) ->
//!    intercepted as `PendingApproval` with live MCP notification.
//! 4. Same `KernelHandle` driving BOTH a native `DockWorkspace` + `StreamingMarkdownView` UI
//!    (emitting real native `DrawCall::RichText` spans & inline approval card) AND a synchronized
//!    `TerminalApp` TUI surface.
//! 5. Human click on the inline approval button inside `StreamingMarkdownView` -> immediate
//!    `RenderScene` & Terminal TUI update -> NDJSON Action Log export & 100% deterministic replay.

mod kernel_app;
mod scenarios;
mod workbench_view;
