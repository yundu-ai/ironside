# JSON Schema Draft 2020-12, Traces, Time-Travel & Local Discovery

Reference for `ironside-protocol` (`crates/protocol/src/schema.rs`) and `ironside-devtools` (`crates/devtools/src/trace/` including `time_travel.rs`, and `crates/devtools/src/attach/discovery.rs`).

## 1. Offline JSON Schema Draft 2020-12 Validation

- **Dialect URI**: `https://json-schema.org/draft/2020-12/schema` (`SCHEMA_DRAFT_2020_12`).
- **Offline Determinism**: Built on `schemars` + `jsonschema` with remote `$ref` fetching disabled so validation is 100% deterministic offline.
- **Compiled Validator Cache**: Thread-local cache (up to 256 compiled validators keyed by schema structure hash) avoids recompilation on hot paths.
- **22 Exported Core Schemas (`CoreSchemaName`)**:
  - Semantic Tree & observation: `SemanticTree`, `SemanticNode`, `SemanticSummary`, `SemanticSubtree`
  - Incremental sync & audit: `RevisionPatch`, `CatchUpResponse`, `ActionLogEntry`
  - Actions & governance: `ActionDescriptor`, `ActionRequest`, `ActionOutcome`, `DispatchOutcome`, `ApprovalRecord`, `CapabilityPolicy`, `ActionError`
  - Plugins & accessibility: `PluginManifest`, `A11ySnapshotDto`, `A11yTreeUpdateDto`, `A11yActionRequestDto`
  - Embedded hardware & Live Preview (ADR-0044): `DisplayTarget`, `HardwareInputEvent`, `HardwareDeviceDescriptor`, `HardwareBridgeStatus`
- **Boundary Validators**: `validate_meta_schema`, `validate_action_input_params`, `validate_action_output`, and `validate_custom_node_payload`.

## 1.5 Hardware `BinaryV1` Preview Framing (`ironside-render-embedded` + `ironside-devtools::preview`)

- **`PreviewEncoding` negotiation**: `Json = 1` (mobile `RenderScene`), `BinaryV1 = 2` (hardware dirty-tile stream), `SceneBinaryV1 = 3` (reserved forward-compatible binary command stream).
- **Framing & integrity**: COBS (`0x00` delimiter, IEEE/ACM 1999) + `"IH"` versioned Big-Endian header (IETF STD 5 / RFC 791) + IEEE Std 802.3-2022 / ISO/IEC 13239 / ITU-T V.42 CRC-32 (`0xEDB88320`, `"123456789" -> 0xCBF43926`) + O(1)-memory pixel RLE + `FrameAck` 1-slot backpressure.
- See `skills/ironside-hardware/references/standards-and-protocol.md` for full opcode layouts and OS serial contracts.

## 2. `.ironside-trace` NDJSON & Perfetto Export

- **Recording Format**: `TraceRecorder` serializes per-layer `Debug Event`s (`reactivity`, `kernel`, `engine`, `render`, `platform`, `protocol`) into one-JSON-object-per-line `.ironside-trace` NDJSON (`TraceRecord`).
- **Layer Summaries**: `summarize_trace` (`is --json trace summary <file>`) aggregates event counts and microsecond durations per layer.
- **Perfetto / Chrome Trace Export**: `export_chrome_trace_json` (`is --json trace export <file> --out <out.json>`) maps records via `layer_tid` into standard Chrome / Perfetto Trace Event JSON directly openable in `ui.perfetto.dev`.
- **Automated Diagnostics**: `TreeDoctor` and `FrameAnalyzer` (`explain_frame`) emit structured `DoctorFinding`s and `FrameCausalChain`s from `UiDebugSnapshot`.

## 3. Read-Only `Revision` Time-Travel Replay (`TimeTravelReplayer`)

- **Strict Read-Only Isolation**: `TimeTravelReplayer` parses committed `ActionLogEntry` records from Action Log NDJSON and replays the prefix where `revision_after <= target_revision` into a **fresh headless `AgentKernel<A>` copy**.
- **Zero Side Effects**: Never mutates a live app, active `EditLease` holders, or pending `Approval` state machines.
- **Output**: Produces an immutable `TimeTravelSnapshot` (`Revision`, replayed count, `SemanticTree`, `SemanticSummary`, pending approvals); CLI entry: `is --json trace replay <file> [--revision <n>]`.

## 4. Local Debug Mode Discovery (`DiscoveryRegistry`)

- **Default Directory**: `$TMPDIR/ironside-devtools/` (overridable via `--discovery-dir` or `IRONSIDE_DISCOVERY_DIR`).
- **Descriptor Format**: Each Debug Mode process atomically writes (`rename` from `.app-<pid>.json.tmp`) `app-<pid>.json` containing `pid`, `app_name`, `endpoint`, `protocol_version` (default `2026-07-28`), and `started_at_unix_s`.
- **Platform Endpoints**:
  - **Unix (macOS / Linux)**: `<dir>/ironside-<pid>.sock` (automatically falls back to `/tmp/ironside-<pid>.sock` if path length `>= 100` bytes to satisfy macOS `sockaddr_un.sun_path` 104-byte cap).
  - **Windows**: Named pipe `\\.\pipe\ironside-<pid>`.
- **Liveness & Pruning**: `is_process_alive` checks PID liveness; `is --json apps list --prune` removes stale entries left by exited processes.
