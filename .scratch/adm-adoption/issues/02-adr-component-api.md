# 02: ADR — 应用开发者组件 API 与控件库归属

**What to build:** 写 ADR，决定控件库放在哪一层、控件与 **Semantic Tree** 的关系、是否引入声明式宏，以及高频状态推送如何进入 **Agent Kernel**。

**Blocked by:** 01

**Status:** done

- [x] 起草 `docs/adr/0015-app-component-api-and-controls-ownership.md`
- [x] 用户确认 ADR 中的待决问题
- [x] 确认后将 ADR 加入 `apps/web` 文档站 ADR 索引（中英双语）并跑通 web 门禁

## Comments

- 2026-12-16：草案已完成，状态「提议」，等待用户确认。
- 2026-12-16：第一轮评审完成：新建第 4 层 crate、提供宏、纯组件界面可观测、高频推送用「不审计 Action」。ADR 已按此修订。仍待定：crate 名称、宏的实现形式。
- 2026-12-16：ADR 已批准，已加入 `apps/web` 中英双语 ADR 索引，web 门禁通过（4 个 oxlint warning 是 HEAD 上已有的，在本次未改动的文件中）。
