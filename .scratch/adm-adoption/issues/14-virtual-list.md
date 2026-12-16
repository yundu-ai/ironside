# 14: 固定行高虚拟化列表

**Phase:** 阶段 2：滚动与覆盖层（缺口 2、4）

**What to build:** 实现只布局、只绘制可见行的虚拟化列表。

**Blocked by:** 13

**Status:** ready-for-agent

- [ ] 固定行高，按滚动偏移计算可见区间并加少量缓冲行
- [ ] 数据源接口支持上千行与按行稳定 key，行内容更新不重建整个列表
- [ ] 离线测试：10000 行时 **Widget Tree** 只包含可见行，滚动后可见区间正确
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
