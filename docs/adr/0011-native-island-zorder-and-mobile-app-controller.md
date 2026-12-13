# 0011: Native View Island 层级焦点契约与移动/鸿蒙统一 AppController 边界

面向高风险的 POC-4（桌面原生控件混排）与 POC-5（Android / iOS / HarmonyOS 宿主），我们提前固定两项跨操作系统边界契约：**Native View Island** 在 Z-order 上固定浮于 **GPU Renderer** 画布之上且聚焦时独占键盘/输入法；所有移动与鸿蒙原生外壳通过统一的 **AppController** 与 Rust 核心交互。

## 决策细节

1. **Native View Island 层级与焦点契约（POC-4）**：
   - **层级限制**：原生平台子视图（macOS `NSView`、Windows Win32 子窗口、Linux 原生嵌入视图）固定位于 GPU 自绘层之上，框架不承诺 GPU 自绘内容覆盖原生控件岛。
   - **坐标同步**：布局完成后由 **Platform Host** 按 **Computed Geometry** 同步原生视图的矩形位置与尺寸（随窗口缩放实时更新）。
   - **焦点边界**：原生控件岛获得焦点时，键盘与 IME 输入由操作系统原生控件独占消费，不冒泡至 Rust **Runtime** 快捷键；用户点击原生区域之外的 GPU 画布时，宿主主动令原生控件失焦并将焦点归还 Rust **Runtime**。
2. **移动与鸿蒙统一 AppController 边界（POC-5）**：
   - Rust 核心向外部原生壳暴露极简的 **AppController** 生命周期入口（7 个受控动作：初始化启动、绑定 **Surface**、通知尺寸与 `scale_factor` 变化、注入输入事件、请求渲染一帧、切后台释放 **Surface**、切前台恢复）。
   - Android（Kotlin + JNI / `android-activity`）、iOS（Swift + UIKit + C-FFI）、HarmonyOS（ArkTS + `XComponent` + N-API）三端原生壳均仅做薄层转发，不直接操纵内部 **Runtime**、**Layout Engine** 或 **Renderer** 状态。
   - POC-5 首批交互将单指触摸（按下 / 移动 / 抬起 / 取消）统一映射为现有 `PointerEvent`，多指手势与惯性滚动留待后续阶段。

## Considered Options

- **尝试把 GPU 弹窗离屏合成盖在原生控件之上**：视觉自由度更高。放弃原因：需要跨三端系统私有合成器接口或离屏截图转发，复杂度极高且在输入法候选框/系统辅助功能上极易失真。
- **Android / iOS / HarmonyOS 各自直接调用零散 Rust 模块**：短期少一层抽象。放弃原因：三端容易各自形成不同的生命周期顺序与线程假设，后台 Surface 丢失恢复极易出现平台专属崩溃。

## Consequences

- 应用设计在需要原生输入框/视频/地图等能力时，须将其视作顶层隔离区域规划界面，避免把 GPU 自绘弹出层叠放于其上。
- 在单台 macOS 开发机与无真机 SDK 环境下，三端原生外壳仍可通过 **AppController** 契约测试与对应平台 CI 编译校验保持接口同步，真机视觉与输入法体验在验收报告中显式标记待验项。
