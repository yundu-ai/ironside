# 06: 在 CI 接入 macOS Metal 与 Windows DX12 原生 GPU 驱动测试及像素黄金基线

**What to build:** 消除 **GPU Renderer** 仅在 Linux 软件 Vulkan 驱动上测试的跨驱动回归盲区：在 CI 的 macOS（Metal）与 Windows（DX12）原生 Runner 强制运行全部无头 GPU 渲染集成测试，并建立覆盖线性 sRGB 混合、圆角裁剪、ROI 降采样毛玻璃、矢量路径填充与多页字形图集的跨平台像素黄金基线校验。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] CI 的 macOS 与 Windows 原生桌面任务强制执行 `ironside-render-gpu` 全部无头集成测试套件，验证真实 Metal 与 DX12 驱动下的渲染初始化、帧编码与 RGBA 回读稳定性
- [x] 建立确定性跨驱动像素黄金基线测试（具备可解释的微小驱动浮点/抗锯齿容差约束），覆盖线性 sRGB 混合、嵌套圆角裁剪、ROI 毛玻璃、矢量填充与文本排版场景
- [x] 修复在 macOS Metal 或 Windows DX12 驱动实测中暴露出的任何表面格式、管线兼容性或像素偏差问题
- [x] CI 在 Linux（Vulkan lavapipe）、macOS（Metal）与 Windows（DX12）三端均全绿通过，单文件 ≤ 500 行
