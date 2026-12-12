# 06: 性能基线与 POC-1 收尾

**What to build:** 贡献者可以运行基准，得到 100 个 Widget 的挂载耗时、单个 Signal 更新后刷新耗时、单次 Event 分发耗时，作为 POC-2/POC-3 的对比基线。并对照 ADR-008 的 POC-1 验证项确认是否通过。

**Blocked by:** 04, 05

**Status:** done

- [x] 基准覆盖三项：100 个 Widget 挂载、单 Signal 更新后刷新、单次 Event 冒泡分发
- [x] 基准结果记录下来（参考量级：挂载与更新 < 1ms，分发 < 0.1ms），不作为 CI 硬门槛
- [x] 对照 ADR-008 POC-1 验证项逐项给出结论：Component trait 可用、WidgetNode 能表达嵌套结构、Signal 更新只重建受影响的 Widget、Event 闭环跑通
- [x] 若结论与 ADR-008 或 ADR-002 有冲突，明确记录冲突点而不是悄悄改写

## Comments

- 基准代码位于 `crates/runtime/ironside-runtime/benches/runtime_baseline.rs`（`cargo bench -p ironside-runtime --bench runtime_baseline --locked`）。
- 实测基线（Darwin arm64, rustc 1.100.1）：100 Widgets 纯 `mount()` median `38.542 us`，单 Signal 更新（`100×500` 批量）median `0.470 us`，单次 5 层 Event 冒泡分发（`100×2000` 批量）median `0.126 us`。
- 完整验收结论、ADR-008 / ADR-002 冲突点及未改动既有 crate 的历史警告清单均已记录于 `.scratch/poc-1-widget-tree-reactive-runtime/report.md`。
