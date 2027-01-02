# 06: `ironside-platform` 拆分 `winit-host` 可选 Feature 解除移动/鸿蒙阻塞

**What to build:** 将 `winit` 从 `ironside-platform` 的必选依赖中解耦并置于默认开启的 `winit-host` feature 之后，使移动端（iOS/Android）、HarmonyOS 与无头目标关闭该 feature 即可干净编译并零 `winit` 依赖，解除 HarmonyOS 交叉链接的结构性阻塞，同时保证桌面默认构建与现有 API 完全向后兼容。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] `ironside-platform` 新增默认开启的 `winit-host` feature，`winit` 与 `accesskit_winit` 改为可选依赖并由对应 feature 门控
- [x] `ironside-ui` 的 `desktop-winit` feature 转发开启 `ironside-platform/winit-host`；关闭默认特性（`--no-default-features --features bitmap`）编译 `ironside-ui` 时，依赖树中彻底不含 `winit`
- [x] 所有非桌面窗口公共平台契约（输入事件、剪贴板 trait、拖放解析、窗口控制通用类型、A11y 数据模型）在关闭 `winit-host` 时仍可完整编译与单测通过
- [x] `platform-shells/scripts/check-mobile-env.sh` 探测移动端/鸿蒙交叉检查命令同步修正为关闭桌面默认特性（`--no-default-features --features bitmap`）
- [x] 通过 `cargo tree` 零 `winit` 断言以及默认特性与 `--no-default-features` 双配置跨平台 `clippy` 与测试门禁，单文件 ≤ 500 行
