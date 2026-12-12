# 06: 性能基线与 POC-1 收尾

**What to build:** 贡献者可以运行基准，得到 100 个 Widget 的挂载耗时、单个 Signal 更新后刷新耗时、单次 Event 分发耗时，作为 POC-2/POC-3 的对比基线。并对照 ADR-008 的 POC-1 验证项确认是否通过。

**Blocked by:** 04, 05

**Status:** ready-for-agent

- [ ] 基准覆盖三项：100 个 Widget 挂载、单 Signal 更新后刷新、单次 Event 冒泡分发
- [ ] 基准结果记录下来（参考量级：挂载与更新 < 1ms，分发 < 0.1ms），不作为 CI 硬门槛
- [ ] 对照 ADR-008 POC-1 验证项逐项给出结论：Component trait 可用、WidgetNode 能表达嵌套结构、Signal 更新只重建受影响的 Widget、Event 闭环跑通
- [ ] 若结论与 ADR-008 或 ADR-002 有冲突，明确记录冲突点而不是悄悄改写
