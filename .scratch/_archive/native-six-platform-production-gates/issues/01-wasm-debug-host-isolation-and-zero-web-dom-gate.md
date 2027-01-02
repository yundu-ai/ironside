# 01: 隔离浏览器调试宿主（`wasm-debug-host`）与生产零 Web DOM/WebView 发布门禁

**What to build:** 将所有浏览器 `<canvas>` 调试宿主、浏览器剪贴板/拖放/窗口控制实现及浏览器绑定依赖收口至默认关闭的显式开发调试特性 `wasm-debug-host`；同时在发布与打包 CLI 及 CI 中建立强制审计门禁，证明六大原生平台（Windows、macOS、Linux、Android、iOS、HarmonyOS）生产构建的依赖树与打包产物彻底零浏览器 DOM、零 WebView 主渲染承载、零前端运行期静态胶水文件，且无头 `wasm32-wasip2` 内核验证与插件沙盒保持独立可用。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] `ironside-platform` 与 `ironside-ui` 新增默认关闭的 `wasm-debug-host` 调试特性，所有浏览器宿主模块与 `web-sys`、`wasm-bindgen`、`wasm-bindgen-futures`、`js-sys` 依赖均严格门控于该特性之下
- [x] 默认特性及六大原生平台生产构建（含无 `winit-host` 最小移动/鸿蒙构建）在依赖树中彻底不包含 `web-sys`、`wasm-bindgen`、`js-sys`、`WebHost` 与任何 WebView 绑定依赖
- [x] 显式开启 `wasm-debug-host` 时可干净编译供开发期调试使用，且无头 `wasm32-wasip2` 的 Tier A 核心测试与 Wasmtime 插件沙盒继续独立通过
- [x] `ironside-xtask` 发布与打包门禁新增「生产零 Web DOM / 零 WebView 审计」，既扫描 Cargo 生产依赖树，也扫描输出打包目录以阻断运行期 `.html`、`.css`、`.js`、`.wasm` 浏览器承载文件泄漏
- [x] CI 接入上述生产零 Web DOM 门禁并全绿，所有改动满足单文件 ≤ 500 行、五层单向依赖与全平台交叉 `clippy` 门禁
