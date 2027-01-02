# 15: 两级开发态热重载（50ms 令牌资产热载 + 桌面开发态组件热补丁）与 `is new` 脚手架

**What to build:** 交付面向高频界面迭代的两级开发态热重载体验与一键工程脚手架：开发者用 `is new` 一条命令生成规范的最小/桌面/六端开箱即用项目；开发态修改主题设计令牌、多语言词条或图标资产后 50ms 内无重启即时生效；桌面开发态开启热补丁模式修改组件视图逻辑后在 `< 500ms` 内原位刷新界面并保留当前应用与 **Agent Kernel** 状态（检测到布局或 ABI 变更自动安全退回状态保活重启），且生产构建经强制审计确保彻底零热重载与脚本运行时残留。

**Blocked by:** 14: 高可读双轨声明式 API、句柄人体工学与「25 行可弹窗 Hello World」

**Status:** resolved

- [x] Level 1 令牌与资产热载：监听主题令牌、多语言词条与图标/图片文件变更，在 `<= 50ms` 内经响应式 **Signal** 原位刷新界面，遇到语法错误的资产文件仅报错提示绝不崩溃
- [x] Level 2 桌面开发态组件热补丁（严格隔离于默认关闭的开发特性门控之下）：通过函数指针跳表与类型布局指纹校验，在 `< 500ms` 内原位替换组件构建逻辑并保留局部状态与 **Agent Kernel** 状态；检测到结构布局或签名不兼容改动时自动退回状态保活重启，杜绝未定义行为
- [x] 统一 CLI 新增 `is new` 命令（支持极简、桌面 Agent 与六端原生三种模板），一键生成符合 500 行规范且可直接执行诊断与运行的工程骨架
- [x] 发布审计工具链新增并守卫生产构建红线：默认 Release 二进制彻底零热补丁特性依赖、零动态热更符号、零 Web DOM 与零 **Debug Mode** 残留
- [x] 自动化集成测试覆盖 `is new` 生成并编译冒烟、Level 1 防错热载、Level 2 成功热替换与布局变更自动退回路径，并通过全工作区测试与交叉 Clippy 零警告

## Verification

- 2026-12-27: `cargo test -p ironside-cli --test new_scaffold --locked`、`cargo test -p ironside-ui --features hot-reload --lib hot_reload --locked`（6/6）、`cargo test -p ironside-ui --features hot-reload --test hot_reload_e2e --locked`（2/2）与 `cargo run -p ironside-xtask --locked -- audit`（含 `verify_hot_reload_opt_in_only` 零残留门禁）全绿。
