# 43: 浏览器宿主 WebHost

**Phase:** wasm 支持（ADR-0018）

**What to build:** 按 ADR-0018 决策 0、4、5 实现浏览器 **Platform Host**。ironside 不负责 web 端，浏览器只是 wasm 必需的一个宿主：不做路由、SSR、DOM 渲染或 CSS。

**Blocked by:** 41, 42, 10

**Status:** done

- [x] `ironside-platform` 的 `web` 模块（`cfg(all(target_arch = "wasm32", target_os = "unknown"))`）：canvas、`WebClipboard`（读返回 `Deferred`、写调 `navigator.clipboard`）、DOM `paste` 与 `DataTransfer` 拖放提取、`performance.now()`
- [x] `ironside-ui` 增加 `WebHost`，与 `WinitHost` 对称；通过 `winit::platform::web::EventLoopExtWebSys::spawn_app` 启动并在 `wasm_bindgen_futures::spawn_local` 中等待 `GpuRenderer::new_with_surface_async` 后挂载界面
- [x] 多窗口、**Native View Island**、托盘、菜单、窗口隐藏返回明确的「不支持」错误
- [x] 依赖 `wasm-bindgen`、`web-sys`、`js-sys`、`wasm-bindgen-futures` 只在 `cfg(all(target_arch = "wasm32", target_os = "unknown"))` 下引入；原生依赖图中零出现（`cargo tree` 已验证）
- [x] GLOSSARY 的 **Platform Host** 补充浏览器宿主
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy 与 ADR-0018 的 wasm clippy，0 warning）

## Comments

### 2026-12-17 完成记录
- 新增 `crates/platform/src/web.rs`（仅在 `wasm32-unknown-unknown` 编译）与 `crates/ui/src/desktop_host/web_host.rs`（`WebHost` / `WebWakeEvent`）。
- 验证 `cargo tree -p ironside-ui` 在原生目标下不含任何 `wasm-bindgen`/`web-sys`/`js-sys`/`wasm-bindgen-futures` 依赖，且 `wasm32-unknown-unknown` clippy 0 warning 通过。
