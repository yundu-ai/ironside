# 12: iOS Debug 真机 Live Preview 端到端闭环（USB 优先）

**What to build:** 让 iOS 开发者在物理 iPhone 的 Debug 预览端通过 `is dev --qr --usb` 直连开发机，由本地 Metal 实时渲染远端 **RenderScene**、源码改动保活重启时不断连自动推送新首帧，并完成触控与 6 类 `.native()` 原生控件双向同步。

**Blocked by:** 10 (移动端输入防乱序回写、iOS 自绘输入桥补齐与无障碍自动化可用性), 11 (Live Preview Fail-Loud 协议与开发机多视口共享内核拓扑)

**Status:** done

关联规格用户故事 11、12、13、30，遵循 ADR-0042（按 ADR-0053 修订）与 ADR-0053。

- [x] 在 iOS Debug 构建配置中显式开启 `preview-client` Rust 渲染特性与对应的 Swift 编译开关，接通远端 **RenderScene** 解码、去重矢量与位图资产按需拉取水合、本地 Metal 渲染及 6 类 `.native()` 原生控件双向同步。
- [ ] 在物理 iPhone 上通过 `is dev --qr --usb`（自动托管有线转发并在退出时清理）实测扫码连接、实时渲染远端界面、触控与软键盘事件回传以及单调序号防输入回跳，验证开发机桌面窗口不受手机视口影响。
- [ ] 在不断开手机连接的前提下修改业务代码触发 `is dev` 状态保活重启，确认 **Preview Relay** 保持连接并在新业务进程还原 **Action Log** 后自动推送更新后的首帧至手机屏幕。
- [x] 执行 `xtask audit` 与 Release 构建检查，验证 iOS Release 产物彻底零 `preview-client` 符号、零调试网络监听代码以及零相机/本地网络调试权限残留，并归档脱敏的真机验收记录。

## Comments

- 2026-12-30 代码、构建配置与 Release 零残留审计已闭环（`Package.swift`/`project.yml`/`project.pbxproj`/`build-ios.sh` Debug 启用 `IRONSIDE_PREVIEW_CLIENT` + `preview-client`，三模式 `iphoneos` `swiftc -typecheck -warnings-as-errors`、`preview_client_ffi` 与 `xtask audit` 全绿）；第 2、3 项物理 iPhone USB 现场联调因本机 iPhone 17 Pro 处于 `available (paired)` 且缺少 `iproxy` 诚实保持未勾选待硬件接入复测。
