# 45: WASI 命令组件示例

**Phase:** wasm 支持（ADR-0018）

**What to build:** 按 ADR-0018 决策 6 把无头 `KernelApp` 与 `ironside-protocol` 的 stdio MCP、`--json` CLI 编译为 `wasm32-wasip2` 的 `wasi:cli` 命令组件。

**Blocked by:** 41

**Status:** ready-for-agent

- [ ] 示例使用虚构数据的 `KernelApp`，在 wasmtime 下运行 `--json observe` 输出 **Semantic Tree**
- [ ] stdio MCP 在 wasmtime 下完成 `initialize` 与一次工具调用
- [ ] 确认 `ironside-protocol` 中依赖网络的 feature 不进入该构建
- [ ] 离线测试或脚本化回归：wasmtime 运行结果与原生运行结果一致
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy 与 ADR-0018 的 wasm clippy，0 warning）

## Comments
