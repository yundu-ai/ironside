# 22: 进度条、分段进度条与环形进度

**Phase:** 阶段 3：控件库（缺口 5）

**What to build:** 实现进度类控件。

**Blocked by:** 07, 19

**Status:** ready-for-agent

- [ ] 线性 Progress（确定/不确定）、分段进度条（多段不同完成度）、环形进度
- [ ] `SemanticRole::Progress`/`Meter` 适配与终端降级
- [ ] 离线测试：断言 **RenderScene** 中各段几何
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
