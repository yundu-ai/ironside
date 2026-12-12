# 04: 重建时保持 Widget 身份、卸载与变化通知

**What to build:** 父 Widget 重建时，位置与类型未变的子 Widget 保留原 WidgetId；带 key 的同级子节点重排后仍保留身份。被移除的 Widget（包括随父 Widget 级联移除的）调用卸载钩子，释放其依赖登记，之后相关 Signal 写入不再引发任何工作。外部可以订阅每次刷新后发生变化的 WidgetId 集合（新增、移除、重建），供将来的 Layout/Renderer 增量处理。

**Blocked by:** 03

**Status:** ready-for-agent

- [ ] 父 Widget 重建时，按（有 key 用 key，否则用位置）+ 类型对齐子节点，匹配者保留 WidgetId
- [ ] 带 key 的子节点重排后保留原 WidgetId，且不触发其卸载/重新挂载
- [ ] 不再出现的 Widget 被卸载：调用卸载钩子，其子孙也级联卸载
- [ ] 被卸载 Widget 的依赖登记被释放，之后写入相关 Signal 不会重建也不报错
- [ ] Runtime 能显式卸载根 Component，卸载全部 Widget
- [ ] 外部可订阅刷新后的变化通知，内容为本次新增、移除、重建的 WidgetId；无变化时不通知
- [ ] 以上场景都通过 Runtime seam 的集成测试覆盖
