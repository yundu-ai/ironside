# 07: 移动端 `preview-client` 渲染接缝与 iOS 通用 `Preview Client` 真机闭环

**What to build:** 让开发者在物理 iOS 真机上一次安装独立轻量的纯原生通用 **Preview Client**（不含无关业务 Demo），扫完开发机 `is dev --qr` 二维码后即可在真机上由本地 Metal **GPU Renderer** 与真实 UIKit `.native()` 控件 1:1 实时渲染远端 **RenderScene**，顺畅进行多点触控、滚动、中文软键盘 **IME**、原生表单输入（无光标回跳）并将端侧帧性能指标实时回流至开发机 **Inspector**，同时保证正式 Release 构建零预览残留。

**Blocked by:** 03: 长驻 `Preview Relay`、全双工本机 IPC 与稳定 `DiscoveryRegistry` 汇聚, 06: 门面层按能力全量 Feature 化、移动端极简构建与 `xtask audit` 六端零串台硬门禁

**Status:** ready-for-agent

- [ ] 应用门面层新增默认关闭的 `preview-client` 可选特性（零 `ironside-devtools` / `ironside-debug` 依赖），提供独立于 57 符号生产稳定声明式 ABI 之外的极简 C-FFI，支持解码远端 **RenderScene**、上传远端 RGBA 位图与缓存矢量资产并直接提交给本地 **GPU Renderer**（或可选 **Software Renderer**）渲染，Release 构建完全不编译该模块
- [ ] iOS 原生底座将预览客户端收口命名为 `IronsidePreviewClient`（严格 `#if DEBUG` 隔离），绑定远端场景就绪回调驱动本地 Metal 渲染并按需上传拉回的位图与矢量资产，连接期间暂停本地内置应用空转渲染循环，并接入 `NativeControlSyncGuard` 与统一 `.native()` 快照渲染全部 6 类系统原生控件
- [ ] iOS **Preview Client** 完整回传合并后的多点触控、滚动增量、软键盘 **IME** 预编辑与提交、键盘动画插值高度、`.native()` 控件事件及设备视口/亮暗/Dynamic Type/Reduce Motion 变更，同时周期性发送心跳、上报端侧 GPU 帧耗时/掉帧/RTT 等 **Debug Event**，并在悬浮菜单提供冷重置状态入口
- [ ] 提供独立轻量的通用 iOS **Preview Client** 构建路径（基于极简特性集、不打包内置业务 Demo），并保留在自定义业务开发壳 Debug 构建中可选复用同一客户端的能力
- [ ] 通过 Rust 侧无头 `preview-client` 渲染接缝测试、`bindgen --check` 零漂移校验、移动端 ABI 自检、`iphoneos` SDK Debug 与 Release 双模式类型检查及 `xtask audit` 生产零残留硬门禁（具备物理 iPhone 17 Pro 实机扫码验收条件）
