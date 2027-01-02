# ironside-protocol

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 框架的外部标准协议适配层：JSON Schema Draft 2020-12 契约校验、JSON-RPC 2.0、Model Context Protocol（MCP）与标准化无头 CLI。

`ironside-protocol` 位于 Ironside 工作区架构的**第 4 层**，仅依赖 `ironside-core` 与 `ironside-kernel`（并通过 Cargo feature 隔离 `schemars`、`jsonschema`、`clap`、`axum`/`tokio`/`tower` 以及 `opentelemetry`/`opentelemetry-otlp` 依赖）。作为全部外部协议适配器的唯一归属层，它负责校验外部请求并将其映射为 `AgentKernel` 的观测与类型化 `Action` 调用。

## 模块概览

| 模块        | Feature  | 职责                                                                                                                                                                                                             |
| ----------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `schema`    | `schema` | 导出全部 22 个核心 JSON Schema Draft 2020-12 契约（`CoreSchemaName`、`export_core_schema`、`export_core_schemas`），并提供离线 meta-schema、实例、动作输出与自定义节点载荷校验                                   |
| `jsonrpc`   | `mcp`    | JSON-RPC 2.0 请求/响应/通知模型、行分隔帧编解码、标准错误码（`-32700..-32603`）及 Ironside 确定性应用错误码（`-32001..-32006`）                                                                                  |
| `mcp`       | `mcp`    | 锁定规范版本 `MCP_PROTOCOL_VERSION`（`2026-07-28`，向后兼容 `2025-03-26`）的无状态 MCP 服务端适配器：`McpServerAdapter`、`server/discover`、`serve_stdio`、`serve_stream`、`serve_unix_socket` 及 Streamable HTTP `/mcp` |
| `cli`       | `cli`    | 遵循 POSIX / clig.dev 约定的无头 CLI（`CliArgs`、`CliCommand`、`execute_cli`、`CliJsonEnvelope`、`cli_envelope_schema`），支持 `doctor`、`observe`、`actions`、`invoke`、`approvals` 与 `log export/replay` 及确定性退出码 |
| `http`      | `http`   | 可选 HTTP / OpenAPI 3.1.0 / RFC 9457 / WHATWG SSE 远程协议适配器（`axum`、`tokio`、`tower`），支持鉴权、链路追踪与 Streamable HTTP `/mcp` 会话挂载                                                               |
| `otel`      | `otel`   | OpenTelemetry 语义约定（`semconv`）、内核/协议观察器、离线内存测试 Seam 以及可选纯 Rust OTLP/HTTP Protobuf 导出（`otel-otlp`）                                                                                   |
| `telemetry` | 始终启用 | 零依赖协议层可观测性钩子（`ProtocolKind`、`ProtocolTelemetry`、W3C `TraceContext`），由 MCP、无头 CLI 与 HTTP 适配器共享                                                                                         |

## Feature Flags

| Feature     | 默认值 | 可选依赖                                                                                                   | 说明                                                                                              |
| ----------- | ------ | ---------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| `schema`    | 开启   | `ironside-core/schema`、`schemars`、`jsonschema`                                                           | 启用 `ironside-core/schema`、`schemars` 与离线 `jsonschema` Draft 2020-12 校验                    |
| `mcp`       | 开启   | `schema`、`ironside-kernel/async-handle`                                                                   | 启用 `jsonrpc` 与 `mcp` 模块（MCP `2026-07-28`，向后兼容 `2025-03-26`）                           |
| `cli`       | 开启   | `schema`、`ironside-kernel/async-handle`、`clap`                                                           | 启用遵循 POSIX / clig.dev 的无头 `cli` 模块                                                       |
| `http`      | 关闭   | `schema`、`ironside-kernel/async-handle`、`axum`、`http`、`tokio`、`tower`、`futures-core`、`tokio-stream` | 启用 HTTP / OpenAPI 3.1.0 / RFC 9457 / SSE 远程协议适配器与 Streamable HTTP `/mcp` 端点           |
| `otel`      | 关闭   | `opentelemetry`、`opentelemetry_sdk`                                                                       | 启用 OpenTelemetry 链路追踪与指标观察器及内存测试 Seam                                            |
| `otel-otlp` | 关闭   | `otel`、`opentelemetry-otlp`、`tokio`                                                                      | 启用纯 Rust OTLP/HTTP Protobuf 追踪与指标导出                                                     |

## CLI 退出码

| 常量                     | 退出码 | 含义                                            |
| ------------------------ | ------ | ----------------------------------------------- |
| `EXIT_OK`                | `0`    | 执行成功                                        |
| `EXIT_INTERNAL`          | `1`    | 未预期的内部错误                                |
| `EXIT_USAGE_OR_CONTRACT` | `2`    | 参数用法错误或 JSON Schema 契约校验失败         |
| `EXIT_PERMISSION_DENIED` | `3`    | 被 `CapabilityPolicy` 拒绝                      |
| `EXIT_CONFLICT`          | `4`    | 乐观并发版本号（`Revision`）或 `EditLease` 冲突 |
| `EXIT_APPROVAL_PENDING`  | `5`    | 动作已进入挂起 `Approval` 审批队列              |

## 使用示例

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

通过 MCP stdio 暴露 `KernelHandle`：

```rust,no_run
use ironside_core::agent::Actor;
use ironside_kernel::KernelHandle;
use ironside_protocol::mcp::{McpServerAdapter, serve_stdio};

fn run_mcp(handle: KernelHandle) -> std::io::Result<()> {
    let mut adapter = McpServerAdapter::new(handle, Actor::agent("mcp-client"));
    serve_stdio(&mut adapter)
}
```

## 测试与基准

```bash
# 运行协议契约测试
cargo test -p ironside-protocol --locked

# 运行协议热点路径基准测试
cargo bench -p ironside-protocol --bench protocol_hotpaths
```

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
