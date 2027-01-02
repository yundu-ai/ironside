# 46: 阶段 6 验收示例 download-manager

**Phase:** 阶段 6：验收示例

**What to build:** `crates/ui/examples/download-manager/`（按模块拆分，均 ≤ 500 行），使用虚构数据，不依赖 ADM 代码。

**Blocked by:** 21, 23, 24, 25, 28, 29, 33, 37, 38, 40

**Status:** done（GUI 手动验收项待桌面会话执行）

- [x] 1000 行虚拟化表格、每秒刷新、排序、多选、右键菜单（暂停/删除/打开目录）
- [x] 「新建下载」模态框：URL 文本框（IME/粘贴，`arboard` 剪贴板）、`rfd` 选目录、分类下拉框
- [x] 设置页：选项卡、开关、滑块、数字输入
- [x] 关闭窗口隐藏到托盘，托盘菜单恢复（新增 `HostExtensionHooks::on_close_requested`）
- [x] 拖入文件新建任务（URL/文本拖入由工单 40 提供，已一并处理）
- [x] 浅色/深色/跟随系统主题切换
- [x] `--terminal` 降级运行；`--json observe` 输出语义树（已实跑）
- [x] 离线测试 6 项；全量门禁（fmt、本机/Linux/Windows clippy、wasm32-unknown-unknown ui clippy、`cargo build --examples`）0 warning
- [ ] macOS 手动跑通全部场景：`cargo run -p ironside-ui --example download-manager`（以及 `-- --terminal`）

## Comments

- 未运行：wasm32-wasip2 相关 clippy/test（本机未确认 wasmtime）、`cargo test --workspace` 全量。
