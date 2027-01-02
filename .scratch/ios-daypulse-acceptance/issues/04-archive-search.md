# 04: 自绘搜索框

**What to build:** 让用户在 History 的 Search archive 中通过系统键盘编辑自绘搜索框，只有已确认的查询词才会改变历史筛选。

**Blocked by:** 01、02

**Status:** ready-for-agent

关联 iOS 专项规格用户故事 6、7、8、9。遵循 ADR-0047、0050。

- [ ] 用 01 的真机候选建立能识别的筛选结果。键入拼音 yue 后取消，查询词、结果集和撤销历史均不变。再次组词并确认，结果与已确认词匹配，清空后恢复未筛选总数。
- [ ] 在真机选中“甲乙丙”的“乙”并替换为“中”，得到“甲中丙”。输入桥契约另测光标在末尾、传入范围只覆盖“乙”，结果仍为“甲中丙”。
- [ ] 在非基本多文种平面字符前后验证 UTF-16 与 UTF-8 范围往返、选区和替换。对“阅读📚”退格一次得到“阅读”，撤销恢复原文，组合 Emoji 不得被拆开。
- [ ] 核对搜索、取消和清空均未写入新记录。保存系统输入步骤、实际筛选与选区结果，分别报告输入桥测试和真机观测。

## Comments

- 2026-12-31（离线契约补齐，真机项仍待验）：输入桥契约已覆盖 `mobile_input_gaps.rs::ime_bridge_replaces_middle_cjk_with_caret_at_end_syncs_select_all_and_guards_stale_sequences`（光标在末尾、仅覆盖“乙”的 UTF-16 范围替换为“甲中丙”、陈旧序号与后台回调拒绝）；新增 `crates/core/tests/text_editing_contracts.rs::emoji_backspace_preserves_grapheme_undo_and_utf16_roundtrip` 覆盖“阅读📚”UTF-16/UTF-8 双向转换、退格仅删除完整 Emoji、撤销恢复原文及替换选区撤销；`crates/core/src/text/tests.rs::replace_utf16_range_replaces_middle_cjk_while_caret_at_end_and_handles_surrogates` 同步覆盖代理对往返。以上为无头/公开 API 结果，不替代本工单要求的真机系统键盘拼音取消/确认、筛选结果与观察记录，仍待物理 iPhone 实测。
