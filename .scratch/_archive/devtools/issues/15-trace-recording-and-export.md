# 15: trace 录制与导出

**What to build:** Inspector 或目标应用可以把一段时间内产出的 Debug Event 录制成 `.ironside-trace` 文件，并能导出为 Chrome Trace Event JSON 格式，可以直接用 Perfetto 等工具打开查看。

**Blocked by:** 03

**Status:** done

- [ ] 录制开始/停止期间产生的 Debug Event 全部写入 `.ironside-trace` 文件
- [ ] `.ironside-trace` 可以导出为 Chrome Trace Event JSON
- [ ] 导出的 JSON 文件可以在 Perfetto 等标准工具中打开并正确展示时间线
- [ ] 录制过程对目标应用性能的影响在可接受范围内（不阻塞主循环）
