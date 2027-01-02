# 11: 剪贴板 trait 与 EditCommand 快捷键表

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 按 ADR-0016 第 2、3 节提供平台无关的快捷键语义和剪贴板 seam。

**Blocked by:** 06

**Status:** done

- [x] `ironside-core` 定义 `Clipboard` trait，`read_text` 返回 `ClipboardText::Ready(Option<String>)` 或 `ClipboardText::Deferred`（`Deferred` 时宿主稍后以 `Ime::Commit` 送来文本，见 ADR-0016 第 3 节与 ADR-0018 决策 5）；`ironside-engine` 提供内存实现，运行时可注入
- [x] `EditCommand` 表：`(Key, Modifiers)` 到全选、复制、剪切、粘贴、撤销、重做、按词/行移动等；`Modifiers::primary()` 区分 macOS
- [x] 应用可覆盖快捷键表
- [x] 离线测试：macOS 与非 macOS 两套映射、内存剪贴板读写
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/core/src/component/clipboard.rs`：定义 `Clipboard` trait 与 `ClipboardText::{Ready, Deferred}`；`crates/core/src/component/event.rs` 新增 `Modifiers::primary()` / `primary_for(bool)` 并为 `Key`/`Modifiers` 派生 `Hash`。
- `crates/engine/src/runtime/keymap.rs`：实现 `MemoryClipboard`、`EditCommand` 与可覆盖的 `Keymap`（含 macOS 与非 macOS 默认映射及 `bind`/`unbind`），并在 `Runtime` 上暴露 `set_clipboard`/`clipboard`/`set_keymap`/`keymap`。
- 同步更新 `GLOSSARY.md`（补充 **Clipboard**），并顺带修复工单 09 review 中发现的跨键点击重置与 `Runtime` 时钟方法归位。
- 新增离线测试 `crates/engine/tests/clipboard_and_edit_commands.rs`。
