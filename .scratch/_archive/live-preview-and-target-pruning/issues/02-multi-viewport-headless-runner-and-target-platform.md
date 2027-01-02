# 02: 多视口无头运行器与运行时 `TargetPlatform` 布局上下文

**What to build:** 让开发机业务应用能够在不弹出本地桌面窗口的情况下，围绕单个共享 **Agent Kernel** 同时为多台异构移动设备（例如暗黑模式 iPhone 与亮色模式 iPad）分别按真实视口指标完成独立排版并输出各自 **RenderScene**、位图纹理增量与统一 **Native Control Binding** 快照；同时让纯视觉与导航布局差异（如旗舰应用 `Daypulse` 在 iOS 让位给原生底部栏）依据运行时 `TargetPlatform` 上下文生效，使非 iOS 开发机也能 1:1 预览目标移动端的真实界面布局。

**Blocked by:** 01: `Live Preview` 协议契约统一、矢量真去重与安全心跳加固

**Status:** ready-for-agent

- [ ] 无头 **AppController** 支持无本地硬件 Surface 的远程预览激活模式，可接受外部驱动的触摸、手势、滚动、软键盘 **IME**、键盘高度与原生控件事件并直接产出最新 **RenderScene** 与统一 `.native()` 快照
- [ ] 完整打通移动端视口环境指标透传：逻辑尺寸、缩放倍率、安全区、系统亮暗模式、Dynamic Type 动态字号倍率与减弱动态效果偏好变更均实时影响布局与动效输出，同时接入位图纹理注册表的增量同步计划供预览资产登记
- [ ] 提供多设备会话协调能力：单个 `KernelHandle` 同时驱动多个独立无头 **AppController** 实例，任一设备的交互提交 **Action** 推进 **Revision** 后，所有附着设备的视图按各自视口自动同步重排与出帧
- [ ] 引入运行时 `TargetPlatform` 布局上下文，将旗舰应用 `Daypulse` 中的纯 UI 平台视觉差异从编译期条件判断迁移至运行时 `TargetPlatform`，并补充可独立启动的 `daypulse` 示例入口（与编译期平台 SDK 隔离界限清晰区分）
- [ ] 通过无头多视口集成测试（验证 iPhone 暗黑 + iPad 亮色共享同一 **Agent Kernel** 并分别产出符合预期安全区、字体缩放与 `TargetPlatform` 布局的 **RenderScene**）、跨平台 Clippy 零警告与单文件 `<= 500` 行检查
