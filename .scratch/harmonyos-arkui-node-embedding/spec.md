# Spec: 鸿蒙 ArkUI 节点嵌入、ohpm HAR 分发与跨端差异化收口

Status: ready-for-agent
ADR: ADR-0048

## Problem Statement

HarmonyOS（HarmonyOS NEXT / OpenHarmony API 12+）初始落地采用声明式 `XComponent` + `OHNativeWindow` + N-API 通道，仅输出 Surface 纹理，无法进入 ArkUI 节点树参与原生布局、裁剪与焦点管理；同时宿主 `.ets` 文件膨胀至千行单体，HAR 仅在工程内本地引用，且缺乏物理真机中文输入法、系统读屏与后台恢复签收证据。

## Solution

按 [ADR-0048](../../docs/adr/0048-harmonyos-arkui-node-embedding-and-cross-platform-focus.md) 推进四项收口：

1. **ArkUI C-API 节点挂载**：通过 `NodeContent` + `ContentSlot` 将原生渲染节点挂入 ArkUI 节点树（API 19+ 使用 `OH_ArkUI_SurfaceHolder`，API 12–18 自动回退声明式 `XComponent`），严守零 ArkWeb / 零 DOM / 零生产动态代码下发红线。
2. **宿主模块化瘦身与双向混合**：将 ArkTS 宿主按职责拆分为 ≤ 600 行高内聚模块，支持 ArkUI 页面/组件作为 Native View Island 反向嵌入。
3. **ohpm HAR 分发与 CLI 收口**：将 `@ironside/shell` HAR 经 ohpm 依赖消费闭环，统一收口至 `is doctor/run/dev/package --target harmonyos`。
4. **物理真机证据签收与参考组对照**：在物理 HarmonyOS NEXT 设备上完成渲染、触摸/滚动、中文九键拼音 IME、系统屏幕朗读、键盘避让与 30s 后台恢复签收（晋升 `Verified`），并在条件齐备时补充 Kuikly / Flutter-OHOS 同机基准。

## Issue Tracker

| 工单 | 状态 | 说明 |
| :--- | :--- | :--- |
| [01-doc-status-consistency](issues/01-doc-status-consistency.md) | `done` | README / FEATURE_MATRIX / Cargo 元数据口径统一 |
| [02-harmonyos-arkts-host-split](issues/02-harmonyos-arkts-host-split.md) | `done` | ArkTS 宿主按职责拆分并过 ≤ 600 行门禁 |
| [03-arkui-node-embedding](issues/03-arkui-node-embedding.md) | `done` | `NodeContent` + `ContentSlot` 节点挂载及 API 12–18 回退落地 |
| [04-ohpm-har-distribution](issues/04-ohpm-har-distribution.md) | `ready-for-human` | 本地 HAR/ohpm 消费与六端模板已闭环；公开 ohpm registry 发布待凭据 |
| [05-harmonyos-cli-unification](issues/05-harmonyos-cli-unification.md) | `done` | `is doctor/run/dev/package --target harmonyos` 收口 |
| [06-harmonyos-device-signoff](issues/06-harmonyos-device-signoff.md) | `done` | 2026-12-31 HUAWEI nova 16 API 26 物理真机签收，矩阵晋升 `Verified` |
| [07-arkui-page-native-island](issues/07-arkui-page-native-island.md) | `ready-for-agent` | 模拟器 API 24 已验；物理 API 26 反向混合复验待补 |
| [08-public-0-6-0-release](issues/08-public-0-6-0-release.md) | `done` | 17 包 `0.6.0` 已发布至 crates.io 并完成仓外干净环境验证 |
| [09-harmonyos-benchmark-reference-arms](issues/09-harmonyos-benchmark-reference-arms.md) | `ready-for-agent` | Kuikly / Flutter-OHOS 同机参考组基准待采集（不阻断平台交付） |
