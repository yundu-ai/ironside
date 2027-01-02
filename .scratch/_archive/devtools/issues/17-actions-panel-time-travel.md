# 17: Actions 面板、时间旅行与离线打开 trace

**What to build:** Inspector 新增 Actions 面板浏览 Action Log；在 Inspector 自己的无头 kernel 副本里按 Revision 粒度回放，实现时间旅行；同时支持离线打开已录制的 `.ironside-trace` 文件进行查看，不需要附着到正在运行的应用。

**Blocked by:** 08, 13, 15

**Status:** done

- [ ] Actions 面板按时间顺序列出 Action Log 中的条目
- [ ] 选择某条 Action 或某个 Revision，可以在 Inspector 自己的无头 kernel 副本里回放到该状态
- [ ] 时间旅行回放不会影响目标应用自身的实际状态
- [ ] 可以离线打开一个 `.ironside-trace` 文件，在 Inspector 里浏览其 Actions、Console 和 Performance 数据，无需附着到运行中的应用
