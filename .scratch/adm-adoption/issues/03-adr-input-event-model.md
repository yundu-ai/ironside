# 03: ADR — 输入事件模型

**What to build:** 写 ADR，定义指针全生命周期（按下/抬起/移动/进入/离开/双击/取消）、滚轮、IME 组字与提交、操作系统拖放、快捷键语义与剪贴板 seam，以及它们从 winit / crossterm / `AppController` 到组件 **Event** 的映射与分发规则。

**Blocked by:** 01

**Status:** done

- [x] 起草 `docs/adr/0016-input-event-model.md`
- [x] 用户确认 ADR 中的待决问题
- [x] 确认后将 ADR 加入 `apps/web` 文档站 ADR 索引（中英双语）并跑通 web 门禁

## Comments

- 2026-12-16：草案已完成，状态「提议」，等待用户确认。
- 2026-12-16：第一轮评审完成，按推荐方案定稿：拖放首版只支持文件、0.5.0 破坏性变更加 `#[non_exhaustive]`、时钟不单独写 ADR。等 0015 的待定问题一起确认后改为「已批准」。
- 2026-12-16：ADR 已批准，已加入 `apps/web` 中英双语 ADR 索引，web 门禁通过（4 个 oxlint warning 是 HEAD 上已有的，在本次未改动的文件中）。
