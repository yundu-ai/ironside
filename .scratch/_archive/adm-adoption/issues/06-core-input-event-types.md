# 06: ironside-core 输入事件类型扩展

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 按 ADR-0016 第 1 节扩展 `ironside-core` 的事件纯数据类型，并修好全部调用点。只改类型和映射，不改分发行为。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] `PointerEvent` 增加 `kind`、`pointer_type`、`pointer_id`、`click_count`、`modifiers`，保留 `button`
- [x] 新增 `Event::Wheel`、`Event::Ime`、`Event::ExternalDrop`，以及 `ScrollDelta`、`ImeEvent`、`DropPayload`（`Files(Vec<DroppedFile>)`，`DroppedFile` 含 `name`、可选 `path`、可选 `size`、宿主分配的 `handle`；`Url`/`Text` 变体只保留不实现，见 ADR-0018 决策 5）
- [x] `Key` 增加 `Delete`、`Home`、`End`、`PageUp`、`PageDown`、`Insert`、`Space`、`F(u8)`
- [x] `Event`、`Key`、`PointerEventKind`、`DropPayload` 加 `#[non_exhaustive]`
- [x] 现有宿主（桌面、终端、`AppController`）构造 `PointerEvent` 的地方改为 `kind: Down`，行为不变
- [x] 离线测试：新类型的构造、`target_widget_id` 与现有测试全部通过
- [x] GLOSSARY 更新相关术语
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- 扩展 `crates/core/src/component/event.rs` 并补充单元测试 `crates/core/src/component/event_tests.rs`。
- 在 `ironside-core`、`ironside-engine::runtime` 与 `ironside-ui` 重新导出新增事件类型，更新全部现有宿主与测试调用点使用 `PointerEvent::down(...)`，分发行为保持不变。
- 在 `GLOSSARY.md` 补充 **Pointer Capture**、**IME**、**ExternalDrop** 术语。
