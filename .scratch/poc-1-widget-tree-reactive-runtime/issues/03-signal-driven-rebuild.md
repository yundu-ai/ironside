# 03: Signal 变化只重建受影响的 Widget

**What to build:** Component 在构建时读取 Signal，Runtime 通过 Adapter 自动把这些 Signal 登记为该 Widget 的依赖。Signal 写入后依赖它的 Widget 被标为待重建；调用方显式刷新 Runtime 时，只有这些 Widget 重建，Widget Tree 快照反映新值，未依赖该 Signal 的 Widget 不重建。

**Blocked by:** 01, 02

**Status:** done

- [x] 构建期间读取的 Signal 自动成为该 Widget 的依赖，无需手写依赖列表
- [x] Signal 写入后刷新，依赖它的 Widget 重建，快照内容更新
- [x] 未依赖该 Signal 的 Widget 不重建（由测试 Component 自带的构建次数计数器观察）
- [x] 刷新前对同一或多个 Signal 的多次写入，每个受影响 Widget 只重建一次
- [x] 重建时依赖集合重新计算：条件分支不再读取的 Signal 之后变化不再触发重建
- [x] 写入 Signal 不会立即重建，只在刷新时发生
- [x] 同一进程中多个 Runtime 互不干扰
- [x] 以上场景都通过 Runtime seam 的集成测试覆盖，不断言内部依赖表或脏集合

## Comments

- 已在提交 `8a94c1c` 完成，10 项 Runtime 集成测试通过，双轴 code-review 问题已全部修复。
