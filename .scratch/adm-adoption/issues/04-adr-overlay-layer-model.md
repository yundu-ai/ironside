# 04: ADR — 覆盖层与层级模型

**What to build:** 写 ADR，定义绝对定位、覆盖层栈（模态对话框、Popover、右键菜单、Tooltip）、锚定定位与边缘翻转、关闭策略（Esc / 点击外部）、焦点锁定与归还，以及覆盖层在 **RenderScene**、**Hit Test**、终端降级与 **Semantic Tree** 中的表现。

**Blocked by:** 01

**Status:** done

- [x] 起草 `docs/adr/0017-overlay-stack-and-layering.md`
- [x] 用户确认 ADR 中的待决问题
- [x] 确认后将 ADR 加入 `apps/web` 文档站 ADR 索引（中英双语）并跑通 web 门禁

## Comments

- 2026-12-16：草案已完成，状态「提议」，等待用户确认。
- 2026-12-16：第一轮评审完成：模态覆盖层自动隐藏原生控件岛、覆盖层限制在窗口内。ADR 已按此修订。等 0015 的待定问题一起确认后改为「已批准」。
- 2026-12-16：ADR 已批准，已加入 `apps/web` 中英双语 ADR 索引，web 门禁通过（4 个 oxlint warning 是 HEAD 上已有的，在本次未改动的文件中）。
