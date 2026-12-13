# POC-5：Mobile & HarmonyOS Host（Android / iOS / HarmonyOS）

**Status:** ready-for-agent

---

## 问题陈述

桌面应用由进程自身创建窗口并主导事件循环，而 **Android**、**iOS** 与 **HarmonyOS** 均由操作系统自带的原生应用壳（Kotlin / Swift / ArkTS）托管进程生命周期，并在前台动态授予一块屏幕 **Surface**、在应用切入后台或锁屏时随时销毁 **Surface**。

如果三个移动端/鸿蒙平台各自直接拼接 **Runtime**、**Layout Tree**、**SceneBuilder** 与 **GPU Renderer** 的内部接口，很快会演化出三套不一致的生命周期调用顺序与平台专属崩溃，也无法验证“同一份 Rust 业务组件（例如 Todo List）无需改写即可运行在手机与鸿蒙上”的跨平台目标。

## 解决方案

设计并实现一套面向所有外部原生应用壳的统一生命周期边界 **AppController**，并在此协议之上提供 Android、iOS 与 HarmonyOS 三端最小原生薄壳模板：

1. 将 **Runtime**、**Layout Tree**、**SceneBuilder** 与 **GPU Renderer** 的协同细节收口到极简的 **AppController**（仅暴露 7 个受控动作：启动、绑定画布、通知尺寸与倍率变化、注入触摸事件、注入键盘事件、渲染一帧、切后台释放画布与切前台恢复）。
2. 将移动端单指触摸（按下、移动、抬起、取消）按物理坐标除以 `scale_factor` 换算为逻辑坐标后，经 **Hit Test** 统一映射为 POC-1 已有的 `PointerEvent`，使现有业务组件零改动响应触控。
3. 为 Android（Kotlin + JNI / `android-activity`）、iOS（Swift / UIKit + C-FFI）与 HarmonyOS（ArkTS `XComponent` + N-API）提供按 **AppController** 转发的最小薄壳工程模板与构建说明；在缺乏本地移动/鸿蒙 SDK 的情况下，通过无头 **AppController** 全生命周期自动化契约测试与可用 CI 交叉编译校验把守质量，并透明标注真机待验项。

## User Stories

1. 作为移动/鸿蒙集成开发者，我希望所有原生壳只需对接唯一入口 **AppController** 的 7 个明确动作，而不需要理解内部 **Runtime**、**Layout Tree** 或 **RenderScene** 的编排细节，以便把各端胶水代码压缩到最薄。
2. 作为应用开发者，我希望同一份平台无关的 Rust 组件（包括 Todo List 共享组件）直接传入 **AppController** 启动即可运行，无需为 Android、iOS 或 HarmonyOS 编写条件分支业务代码。
3. 作为手机用户，我希望应用启动并获得系统屏幕 **Surface** 后，界面立刻按当前屏幕分辨率与 `scale_factor` 完成首帧布局并正确渲染。
4. 作为手机用户，我希望旋转屏幕（竖屏切横屏）、展开折叠屏或触发分屏缩放时，原生壳仅通知最新宽高与倍率，界面即平滑重新布局并重绘。
5. 作为手机用户，我希望单指点击按钮、勾选待办项或切换筛选标签时，屏幕物理触控坐标自动换算为逻辑坐标并经 **Hit Test** 映射为 `PointerEvent`，触发与桌面点击完全一致的组件交互闭环。
6. 作为手机用户，我希望触摸操作被系统手势打断触发取消（Cancel）时，交互状态能安全收尾而不卡死或报错。
7. 作为手机用户，我希望通过软键盘或外接键盘输入字符、退格与回车时，按键经 **AppController** 路由到当前聚焦 **Widget** 并驱动界面更新。
8. 作为手机用户，我希望将应用切入后台、锁屏或接听电话时，**AppController** 安全释放 GPU **Surface** 与交换链资源（避免系统强杀或 GPU 报错），同时完整保留内存中的 **Widget Tree** 与全部 **Signal** 状态。
9. 作为手机用户，我希望重新把应用切回前台并拿到新 **Surface** 时，**AppController** 自动重建渲染目标并全量重绘，之前填写和勾选的待办状态毫发无损。
10. 作为框架维护者，我希望 **AppController** 对非法调用顺序（如未绑定 **Surface** 时请求渲染一帧、重复释放画布、重复绑定新画布）具备确定、安全的容错或清晰错误返回，不会因宿主系统回调乱序而 panic 闪退。
11. 作为 Android 集成开发者，我希望仓库内有一份最小 Android 原生薄壳模板与 JNI / `ANativeWindow` 桥接适配层，清晰演示如何把系统生命周期与触摸转发给 **AppController**。
12. 作为 iOS 集成开发者，我希望仓库内有一份最小 iOS Swift / UIKit 薄壳模板与 C-FFI（`extern "C"` 及头文件）桥接层，清晰演示如何将 `CAMetalLayer` 与触摸转发给 **AppController**。
13. 作为 HarmonyOS 集成开发者，我希望仓库内有一份最小 ArkTS `XComponent` 薄壳模板与 N-API / `OHNativeWindow` 桥接适配层，清晰演示如何将鸿蒙生命周期与触摸转发给 **AppController**。
14. 作为框架开发者，我希望在没有实体手机和移动 SDK 的开发机与 CI 上，也能通过无头画布驱动 **AppController** 跑完“启动 → 绑画布 → 旋转缩放 → 单指点击改状态 → 渲染像素断言 → 切后台释放 → 切前台恢复状态仍在”的完整自动化测试。
15. 作为跨端维护者，我希望在 GitHub Actions 可用 runner 上持续校验可安装的移动交叉编译目标能通过类型检查，且在验收报告中如实区分“已自动化验证项”与“待真机/SDK 环境实测项”。

