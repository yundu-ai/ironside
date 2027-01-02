# 02: iOS 原生上下文编辑菜单、选区放大镜与触觉反馈闭环

**What to build:** 在 iOS 宿主薄壳中完善系统级文本编辑与软键盘交互体验：以独立透明穿透 `UIView` 作为 `UITextInput` 第一响应者并随系统深浅色同步键盘外观（确保地球键与听写键清晰可见且中英/第三方键盘切换稳定）；长按或双击文本选区时通过桥接唤起 iOS 原生 `UIEditMenuInteraction`（复制、剪切、粘贴、全选、撤销，动作统一回流 Rust 引擎执行，不自绘仿冒气泡），并基于引擎实时上报的 `caret_rect` / `selection_rects` 提供光标定位反馈与 `UISelectionFeedbackGenerator` 触觉反馈。

**Blocked by:** 01: 确定性手势仲裁器与分轴滚动物理（Gesture Arena & Axis Locking）

**Status:** done

- [x] 仅在命中具备可编辑语义（`TextInput` / `TextArea`）的节点或其语义祖先时弹起软键盘，点击非输入区域立即收起并释放焦点
- [x] iOS 软键盘在浅色与深色模式下地球键与听写键均清晰可见，切换中/英文及第三方输入法稳定，拼音预编辑下划线、点候选词上屏与回车提交全部正常
- [x] 长按或双击文本选区时唤起原生 `UIEditMenuInteraction`，复制、剪切、粘贴、全选、撤销动作准确回流至 Rust 引擎并同步刷新画面
- [x] 拖动光标或调整选区边界时触发系统标准触觉反馈，光标与选区高亮矩形与真实渲染字形严格对齐
- [x] iOS Swift 宿主通过真实 iPhoneOS SDK `swiftc -typecheck`、真机构建安装及 ABI 符号自检零错误
