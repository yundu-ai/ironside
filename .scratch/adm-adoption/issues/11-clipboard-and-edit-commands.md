# 11: 剪贴板 trait 与 EditCommand 快捷键表

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 按 ADR-0016 第 2、3 节提供平台无关的快捷键语义和剪贴板 seam。

**Blocked by:** 06

**Status:** ready-for-agent

- [ ] `ironside-core` 定义 `Clipboard` trait，`read_text` 返回 `ClipboardText::Ready(Option<String>)` 或 `ClipboardText::Deferred`（`Deferred` 时宿主稍后以 `Ime::Commit` 送来文本，见 ADR-0016 第 3 节与 ADR-0018 决策 5）；`ironside-engine` 提供内存实现，运行时可注入
- [ ] `EditCommand` 表：`(Key, Modifiers)` 到全选、复制、剪切、粘贴、撤销、重做、按词/行移动等；`Modifiers::primary()` 区分 macOS
- [ ] 应用可覆盖快捷键表
- [ ] 离线测试：macOS 与非 macOS 两套映射、内存剪贴板读写
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
