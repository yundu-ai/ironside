# 26: WinitHost 多窗口

**Phase:** 阶段 4：桌面宿主（缺口 6、7、8）

**What to build:** `WinitHost` 支持运行期创建、关闭、隐藏、显示多个窗口，每个窗口一个独立组件根。

**Blocked by:** 10

**Status:** done

- [x] 窗口句柄类型与按窗口路由事件、渲染器生命周期（`WindowRegistry` + `WindowHandle`）
- [x] 关闭窗口时可改为隐藏（由应用决定，`CloseAction::{Close, Hide, Ignore}`）
- [x] 离线测试覆盖窗口注册表与事件路由
- [x] 在浏览器/单窗口宿主上，创建第二个窗口返回明确的「不支持」结果（`WindowRegistryError::MultiWindowUnsupported`），不 panic（ADR-0018 决策 4）
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- 新增 `crates/ui/src/desktop_host/window_registry.rs`：`WindowRegistry`、`WindowEntry`、`CloseAction`、`WindowRegistryError`，支持运行期创建/显示/隐藏/关闭多个独立 `DesktopApp` 根、按 `WindowHandle` 路由点击/键盘/缩放事件、应用自定义关闭策略（`Close`/`Hide`/`Ignore`），以及单窗口宿主下对第二窗口返回 `MultiWindowUnsupported`。
- 新增离线测试 `crates/ui/tests/multi_window_registry.rs`。
