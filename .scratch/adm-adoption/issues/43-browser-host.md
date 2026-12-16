# 43: 浏览器宿主 WebHost

**Phase:** wasm 支持（ADR-0018）

**What to build:** 按 ADR-0018 决策 0、4、5 实现浏览器 **Platform Host**。ironside 不负责 web 端，浏览器只是 wasm 必需的一个宿主：不做路由、SSR、DOM 渲染或 CSS。

**Blocked by:** 41, 42, 10

**Status:** ready-for-agent

- [ ] `ironside-platform` 的 `web` 模块（`cfg(all(target_arch = "wasm32", target_os = "unknown"))`）：canvas、winit `spawn_app` 事件循环
- [ ] winit 未覆盖的 DOM 事件：`paste`（映射为 `Ime::Commit`）、文件与 URL/文本拖放（`DataTransfer`，映射为 `ExternalDrop`）、IME 组字、剪贴板写入
- [ ] 宿主时钟用 `performance.now()`
- [ ] `ironside-ui` 增加 `WebHost`，与 `WinitHost` 对称；挂载界面前等待工单 42 的异步 GPU 初始化（`wasm-bindgen-futures::spawn_local`）
- [ ] 多窗口、**Native View Island**、托盘、菜单、窗口隐藏返回明确的「不支持」
- [ ] 依赖 `wasm-bindgen`、`web-sys`、`js-sys`、`wasm-bindgen-futures` 只在上述 cfg 下引入；原生依赖图中不出现（用 `cargo tree` 验证）
- [ ] GLOSSARY 的 **Platform Host** 补充浏览器宿主；README 与 `apps/web` 文档站中英双语说明 wasm 支持范围
- [ ] 浏览器行为先作为手动验收（ADR-0018 已定事项 3）
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy 与 ADR-0018 的 wasm clippy，0 warning）

## Comments
