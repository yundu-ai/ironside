# 44: 浏览器示例与构建脚本

**Phase:** wasm 支持（ADR-0018）

**What to build:** 用 `wasm-bindgen-cli` 加一个最小的静态 HTML 页面构建浏览器示例，不引入 trunk 或 wasm-pack（ADR-0018 已定事项 4）。

**Blocked by:** 43, 35

**Status:** ready-for-agent

- [ ] 示例页面只包含一个 `<canvas>` 和加载脚本
- [ ] 运行时按需下载子集化的 OFL 许可中文字体，不放进仓库（已定事项 6）
- [ ] 文档写明构建与本地预览命令
- [ ] 手动验收：中文输入、粘贴、拖入文件或 URL、主题切换
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy 与 ADR-0018 的 wasm clippy，0 warning）

## Comments
