# 04: 万级变高虚拟化列表与网格（滚动锚定与窗口化语义树）

**What to build:** 交付一等公民高性能虚拟化容器 `VirtualList` 与 `VirtualGrid`，仅实例化当前可视视口及上下超扫缓冲区内的少量活跃子项，使 100,000 条数据的单帧布局与绘制保持 $O(\text{visible})$ 常数级开销；同时支持定高 $O(1)$ 与变高前缀和树 $O(\log N)$ 偏移索引、基于稳定业务 `ItemKey` 的顶部插入滚动锚定与局部状态复用，以及大数据量下的 **Semantic Tree** 与无障碍按需窗口化同步。

**Blocked by:** 01: 确定性手势仲裁器与分轴滚动物理（Gesture Arena & Axis Locking）

**Status:** done

- [x] `VirtualList` 与 `VirtualGrid` 面对 100,000 条定高或变高条目时，仅实例化可视区 + 超扫缓冲区的活跃节点，单帧布局与场景构建耗时与总条目数解耦
- [x] 变高条目首次进入视口测量真实高度后自动更新前缀和索引，后续滚动定位与滚动条比例平滑无抖动
- [x] 当可视区上方动态插入或删除条目时，滚动锚定按稳定业务 `ItemKey` 自动补偿滚动偏移，当前阅读条目在视口内保持静止不跳屏
- [x] 活跃子项的局部 UI 状态按 `(ContainerWidgetId, ItemKey)` 绑定与受控回收，上下快速滚动后不出现状态错位串台
- [x] **Semantic Tree** 对虚拟化容器输出 `total_count`、`visible_range` 与 `ScrollToIndex`/`ScrollBy` 语义 `Action`，无障碍树仅同步可视窗口条目与边界哨兵节点，避免十万节点全量序列化卡顿
- [x] 无头基准与行为测试验证万级条目常数级实例化、变高锚定精度与窗口化语义查询，全工作区测试与跨平台 Clippy 零警告
