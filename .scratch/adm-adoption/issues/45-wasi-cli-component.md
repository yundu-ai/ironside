# 45: WASI 命令组件示例

**Phase:** wasm 支持（ADR-0018）

**What to build:** 按 ADR-0018 决策 6 把无头 `KernelApp` 与 `ironside-protocol` 的 stdio MCP、`--json` CLI 编译为 `wasm32-wasip2` 的 `wasi:cli` 命令组件。

**Blocked by:** 41

**Status:** done

- [x] 示例使用虚构数据的 `KernelApp`，在 wasmtime 下运行 `--json observe` 输出 **Semantic Tree**
- [x] stdio MCP 在 wasmtime 下完成 `initialize` 与一次工具调用
- [x] 确认 `ironside-protocol` 中依赖网络的 feature 不进入该构建
- [x] 离线测试或脚本化回归：wasmtime 运行结果与原生运行结果一致
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy 与 ADR-0018 的 wasm clippy，0 warning）

## Comments

### 2026-12-17 完成记录
- 新增 `crates/protocol/examples/wasi-cli.rs`（基于虚构数据 `WasiQueueApp` 与 `KernelHandle::local`），同时支持 `--json observe` 等无头 CLI 命令与 `--mcp-stdio`。
- 通过 `cargo build -p ironside-protocol --example wasi-cli --target wasm32-wasip2 --locked` 构建为 `wasi:cli` 组件；`cargo tree -p ironside-protocol --target wasm32-wasip2 --locked` 实测零网络依赖（无 `axum`/`tokio`/`reqwest`/`opentelemetry`）。
- 实测 `wasmtime` 与原生二进制在 `--json observe`（711 字节）及 MCP `initialize` + `tools/call` (`job.add`)（546 字节）下逐字节完全一致。
