# 05: 全平台离线集成测试 Seam、双语文档同步与三目标质量门禁

**What to build:** 在 `crates/ui/tests/native_view_island.rs`（及必要时的伴生集成测试文件）将 `DesktopApp` + `NativeIslandManager` 与 `Win32HostCore<FakeWin32Backend>`、`X11HostCore<FakeX11Backend>`、`WaylandFallbackHost` 端到端联调，形成 100% 离线跨平台集成回归 Seam；同步更新 `crates/platform` 双语 README 与真实 GUI 手动/原生 Runner 验收清单，执行全量三目标质量门禁与 ≤ 500 行审查。

**Blocked by:** `04: 统一跨平台 DesktopNativeViewHost 门面与跨端混合渲染示例`

**Status:** ready-for-agent

## 测试 Seam 与交付清单

- **全平台离线端到端集成测试矩阵（无显示器、无 OS 窗口依赖，三端全量执行）**：
  1. **Win32 宿主全生命周期闭环（`DesktopApp` + `NativeIslandManager<Win32HostCore<FakeWin32Backend>>`）**：
     - 挂载 → `CreateWindowExW` 创建 `EDIT` 与父 `WS_CLIPCHILDREN` 补齐 → `ScaleFactorChanged`（1.0 → 1.5 → 2.0，逻辑矩形不变）触发物理坐标全量重排；
     - 模拟中文/emoji 代理对原生输入（`EN_CHANGE`）→ 更新 **Signal** → 下次 `sync` 零回写；点击 GPU「清空」按钮 → `blur` 归还焦点至父窗口 + `SetWindowTextW`（同步 `EN_CHANGE` 被抑制）→ `Backspace` 快捷键恢复路由至 **Runtime**；
     - 分别覆盖「正常 `Drop`（先清焦 → `DestroyWindow` → `RemoveWindowSubclass` → 回收 `dwRefData` 1 次）」与「父窗口先收到 `WM_NCDESTROY` 后 `Drop`」，断言活跃句柄归零且零重复回收。
  2. **Linux X11 宿主全生命周期闭环（`DesktopApp` + `NativeIslandManager<X11HostCore<FakeX11Backend>>`）**：
     - 覆盖子窗口创建/映射、极小/零布局宽高夹紧 ≥ 1、窗口缩放重配、点击获焦屏蔽 GPU 快捷键、按键 UTF-8 编辑防回环同步、点击外部 GPU 区域归还父窗口焦点，以及 `DestroyNotify` 与正常 `Drop` 零孤儿窗口。
  3. **Linux Wayland 显式降级闭环（`DesktopApp` + `NativeIslandManager<WaylandFallbackHost>`）**：
     - 验证严格入口返回 `NativeIslandError::UnsupportedOnWayland`，降级入口返回 `supported == false` + `WaylandNoForeignChildEmbed`；执行同步/更新/失焦/销毁零 panic，且 `should_route_keyboard_to_runtime()` 恒为 `true`。
- **双语文档与实机 GUI 验收清单同步**：
  - 更新 `crates/platform/README.md` 与 `crates/platform/README.zh-CN.md`，补齐 `DesktopNativeViewHost`、Win32/X11/Wayland 能力边界与 `native-island` 示例运行命令。
  - 在 `.scratch/native-island-linux-windows/report.md`（实施验收期产出）如实区分自动化验证项与实机 GUI 验收项：Windows 10/11（DPI 对齐、微软拼音 IME、`WS_CLIPCHILDREN` 无闪烁）、Linux X11（子窗口视觉/缩放/聚焦/退出零 `BadWindow`）、Linux Wayland（降级提示与 GPU 自绘回退）。

## 涉及文件

- `crates/ui/tests/native_view_island.rs`（超过 500 行时拆分伴生集成测试文件）
- `crates/platform/README.md`、`crates/platform/README.zh-CN.md`
- `.github/workflows/ci.yml`（仅当开放问题 4 决定新增原生桌面 Runner Job 时）

## 验收清单

- [ ] 离线集成测试 3 组端到端矩阵全部通过，既有 `MockNativeViewHost` 回归用例保持全绿
- [ ] `crates/platform/README.md` 与 `crates/platform/README.zh-CN.md` 双语结构同步完成
- [ ] 核查 `crates/platform/src/**/*.rs`、`crates/ui/examples/native-island*.rs` 及新增测试文件全部严格 ≤ 500 行
- [ ] 全量质量门禁全绿：`cargo fmt --all -- --check`、三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo build -p ironside-ui --examples --locked`

## 实现与验证步骤

1. 补充 Win32 / X11 / Wayland 三组离线端到端集成测试并确认全平台无图形环境稳定通过。
2. 同步更新 `crates/platform` 中英文 README，记录实机 GUI 手动验收检查表。
3. 执行全量格式化、三目标 `clippy -D warnings`、测试、示例构建与单文件 ≤ 500 行检查。

## Comments

- 待 triage 确认 `spec.md` 开放问题 4（是否同步新增 `windows-latest` / `Xvfb` CI Job）。
- 本 Issue 完成后标志阶段 3A 全量交付收口，进入双轴 Code Review（Standards + Spec）。
