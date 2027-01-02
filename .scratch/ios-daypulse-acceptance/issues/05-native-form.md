# 05: UIKit 原生表单

**What to build:** 让用户在 New session 的原生标题与分钟控件之间安全切换，确认文字只更新草稿，旧输入不会污染下一次录入。

**Blocked by:** 01

**Status:** ready-for-agent

关联 iOS 专项规格用户故事 6、8、9、11、17。遵循 ADR-0041、0047、0050。

- [ ] 在 01 的真机上通过 UIKit 编辑 Session title。键入 yue 后取消，标题仍为空，未污染撤销历史。确认“阅读📚”后草稿只出现一份完整文本，尚未新增记录。
- [ ] 选中“甲乙丙”的“乙”替换为“中”得到“甲中丙”。验证 Emoji 前后的选区、退格及撤销，原生组词期间不会被宿主同步覆盖。
- [ ] 切换到 Minutes 设为 55 再返回标题，核对输入值、键盘避让、候选窗与焦点。切换字段不触发键盘“完成”或入库。
- [ ] 卸载时释放 EditLease。在宿主同步测试中重挂同一 SemanticKey，输入新值并选中一段，再分别重放旧实例回调和当前实例的旧版本更新。新文本、选区、焦点与记录数保持不变。
- [ ] 归档真机输入观测及迟到更新的回归结果。用公开界面复核重开面板时没有旧实例延迟回填。

## Comments

- 2026-12-31（离线宿主契约已存在，真机项仍待验）：`crates/ui/tests/native_controls_adr0041.rs::remount_same_semantic_key_rejects_stale_mount_instance_and_sequence_and_releases_edit_lease` 已覆盖同一 SemanticKey 重挂、旧实例回调与当前实例旧序号拒绝、卸载释放 EditLease、新文本保留；`crates/ui/src/flagship/tests.rs::daypulse_release_flow_matches_headless_actions` 覆盖标题/分钟原生控件 dispatch、取消预编辑不入库、后台恢复与重开空标题。以上不替代真机 UIKit 组词、键盘避让、候选窗与焦点观察，仍待物理 iPhone 实测。
