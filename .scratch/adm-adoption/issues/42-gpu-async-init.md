# 42: GPU 渲染器异步初始化

**Phase:** wasm 支持（ADR-0018）

**What to build:** 按 ADR-0018 决策 4 为 `ironside-render-gpu` 增加异步构造函数，去掉浏览器主线程上的 `pollster::block_on`。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] 异步构造 `request_adapter`/`request_device`；原生同步构造函数保留并在内部调用异步版本
- [ ] wgpu 启用 WebGPU 与 WebGL2 兜底所需的 feature（只在 wasm 目标上）
- [ ] 无头离屏测试在原生平台继续通过；`wasm32-unknown-unknown` clippy 通过
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy 与 ADR-0018 的 wasm clippy，0 warning）

## Comments
