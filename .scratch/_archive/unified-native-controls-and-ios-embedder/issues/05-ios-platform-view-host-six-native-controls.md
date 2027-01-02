# 05: iOS `PlatformViewHost`（6 类真实 UIKit 原生控件挂载与双向同步）

**What to build:** 落地工业级 iOS **Platform Embedder** 的第 6 个核心模块 `IronsidePlatformViewHost`（`<= 350` 行），作为 iOS 端 **Native View Island** 宿主管理器，按 `IslandId` 动态创建、复用、同步与销毁全部 6 类真实 UIKit 原生控件（`UITextField`、`UITextField(.decimalPad/.numberPad)`、`UITextView`、`UIDatePicker`、`UIButton+UIMenu`、`UISwitch`）；实时同步 Rust Taffy 计算的逻辑 `Rect`、圆角裁剪、品牌主色与系统深浅色；通过 `sync_revision` 消除双向同步回环抖动；实现 GPU 与原生控件之间的双向焦点移交，以及自绘浮层覆盖时的自动隐藏与恢复。

**Blocked by:** 04: 工业级 6+1 模块化 iOS `Platform Embedder` 重构（含键盘曲线动画与系统能力）

**Status:** ready-for-human

- [x] `IronsidePlatformViewHost` 完整支持全部 6 类真实 UIKit 原生控件挂载、属性热更新与组件卸载自动销毁（零内存泄漏）
- [x] 控件几何坐标、圆角裁剪、深浅色与品牌主色随 Rust 布局与主题变化实时对齐，支持滚动容器内同步位移与边界裁剪
- [x] 用户在真原生控件中键入、选择日期/选项或切换开关时实时回流至 Rust 状态；Rust 或 AI Agent 修改状态时带 `sync_revision` 去重同步回 UIKit，无光标跳动
- [x] 触控命中 `.native()` 控件时自动释放 GPU 输入焦点与 **EditLease**，点击岛外 GPU 区域时令原生控件失焦收起键盘；上层自绘弹窗覆盖时自动隐藏不穿帮
- [ ] 通过真实 iPhoneOS SDK 编译与物理 iPhone 17 Pro 实机挂载交互验证（`iPhoneOS` SDK `swiftc -typecheck` 与无头双向协议回归测试已通过；物理 iPhone 17 Pro 实机挂载交互待人工真机签核）

## Verification

- 2026-12-26: `IronsidePlatformViewHost.swift`（340 行）+ `IronsidePlatformViewDtos.swift`（118 行）均通过 `iPhoneOS` SDK `swiftc -typecheck`，且 `native_controls_adr0041` 实证 6 类控件双向事件与浮层遮挡。物理真机交互项保留为 `ready-for-human`。
