# 41: wasm A 档：无头层可编译可运行与 wasm 门禁

**Phase:** wasm 支持（ADR-0018）

**What to build:** 按 ADR-0018 决策 1–3、7 让无头层在 `wasm32-unknown-unknown` 与 `wasm32-wasip2` 上既能编译也能正确运行，并把 wasm 检查加入门禁。建议在其他实现工单之前完成。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] `ironside-kernel` 增加 `KernelHandle::local(kernel)`：在调用线程上直接执行，`Future` 立即就绪，`.wait()` 不阻塞；wasm 上 `spawn` 编译期不可用
- [ ] clippy `disallowed-methods` 配置：第 1–3 层与 `ironside-widget` 禁用 `Instant::now`、`SystemTime::now`、`std::thread::spawn`
- [ ] `ironside-render-terminal` 的 `TerminalHost`（crossterm）与 `ironside-ui` 的桌面、终端模块移到 `cfg(not(target_arch = "wasm32"))` 后；`CellBuffer` 在 wasm 上可用
- [ ] `.agents/rules/ironside-architecture.md` 第 3 节与 `.github/workflows/ci.yml` 增加 ADR-0018 决策 7 的 wasm clippy 命令
- [ ] 用 wasmtime CLI 作为 `wasm32-wasip2` 的 runner，在 wasm 上实际运行 reactivity/core/kernel/engine 的单元测试（门禁写明需要安装 wasmtime）
- [ ] 离线测试：`KernelHandle::local` 与 `spawn` 行为一致（同一组 Action 序列得到相同 Revision 与语义树）
- [ ] 实测记录（2026-12-16）：`render-terminal`、`ui` 在两个 wasm 目标上编译失败；`platform` 在 `wasm32-wasip2` 上编译失败（winit 不支持），A 档不包含 `platform`
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy 与 ADR-0018 的 wasm clippy，0 warning）

## Comments
