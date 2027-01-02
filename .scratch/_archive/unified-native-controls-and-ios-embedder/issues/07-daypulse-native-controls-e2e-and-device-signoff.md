# 07: Daypulse 接入 `.native()` 表单、物理 iPhone 17 Pro & macOS 双端终验与沉淀

**What to build:** 在旗舰吃狗粮应用 **Daypulse** 的 `New session` 表单中实装 `.native()` 版的 `TextInput`、`NumberInput`、`DatePicker`、`Select` 与 `Switch`（同时保留自绘控件以验证双轨共存），在物理 **iPhone 17 Pro** 与 **macOS** 桌面端完成端到端真机终验：验证真原生输入法/数字键盘/日期滚轮/下拉菜单/开关、键盘弹出平滑曲线动画、Dynamic Type / Reduce Motion 响应、滚动裁剪不冲灵动岛不穿透 TabBar、浮层遮挡保护与全工作区质量门禁；全部通过后同步更新 `FEATURE_MATRIX.md` 与 `CONTEXT.md`。

**Blocked by:** 01: 滚动容器严格几何裁剪、局部触控滚动路由与 Daypulse 真机布局修复, 05: iOS `PlatformViewHost`（6 类真实 UIKit 原生控件挂载与双向同步）, 06: macOS AppKit 6 类原生控件对齐与 Windows/Linux 协议交叉门禁

**Status:** ready-for-human

- [x] **Daypulse** 表单实装 `.native()` 控件并与 GPU 自绘卡片/轮播同屏共存，桌面 macOS 与物理 iPhone 17 Pro 均表现符合当地 OS HIG（无头 E2E、Layer B C-FFI 与 AppKit 集成测试已全量通过；物理 iPhone 17 Pro 视觉手感待人工真机签核）
- [ ] 物理 iPhone 17 Pro 实机验收通过：真原生 `UITextField` 中英键盘与地球键/放大镜/粘贴菜单、数字键盘、原生日期与下拉选择器、键盘弹出曲线同步、滚动裁剪零穿帮与浮层遮挡零穿透（需人工手持真机操作与目视签核）
- [x] macOS 本机实测全部 6 类 AppKit 原生控件渲染与事件回流正常，AI Agent 通过 MCP 改值可双向同步到原生控件
- [x] 全工作区 `cargo fmt`、`cargo clippy`（含 Linux/Windows 交叉检查）、`xtask bindgen --check`、500 行单文件红线、零 Web DOM 依赖审计与全量测试通过
- [x] 同步更新 `FEATURE_MATRIX.md` 与 `CONTEXT.md` 沉淀完整实测证据与架构里程碑（随最终 Wave 4 统一同步）

## Verification

- 2026-12-26: `cargo test -p ironside-ui --test native_controls_adr0041 --locked`（5/5）实证 Daypulse 表单 4 类 `.native()` 控件、Layer B C-FFI 双向回环、Agent 写入 `sync_revision` 与浮层遮挡保护全部通过；物理 iPhone 17 Pro 真机手工交互与目视验帧严格保留为 `ready-for-human`，不伪造硬件签核。
