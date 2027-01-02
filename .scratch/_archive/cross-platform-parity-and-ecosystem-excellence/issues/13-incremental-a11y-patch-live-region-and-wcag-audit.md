# 13: 移动端增量无障碍树补丁、`LiveRegion` 语音播报与 WCAG 2.2 AA 自动化审计

**What to build:** 将移动端与鸿蒙无障碍同步升级为受读屏器激活状态门控的增量树补丁协议以消除高频刷新下的全量序列化卡顿，在全六端将 **SemanticKey** 透传为稳定原生无障碍/自动化标识，为提示条、错误消息与 **Approval** 通知提供系统级 `LiveRegion` 语音播报，并在无头测试工具箱与 **Debug Mode** 诊断器中内置可作为 CI 门禁的 WCAG 2.2 AA 自动化无障碍审计。

**Blocked by:** 04: 语义优先无头 UI 端到端测试工具箱（`TestHarness`）与轨迹录播, 12: 六端动态字号（`0.8×–2.0×`）、高对比度偏好响应与轻量/ICU4X 本地化格式

**Status:** resolved

- [x] 移动端与鸿蒙无障碍升级为仅传输新增、变更与移除节点的增量无障碍树补丁；当系统未开启读屏器时零增量维护与零跨语言推送开销
- [x] 全六端将带 **SemanticKey** 的交互与标签节点稳定映射至平台原生标识符（支持屏幕朗读稳定聚焦与跨端 UI 自动化测试）
- [x] 提示条、表单校验错误、加载状态与 **Approval** 新到达通知支持礼貌与强中断两档 `LiveRegion` 语义并在六端触发原生语音播报
- [x] 在无头测试工具箱与 **Debug Mode** 诊断器中内置离线 WCAG 2.2 AA 合规审计器：校验文本与非文本控件对比度（`>= 4.5:1` / `>= 3.0:1`）、可聚焦控件无障碍命名完备性、触控模态最小热区（`>= 44×44 lp`）以及模态弹窗焦点陷阱与关闭归还
- [x] 自动化测试验证增量补丁与全量快照等价性、语音播报事件触发、以及合规审计器对违规界面的准确拦截

## Verification

- 2026-12-27: `cargo test -p ironside-ui --test incremental_a11y_and_wcag --locked` 与 `--features debug`（2/2）全绿，验证读屏器关闭零推送、增量 `A11yTreeUpdateDto` 与全量 `A11ySnapshotDto` 等价、`SemanticKey` 透传、`LiveRegion` 审批语音播报、`WcagAuditor` 与 `TreeDoctor::diagnose_with_wcag` 4 条规则拦截；iOS (`IronsideAccessibility.swift`) 通过 `iphoneos` SDK `swiftc -typecheck`，Android (`IronsideAccessibilityProvider.kt`) 与 HarmonyOS (`IronsideAccessibilityBridge.ets`) 同步接入增量补丁与语音播报。
