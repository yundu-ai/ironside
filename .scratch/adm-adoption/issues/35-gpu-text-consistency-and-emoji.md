# 35: GPU 文本：共享字体注册、测量绘制一致性、彩色 Emoji

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 修复阶段 0 发现的缺口 10 问题。

**Blocked by:** 31

**Status:** ready-for-agent

- [ ] 测量端与绘制端共享字体注册（应用可经宿主注册内置字体）
- [ ] 逻辑/物理字号下中英混排换行一致性测试
- [ ] 彩色 Emoji 以 RGBA 纹理绘制
- [ ] 离线像素/布局测试
- [ ] 浏览器没有系统字体：字体注册 API 必须能在宿主启动后异步注册字体字节（ADR-0018 决策 4）
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
