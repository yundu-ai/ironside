# 02: 跨端 6 类原生控件规范协议与显式 `.native()` 双轨 API（含回环去重与遮挡保护）

**What to build:** 在核心协议层与标准控件层落地跨桌面与移动统一的 **Native Control Binding** 规范：为 `TextInput`、`NumberInput`、`TextArea`、`DatePicker`、`Select`、`Switch` 六类控件定义强类型跨端属性契约（含键盘类型、回车键类型、数值范围步进、日期呈现模式、主题主色与单调 `sync_revision` 回环去重标识）及双向事件回流载荷；在标准控件 API 暴露显式 `.native()` 链式开关（未声明时默认走 **GPU Renderer** 自绘，声明 `.native()` 时经由 **Native View Island** 挂载并接入自绘浮层遮挡保护），以 Rust Taffy 布局与 Rust `Signal` / **Agent Kernel** 保持唯一真源。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 统一协议覆盖全部 6 类标准原生控件（含密码输入归入 `TextInput` 键盘类型），零平台 SDK 依赖泄漏至核心层
- [x] 6 类控件统一支持显式 `.native()` 链式开关：关闭时输出纯 GPU 绘制图元，开启时向平台宿主同步挂载、几何、圆角与属性更新
- [x] 双向值同步带单调 `sync_revision` 回环去重，确保用户输入回流与外部代码/AI Agent 写入均不引发光标抖动或值覆盖
- [x] 当自绘浮层（对话框、下拉菜单、审批弹窗）与 `.native()` 控件包围盒相交时，自动下发遮挡隐藏指令并在浮层关闭后恢复显示
- [x] 通过 `MockNativeViewHost` 无头单测完整覆盖 6 类控件双轨切换、双向回流、修订号去重与浮层遮挡保护，全工作区 Clippy 零警告

## Verification

- 2026-12-26: 修复 `AppController::render_frame`（刷新纯组件 `Signal` 脏更新）与 `AppController::collect_native_controls`（消费覆盖层栈 `has_modal_overlay()` / `non_modal_overlay_rects()`），验证 `cargo test -p ironside-ui --test native_controls_adr0041 --locked`（5/5）与 `cargo test -p ironside-platform --locked`（78/78）全绿。
