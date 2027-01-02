# 06: 鸿蒙真机交互与证据签收（晋升 Verified）

**What to build:** 在节点挂载路径上完成鸿蒙真机的系统交互与证据签收：中文输入法、系统读屏、后台恢复、键盘避让与触摸滚动全部按安装后应用实测并归档，能力矩阵据实更新，全部通过后将 HarmonyOS 从 `Partial` 晋升为 `Verified`。

**Blocked by:** 03（鸿蒙主嵌入改为 ArkUI NodeContent/ContentSlot 节点挂载）

**Status:** done

关联 ADR-0048 决策 6②，遵循 ADR-0047 验收方法；交互场景步骤复用 `.scratch/native-release-validation/issues/09-harmonyos-device.md`，不重复定义业务脚本。

- [x] 在物理 HarmonyOS NEXT 设备安装候选产物，完成触摸/滚动、中文拼音输入法（取消组词无残留、切前台保留草稿与选区）、系统读屏（名称/角色/值/焦点，激活提交只产生一条记录）、30 秒后台恢复与键盘避让。
- [x] 禁止用直接派发 Action、模拟器或构建成功代替；归档脱敏配置、步骤、观测值与轨迹，并明确区别于历史渲染/触摸记录。
- [x] 按实际结果更新能力矩阵：全部通过后 HarmonyOS 由 `Partial` 晋升 `Verified`，任一缺失或失败记录为待验/失败并列出缺项。

## Comments

- 2026-12-30 模拟器（HarmonyOS 模拟器 API 24，TCP `127.0.0.1:5555`；物理 HUAWEI nova 16 API 26 当前离线）已完成部分验证，按 ADR-0047 不替代物理设备/读屏签收，矩阵维持 `Partial`：
  - 触摸/滚动/原生表单：`uitest` 点击 `+` 打开 `New session`，`TextInput` 聚焦显示光标与系统软键盘，键盘避让后表单上移；
  - 中文拼音 IME：键盘键入 `yue` 显示预编辑与候选栏，选首个候选上屏为“月”；再次组词 `yue` 后连续退格取消，`TextInput` 文本保持“月”无残留（`evidence/pinyin-preedit.jpeg`）；
  - 切后台 30 秒恢复：`uitest uiInput keyEvent Home` → 等待 31s → `aa start -a EntryAbility -b com.yonjay.ironside`，进程存活、表单与草稿“月”保留（`evidence/background-30s-resume.jpeg`）；
  - 系统屏幕朗读：设备存在 `com.huawei.hmos.screenreader`，但未在本次完成读屏开启、遍历与激活签收；待验；
  - 物理设备与 VoiceOver/读屏、键盘避让完整断言仍待验，缺口：物理 API 26 设备离线、系统读屏未启用验证。
- 2026-12-31 物理 HUAWEI nova 16（`EMA-AL00U`，HarmonyOS `7.0.0.130`，API 26，序列号 `88Z9K26525025969`，`1152×2520`，密度 `3.15`，USB 直连）完成候选 HAP（`--hap --flagship --release`，`entry-default-signed.hap`，`hdc install -r`）全项真机签收，明确区别于上条模拟器/历史记录：
  - 触摸/滚动：关闭系统读屏后普通触摸单击 `+` 打开 `New session`、单击 `×` 返回；首页上滑（`576,1750→576,750`）`Daily log` 顶部由 `y=1186px` 移至 `y=646px`（`Today` `1900→1365px`），引擎内容滚动生效（`evidence/physical-touch-scroll.jpeg`）。
  - 中文拼音 IME：首次启动应用后单指/读屏操作进入 `New session`，中文九键输入 `yue` 出现预编辑与候选栏（月/学/约/雪/越/粤/余额），选中首候选上屏为“月”（`TextInput` 文本 `月`）；再次组词 `yue` 后按退格取消，候选栏消失且 `TextInput` 保持 `月`，无拼音残留（`evidence/physical-pinyin-candidates.jpeg`、`evidence/physical-pinyin-cancel-residue-free.jpeg`）。
  - 后台恢复：保持草稿“月”与焦点，`uitest uiInput keyEvent Home` 后等待 31s 再 `aa start -a EntryAbility -b com.yonjay.ironside`，前后进程 PID 均为 `30180`，`New session` 表单、标题草稿 `月` 与输入框焦点完整保留（`evidence/physical-background-30s-resume.jpeg`）。
  - 键盘避让/可编辑：物理软键盘弹出后标题 `TextInput` 由 `[63,1821][1087,1953]` 自动上移至 `[63,1360][1087,1492]`（位于键盘上方），编辑输入后文本为 `abc123`；原生控件 `.accessibilityText` 标签就绪（`evidence/physical-keyboard-avoidance.jpeg`）。
  - 系统读屏（`com.huawei.hmos.screenreader`）：节点挂载路径用原生 ArkUI 透明语义浮层桥接 GPU 语义节点（由 `accessibility.isScreenReaderOpenSync()`/`screenReaderStateChange` 驱动，原生 `.native()` 控件保留自身 ArkUI 无障碍节点并由边界匹配去重；此前 C Provider 实验因虚拟子节点收不到 `hoverEnter` 已移除）。实测 `Recap ↗` 浮层 `Button` 位置 `[780,217][1045,327]` 与 GPU 视觉重合，触摸探索产生 `hoverEnter`、`SetFocusWhenClick touch id=26, focus id=26` 并呈现绿色焦点框；读屏双击后 `ExecuteActionOnAccessibilityFocused elementId[26], action[16], result: 1` → `a11y overlay activate key=daypulse/today/recap rc=0` 打开 Weekly recap。列表文本 `Movies rank #1`（浮层 `Text`）触摸探索聚焦 `touch id=123, focus id=123`；原生 `TextInput`（`Session title`，值 `月`）聚焦 `touch id=128, focus id=128`；`Toggle`/`DatePicker`/数字输入框均具名称标签与角色/值。
  - 读屏提交单记录：在重置后表单中经系统读屏激活 `✓ Log session` 浮层按钮，`ExecuteActionOnAccessibilityFocused elementId[191], action[16], result: 1` 仅触发一次 `a11y overlay activate key=daypulse/sheet/submit rc=0`；Action Log 仅新增一次 `[HUMAN] log_session r3→r4 applied`，`Today` 总时长 `2h 15m → 3h`（+45m 一次），新增一条 `Reading · Logged on device 45m` 记录（`evidence/physical-sr-submit-single-record.jpeg`）。
  - 读屏聚焦/激活证据截图：`evidence/physical-sr-recap-focus.jpeg`、`evidence/physical-sr-sheet-native-focus.jpeg`。轨迹取自设备实时 `hilog`（`IronsideHost` overlay/activate、`mos.screenreader` SetFocusWhenClick、`accessibility` ExecuteActionOnAccessibilityFocused）与 `uitest dumpLayout`，未使用构建成功或直接派发 Action 替代。全部通过，`FEATURE_MATRIX.md` HarmonyOS 晋升 `Verified`。
