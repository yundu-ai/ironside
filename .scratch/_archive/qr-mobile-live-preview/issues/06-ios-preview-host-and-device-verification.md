# 06: iOS 模块化 Embedder 扫码预览壳（Preview Host）与真机闭环

**What to build:** 在模块化 iOS **Platform Embedder** 中增加开发态 Preview Host 入口，实现物理 iPhone 上的完整扫码本地预览闭环。预览壳在 Debug/Preview 配置下声明局域网访问与相机扫码权限，启动后扫码解析 `ironside-dev://` 连接串、建立 TCP 连接并完成 Token 握手，将收到的 `RenderScene` 直接交给本地 Metal **GPU Renderer** 光栅化渲染、通过 **Native View Island** 挂载并同步 6 类 `.native()` UIKit 原生控件，并将多指触控、软键盘 **IME**、键盘高度与端侧渲染指标实时回传开发机；源码重编时顶部展示轻量 `Rebuilding...` 提示并在新首帧到达后自动消隐。

**Blocked by:**
- 02: `is dev --qr` 长驻代理、终端二维码与热重载不断连保活
- 03: 多客户端并发广播、1-Slot 合并与图片/矢量资产去重缓存
- 04: 真实视口同步、高频输入事件合并与 `.native()` 控件防光标回跳
- 05: 端侧 `DebugEvent` 回流至宿主机 `Inspector` 与 MCP 观测面

**Status:** ready-for-human

- [x] iOS Debug/Preview 配置正确声明局域网与相机权限，且所有新增跨语言控制面接口遵循声明式 ABI 自动生成（零漂移校验与 iOS SDK 编译全绿）
- [x] 预览壳支持扫码解析连接串（及手工输入兜底）、完成 Token 握手并自动上报 iPhone 真实视口尺寸、Retina Scale、灵动岛/底部 SafeArea、亮/暗模式与 Dynamic Type 缩放
- [x] 收到的 `RenderScene` 由手机本地 Metal GPU 原生渲染（含系统中文 `PingFang` 字体与矢量/图片资产按需缓存），6 类 `.native()` 表单控件真实挂载 UIKit 原生视图并无打字光标回跳
- [ ] 物理 iPhone 实机通过 `is dev --qr` 扫码预览旗舰应用，验证交互响应、中文软键盘输入、系统亮/暗模式切换以及宿主机保存源码后的不断连热刷新闭环（待人工物理真机扫码终验）
