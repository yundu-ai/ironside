# 07: ArkUI 页面作为 Ironside Native Island 双向混合

**What to build:** 鸿蒙侧实现反向混合：在 Ironside 应用的指定区域嵌入真实 ArkUI 页面或组件作为 Native Island，与 Ironside 自绘内容同屏共存，并在物理设备上验证焦点、遮挡、生命周期与无障碍动作回传；同时确认「ArkUI 应用嵌 Ironside HAR」方向由 ohpm 分发覆盖。

**Blocked by:** 03（鸿蒙主嵌入改为 ArkUI NodeContent/ContentSlot 节点挂载）

**Status:** ready-for-agent

**Completion:** implemented（模拟器 API 24 验证；物理 API 26 复验随 Ticket 06）

关联 ADR-0048 决策 4。延续 ADR-0035 / ADR-0041 的 Native View Island 语义，保持零 ArkWeb / DOM。

- [x] 在 Ironside 应用中指定区域嵌入真实 ArkUI 页面/组件作为 Native Island，同一窗口内与 Ironside 自绘内容共存并可交互（模拟器 API 24 实证；物理 API 26 复验随 Ticket 06）。
- [x] 验证焦点切换、遮挡/层级、前后台与销毁重建生命周期以及无障碍动作回传；非鸿蒙目标的 Native Island 行为不回退。
- [x] 示例应用可演示双向混合，生产包审计保持零 ArkWeb / DOM。

## 验证记录

- 新增 `IronsideArkUiIslandHost` / `IronsideArkUiIslandFrame`（`@BuilderParam` 真实 ArkUI 容器 + 裁剪/阴影/焦点/无障碍属性）/ `IronsideArkUiIslandDemoPanel`（ArkUI 原生 `Button/TextInput/List/Toggle`），通过 `zIndex` 与现有 overlay 分层，并把 `selection_changed` / `switch_toggled` / `text_changed` 与 `a11y_action` 回传到引擎（`dispatchNativeControlEventJson` / `dispatchA11yActionJson`）。
- 模拟器（API 24）实证：Island 与 GPU Daypulse 同屏（`evidence/arkui-island-coexist.jpeg`）；点击 Island `My shelf` 触发 `selection_changed rc=1` 驱动 GPU 切页；点击无障碍动作触发 `a11y daypulse/today/recap rc=0` 切换周报（`evidence/arkui-island-a11y-action.jpeg`）；`TextInput` 聚焦/输入 `shelf`/点 GPU 边缘失焦关闭键盘、前后台 suspend/resume 保留状态；关闭面板后 GPU 触摸恢复。
- 默认 `arkUiIslandEnabled=false` opt-in，未改共享 Rust；`embedMode:'surface'` 回退路径下 Island 叠加与事件回传同样通过；`devecocli check arkts` 31 文件零错误，`hvigorw assembleHap` 成功，HAP 零 ArkWeb/DOM。物理机 API 26 复验并入 Ticket 06。
