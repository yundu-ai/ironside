# 06: ironside-core 输入事件类型扩展

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 按 ADR-0016 第 1 节扩展 `ironside-core` 的事件纯数据类型，并修好全部调用点。只改类型和映射，不改分发行为。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] `PointerEvent` 增加 `kind`、`pointer_type`、`pointer_id`、`click_count`、`modifiers`，保留 `button`
- [ ] 新增 `Event::Wheel`、`Event::Ime`、`Event::ExternalDrop`，以及 `ScrollDelta`、`ImeEvent`、`DropPayload`（`Files(Vec<DroppedFile>)`，`DroppedFile` 含 `name`、可选 `path`、可选 `size`、宿主分配的 `handle`；`Url`/`Text` 变体只保留不实现，见 ADR-0018 决策 5）
- [ ] `Key` 增加 `Delete`、`Home`、`End`、`PageUp`、`PageDown`、`Insert`、`Space`、`F(u8)`
- [ ] `Event`、`Key`、`PointerEventKind`、`DropPayload` 加 `#[non_exhaustive]`
- [ ] 现有宿主（桌面、终端、`AppController`）构造 `PointerEvent` 的地方改为 `kind: Down`，行为不变
- [ ] 离线测试：新类型的构造、`target_widget_id` 与现有测试全部通过
- [ ] GLOSSARY 更新相关术语
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