## 实现决策

- **统一 AppController 状态机（ADR-0011）**：在平台/运行时桥接层建立 **AppController**，内部封装已有的 **Runtime**、**Layout Tree**、**SceneBuilder** 与 **GPU Renderer**，清晰划分 `Uninitialized / StartedNoSurface / Active / Paused` 生命周期状态；仅对外暴露 7 个受控动作（`start`、`attach_surface`、`resize`、`on_touch`、`on_key`、`render_frame`、`detach_surface` / `resume_surface`）。切后台仅释放渲染目标并进入 `Paused`，**Widget Tree** 与 **Signal** 保持存活。
- **单指触摸映射（ADR-0011）**：POC-5 定义平台无关的触摸阶段枚举（`Down / Move / Up / Cancel`），将单指触摸按当前 `scale_factor` 换算为逻辑坐标，经 **Hit Test** 定位目标 **Widget** 并转换为现有 `PointerEvent`（同时配合最小焦点管理）；未命中节点或无画布时安全忽略不崩溃。
- **三端薄壳与 FFI 边界**：
  - Android 侧通过 JNI / `android-activity` 对接 `ANativeWindow` 并转发给 **AppController**；
  - iOS 侧暴露稳定 C-FFI 句柄函数与头文件，由 Swift / UIKit 壳传入 `CAMetalLayer` 与触摸事件；
  - HarmonyOS 侧通过 N-API 适配 ArkTS `XComponent` 回调与 `OHNativeWindow`，统一转发给 **AppController**。
- **诚实的无本地 SDK 验证策略**：自动化质量把关以无头 **AppController** 生命周期与像素回归测试为主轴，配合三端 FFI 签名/模板检查与 CI 可达交叉目标 `cargo check`；所有依赖真实 Xcode / Android NDK / HarmonyOS DevEco SDK 与真机的视觉与触控体验在验收报告中显式标记待验。

## 测试决策

- **什么构成好测试**：仅通过 **AppController** 的 7 个公开动作驱动完整移动生命周期，验证外部可观察状态与离屏像素结果——包含启动无画布防御、首帧挂载渲染、旋转/倍率变更重布局、单指触摸命中驱动共享 Todo List 状态变化与重绘、切后台释放画布后切前台完整保留状态且恢复画面、以及乱序回调不 panic；不测底层 FFI 指针内部实现。
- **被测模块与测试 Seam（已确认）**：
  - **单一高层测试 Seam**：**AppController** 公开生命周期入口（注入无头离屏画布驱动），挂载共享 Todo List 组件跑完整个移动端前后台闭环；三端薄壳模板另配构建/符号契约与 CI 交叉检查校验。
- **已有测试先例**：与 POC-3 无头离屏测试共用同一离屏渲染断言模式，确保在标准 macOS / Linux runner 上零 SDK 依赖即可稳定执行。

## Out of Scope

- 多指手势（双指缩放、旋转）、惯性滚动物理引擎与下拉刷新
- 移动端系统权限与硬件能力封装（相机、定位、推送、蓝牙等，留待插件体系扩展）
- Google Play / App Store / 华为应用市场签名打包与商店发布自动化
- 三端完整原生控件桥接库（原生输入框/列表/导航栏等留待后续阶段）

## 补充说明

- 本阶段属于 `ADR-008` 的 `P1` 高风险验证项，需在 POC-3 完成（**GPU Renderer** 与 **Surface** 重建接口稳定）后再拆解细化执行工单。
- 受限于单机无 Xcode / Android SDK / HarmonyOS DevEco 环境，验收报告将严格区分“本机与 CI 已通过项”与“待真机 SDK 补充验收项”。
