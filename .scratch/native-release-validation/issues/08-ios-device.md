# 08: iOS 真机验收

**What to build:** 让 iPhone 用户在触摸和 VoiceOver 下完成记录。

**Blocked by:** 02、04

**Status:** ready-for-agent

[ADR-0049](../../../docs/adr/0049-distributable-starters-and-native-entrypoints.md) 排期　当前优先执行。使用仓内源码构建并签名，从主屏幕普通启动进入 Today。

关联七端原生版本验收规格，用户故事 8、10、11、17。遵循 ADR-0046、ADR-0047。具体步骤与判定见 [iOS 专项规格](../../ios-daypulse-acceptance/spec.md)。

- [ ] 在对应物理设备上安装候选，从重置初态通过系统界面执行 04，核对标题、记录数、总时长和草稿。禁止直接派发 Action 替代系统输入。
- [ ] 检查安全区、键盘避让和候选窗位置，取消组词、删除 Emoji、后台恢复后焦点和选区正确。
- [ ] 启用 VoiceOver。重置后用系统读屏复跑，核对名称、角色、值和焦点，激活提交只产生一条记录。只能朗读不能激活判失败。
- [ ] 按 02 归档配置、脱敏步骤和实际结果，留存供 13 使用的系统轨迹或标明缺测。缺设备只记录待验，不能以模拟器或构建成功签收。

## Comments

设备列表存在已配对物理 iPhone，应用查询时连接被重置。未验收。
