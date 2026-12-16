# 30: Style：分边边框、分角圆角、阴影、渐变、Grid 布局

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 补齐盒模型视觉与 Grid 布局，并实现 GPU 渲染与终端降级。

**Blocked by:** 15

**Status:** ready-for-agent

- [ ] 分边边框、分角圆角、阴影、线性渐变
- [ ] Grid 布局映射到 Taffy
- [ ] **RenderScene** 扩展、GPU 着色与终端降级（ADR-005）
- [ ] 离线测试断言 **RenderScene** 与终端 **CellBuffer**
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
