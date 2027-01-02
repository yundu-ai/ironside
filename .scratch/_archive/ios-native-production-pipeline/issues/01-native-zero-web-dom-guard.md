# 01: 生产构建零 Web DOM 守卫与纯原生六端口径对齐

**What to build:** 为原生六端生产构建建立自动化零 Web DOM 残留守卫（同时校验移动端最小特性零 `winit` 依赖），并同步对齐能力矩阵与架构文档的纯原生六端口径，确保任何误引入 Web 浏览器端依赖的改动在门禁阶段即被拦截。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 发布与门禁工具新增原生生产目标零 `web-sys`、`wasm-bindgen`、`js-sys` 与 HTML DOM 胶水残留校验并纳入自动化测试
- [x] 移动端最小特性构建校验明确断言零 `winit` 与零 Web 浏览器依赖
- [x] 能力矩阵与核心架构文档统一口径为「纯原生六端渲染，不支持生产 Web 浏览器端」，且不破坏 `wasm32-wasip2` 无头内核与插件沙箱门禁
- [x] 全工作区格式、Clippy 与相关门禁测试全部通过
