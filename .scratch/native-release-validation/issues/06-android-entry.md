# 06: Android 安装与录入

**What to build:** 让 Android 用户从安装包首次启动 Daypulse 并通过触摸完成录入。

**Blocked by:** 02、04

**Status:** ready-for-agent

[ADR-0049](../../../docs/adr/0049-distributable-starters-and-native-entrypoints.md) 排期　后续排期。恢复时先核对工具链诊断、ARM64 安装和图标默认启动。

关联七端原生版本验收规格，用户故事 6、10、17。遵循 ADR-0046、ADR-0047。

- [ ] 在对应物理设备上安装候选，从重置初态通过系统界面执行 04，核对标题、记录数、总时长和草稿。禁止直接派发 Action 替代系统输入。
- [ ] 核实滚动锚点、软键盘避让、命中和前后台切换。取消拼音组词不落库，Emoji 删除不残留半个字素，恢复标题后可提交。
- [ ] 按 02 归档配置、脱敏步骤和实际结果，留存供 13 使用的系统轨迹或标明缺测。缺设备只记录待验，不能以模拟器或构建成功签收。

## Comments

本机未找到 adb 或默认 Android SDK，尚未执行安装。
