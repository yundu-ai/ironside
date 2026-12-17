# 38: 性能基准：1000 行表格每秒全量刷新

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 建立基准并记录基线。

**Blocked by:** 24, 18

**Status:** done

- [x] 基准：1000 行表格每秒刷新全部行的速度与进度，测增量重绘耗时与 CPU 占用
- [x] 基线数值记录在仓库文档中
- [x] 如超出预算，开新工单优化（实测 349.3 µs/tick、1 Hz CPU 占用 0.0349%，远低于预算，无需额外优化工单）
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
