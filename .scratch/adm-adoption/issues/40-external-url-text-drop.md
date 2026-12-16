# 40: 外部拖入 URL 与文本（平台原生）

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 实现 ADR-0016 保留的 `DropPayload::Url`/`Text`（缺口 D）。

**Blocked by:** 10

**Status:** ready-for-agent

- [ ] macOS `NSDraggingDestination`、Windows `IDropTarget`、Linux XDND/Wayland
- [ ] 若需新增外部依赖先停下询问
- [ ] 三目标交叉 clippy 通过；macOS 手动验证
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
