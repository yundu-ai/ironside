# 08: Android 与 HarmonyOS 通用 `Preview Client` 对齐与三端零残留审计

**What to build:** 将与 iOS 完全一致的纯原生扫码 **Live Preview** 体验推广至 Android 与 HarmonyOS——开发者在 Android 或 HarmonyOS 测试机上安装通用 **Preview Client** 后，可直接扫描同一套 `is dev --qr` 二维码直连开发机，由本地 Vulkan/GLES **GPU Renderer** 与原生控件 1:1 渲染远端 **RenderScene**、回传触控/IME/原生控件交互与端侧帧指标，且 Release 产物零权限、零预览代码残留。

**Blocked by:** 07: 移动端 `preview-client` 渲染接缝与 iOS 通用 `Preview Client` 真机闭环

**Status:** ready-for-agent

- [ ] Android 原生底座落地 Debug-only 通用 **Preview Client**（二维码扫码与手工 URI 兜底、版本化长度前缀 TCP 帧流、128-bit Token 握手、1-slot 帧合并、顶部 `Rebuilding...` 胶囊、悬浮菜单冷重置、心跳保活与资产按需拉取），经共享 Rust `preview-client` C-FFI 提交本地 **GPU Renderer** 并同步统一 `.native()` 原生控件与 `sync_revision` 光标防回跳
- [ ] HarmonyOS 原生底座落地与上述契约等价的 Debug-only 通用 **Preview Client**，完整转发触控、滚动、软键盘 **IME**、键盘高度与 `.native()` 事件并上报视口指标与端侧 **Debug Event**
- [ ] Android 与 HarmonyOS 的相机扫码与局域网权限声明严格隔离在 Debug 构建配置/清单中，Release 清单与打包脚本保持 100% 零预览代码、零预览权限与零调试依赖
- [ ] 扩展 `xtask audit` 与移动端环境自检脚本覆盖三端 Debug/Release 预览隔离校验，所有主机端协议回环、ABI 零漂移与静态门禁检查全部通过（并诚实记录需本地 Android NDK / DevEco 真机实测的验收项）
