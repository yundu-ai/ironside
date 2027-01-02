# 07: Android 恢复与读屏

**What to build:** 让 Android 用户在旋转、系统重建及 TalkBack 下安全完成同一记录。

**Blocked by:** 06

**Status:** ready-for-agent

[ADR-0049](../../../docs/adr/0049-distributable-starters-and-native-entrypoints.md) 排期　随 Android 安装与录入验收后续排期。

关联七端原生版本验收规格，用户故事 7、11。遵循 ADR-0046、ADR-0047。

- [ ] 旋转后已确认草稿仍在，前后台切换不重复写入。
- [ ] 分别在提交前后模拟系统回收进程并重开，按已声明持久化范围核对恢复内容和记录数，保留复现步骤。
- [ ] 启用 TalkBack。重置后用系统读屏复跑，核对名称、角色、值和焦点，激活提交只产生一条记录。只能朗读不能激活判失败。
- [ ] 按 02 归档独立的恢复与辅助技术证据，缺真机或人工步骤未完成时保持待验。
