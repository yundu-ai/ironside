# 02: 鸿蒙 ArkTS 宿主按职责拆分

**What to build:** 把鸿蒙 ArkTS 宿主从过大的单一文件拆成高内聚模块，分别承载原生控件映射、宿主协调、无障碍回传、原生岛与 OS 能力适配；对外入口与行为保持不变，为节点挂载接入腾出清晰边界。

**Blocked by:** None (can start immediately)

**Status:** done

**Completion:** implemented（拆分完成；物理 API 26 行为复验随 Ticket 06）

关联 ADR-0048 决策 2。Rust 源的 500 行规则不适用于 `.ets`，此处以职责边界与可验证行为为准。

- [x] 鸿蒙 ArkTS 宿主不再由单一超大文件同时承载控件映射、宿主协调与无障碍回传；原生岛与 OS 能力模块同步按职责拆分，对外入口保持兼容。
- [x] 拆分后 `devecocli check arkts` 零错误、`hvigorw assembleHap` 成功，设备上的渲染与触摸行为与拆分前一致（模拟器 API 24 实证；物理 API 26 复验随 Ticket 06）。
- [x] 生产包审计仍为零 ArkWeb / DOM 依赖。

## 验证记录

- 宿主按职责拆分为 `IronsideHostView`、`IronsideHostImeBridge`、`IronsideHostA11yRelay`、`IronsideNativeControl{Model,Overlay,Store}`、`IronsideOs*` 与 ArkUI Island 相关模块；对外入口 `Index.ets` 保持兼容。
- `devecocli check arkts --project platform-shells/harmonyos`：31 个 `.ets` 文件零错误（既有弃用/权限警告）。
- `hvigorw assembleHar` / `assembleHap` 均 `BUILD SUCCESSFUL`；节点路径在 HarmonyOS 模拟器（API 24）完成 Daypulse 渲染、触摸与软键盘验证（物理机 API 26 复验归 Ticket 06）。
