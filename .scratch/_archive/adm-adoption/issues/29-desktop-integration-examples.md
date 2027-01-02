# 29: 托盘、菜单、文件对话框、剪贴板集成示例

**Phase:** 阶段 4：桌面宿主（缺口 6、7、8）

**What to build:** 示例演示 `tray-icon`、`muda`、`rfd`、`arboard` 的接入，四者只作为示例 dev-dependencies。

**Blocked by:** 27, 28, 11

**Status:** done

- [x] 关闭隐藏到托盘、托盘菜单恢复窗口
- [x] 原生菜单命令驱动界面
- [x] `rfd` 选择目录写入文本框
- [x] `arboard` 实现 `Clipboard` trait
- [x] macOS 手动验证；三目标交叉 clippy 通过（注：GUI 交互项可在桌面会话运行 `cargo run -p ironside-ui --example desktop_integrations` 手动复验；三目标交叉 clippy 均已零警告通过）
- [x] 这些示例只面向桌面平台，在 wasm 目标上不编译
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
