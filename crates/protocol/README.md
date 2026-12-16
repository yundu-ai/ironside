# ironside-protocol

**English** | [简体中文](README.zh-CN.md)

Standards-based external protocol adapters for the [Ironside](https://github.com/yundu-ai/ironside) framework: JSON Schema Draft 2020-12 contract validation, JSON-RPC 2.0, Model Context Protocol (MCP), and headless CLI.

`ironside-protocol` sits at **Layer 4** of the Ironside workspace architecture and depends only on `ironside-core` and `ironside-kernel` (with feature-gated `schemars`, `jsonschema`, and `clap`). It serves as the single boundary translating external machine and CLI protocols into `AgentKernel` observations and typed `Action` calls.

## Modules

| Module    | Feature  | Responsibilities                                                                                                                                                                                                               |
| --------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `schema`  | `schema` | Exports all 15 core JSON Schema Draft 2020-12 contracts (`CoreSchemaName`, `export_core_schema`, `export_core_schemas`) and runs offline meta-schema, instance, action-output, and custom-node validation                      |
| `jsonrpc` | `mcp`    | JSON-RPC 2.0 request/response/notification models, line-delimited framing, standard error codes (`-32700..-32603`), and deterministic Ironside error codes (`-32001..-32006`)                                                  |
| `mcp`     | `mcp`    | Model Context Protocol server adapter locked to `MCP_PROTOCOL_VERSION` (`2025-03-26`): `McpServerAdapter`, `serve_stdio`, `serve_stream`, and Unix domain socket `serve_unix_socket`                                           |
| `cli`     | `cli`    | POSIX / clig.dev headless CLI (`CliArgs`, `CliCommand`, `execute_cli`, `CliJsonEnvelope`, `cli_envelope_schema`) supporting `observe`, `actions`, `invoke`, `approvals`, and `log export/replay` with deterministic exit codes |

## Feature Flags

| Feature  | Default | Description                                                                                   |
| -------- | ------- | --------------------------------------------------------------------------------------------- |
| `schema` | On      | Enables `ironside-core/schema`, `schemars`, and offline `jsonschema` Draft 2020-12 validation |
| `mcp`    | On      | Enables `schema`, `ironside-kernel/async-handle`, `jsonrpc`, and `mcp` modules                |
| `cli`    | On      | Enables `schema`, `ironside-kernel/async-handle`, `clap`, and the `cli` module                |

## CLI Exit Codes

| Constant                 | Code | Meaning                                                     |
| ------------------------ | ---- | ----------------------------------------------------------- |
| `EXIT_OK`                | `0`  | Command succeeded                                           |
| `EXIT_INTERNAL`          | `1`  | Unexpected internal error                                   |
| `EXIT_USAGE_OR_CONTRACT` | `2`  | Invalid CLI usage or JSON Schema contract violation         |
| `EXIT_PERMISSION_DENIED` | `3`  | Denied by `CapabilityPolicy`                                |
| `EXIT_CONFLICT`          | `4`  | Optimistic concurrency (`Revision`) or `EditLease` conflict |
| `EXIT_APPROVAL_PENDING`  | `5`  | Action queued awaiting `Approval` resolution                |

## Usage

```rust
use ironside_protocol::schema::{CoreSchemaName, export_core_schema, validate_meta_schema};

let schema = export_core_schema(CoreSchemaName::SemanticTree);
validate_meta_schema(&schema)?;
assert_eq!(
    schema["$schema"],
    "https://json-schema.org/draft/2020-12/schema"
);
# Ok::<(), ironside_protocol::schema::SchemaValidationError>(())
```

To expose a `KernelHandle` over MCP stdio:

```rust,no_run
use ironside_core::agent::Actor;
use ironside_kernel::KernelHandle;
use ironside_protocol::mcp::{McpServerAdapter, serve_stdio};

fn run_mcp(handle: KernelHandle) -> std::io::Result<()> {
    let mut adapter = McpServerAdapter::new(handle, Actor::agent("mcp-client"));
    serve_stdio(&mut adapter)
}
```

## Testing & Benchmarks

```bash
# Run all protocol contract tests
cargo test -p ironside-protocol --locked

# Run protocol hot-path benchmarks
cargo bench -p ironside-protocol --bench protocol_hotpaths
```

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
