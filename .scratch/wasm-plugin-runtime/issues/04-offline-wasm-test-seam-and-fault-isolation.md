# 04: 100% 离线 WASM Component 测试 Seam 与安全隔离全场景集成回归

**What to build:** 构建 100% 离线、零外部网络、零 `wasm32-wasip2` 工具链依赖且零预编译二进制入库的 WASM Component 测试 Seam，并在 `crates/plugins/tests/wasm_sandbox_integration.rs` 覆盖合法插件全生命周期、越权能力拦截、死循环燃料/Epoch 超时中断、内存上限隔离、多插件单点故障隔离与畸形清单拒绝全套回归验证。

**Blocked by:** `03: 版本化 WIT 接口契约与 wasm-sandbox 特性隔离的 WASM Component 运行时`

**Status:** done

- [x] 在 `crates/plugins/Cargo.toml` 的 `[dev-dependencies]` 中引入纯 Rust 离线编码工具链（`wat`、`wit-parser`、`wit-component`，或按 `spec.md` 确认的 fixture 方案），并在测试辅助模块中实现基于仓库真源 `crates/plugins/wit/ironside-plugin.wit` 的确定性内存 WASM Component 构建器（自动校验 WAT 模块与 `.wit` 世界签名的 Canonical ABI 一致性）
- [x] 在 `crates/plugins/tests/wasm_sandbox.rs`（`#![cfg(feature = "wasm-sandbox")]`）构造并验证以下 6 大真实沙箱集成场景：
  1. **合法插件全链路闭环**：真实 WASM Component 依次执行 `on-init` → `on-activate`（在激活期调用 `observe-summary`、`get-node` 按 `SemanticKey` 读取语义节点、调用 `dispatch` 提交受授权 **Action**、调用 `register-contribution` 向 `RegistryHandle` 注册贡献、调用 `declare-island` 声明 **Native View Island**）→ `on-deactivate` → `on-unload`，断言全部返回值准确且卸载后注册表贡献与孤岛登记自动清零
  2. **越权能力双重拦截**：构造越权探测 WASM Component，分别尝试（a）读取策略未授权前缀的 `SemanticKey`、（b）调用超出 `granted_capabilities` 声明范围或策略拒绝的 **Action**、（c）向未授权 **Extension Point** 注册贡献、（d）未获 `island.declare` 授权声明孤岛，以及（e）发送超过 `max_host_payload_bytes` 的超大 JSON 载荷；断言每次均被拦截返回对应结构化错误码（`permission-denied` / `payload-too-large`）且宿主与注册表零状态变化
  3. **恶意死循环燃料耗尽隔离**：构造在 `on-activate` 中执行无限循环的 WASM Component，验证在配置 `SandboxLimits.max_fuel_per_call` 下精准返回 `PluginError::FuelExhausted`，实例转入 `PluginState::Failed`，无宿主挂死或 panic
  4. **Epoch 超时中断隔离**：配置充足燃料但低 `epoch_deadline_ticks`，通过宿主显式递增 `WasmPluginEngine::increment_epoch()`（在独立后台线程或确定性回调触发）中断长循环 WASM Component，精准返回 `PluginError::ExecutionTimeout` 并完成隔离清场
  5. **内存超限隔离**：构造在激活期反复执行 `memory.grow` 突破 `SandboxLimits.max_memory_bytes` 的 WASM Component，验证被 `StoreLimits` 拦截并隔离为 `PluginState::Failed`（返回 `MemoryLimitExceeded` 或结构化隔离错误），进程内存安全可控
  6. **同运行时多插件单点故障隔离 + 畸形清单拒绝**：在同一 `PluginRuntime` 中同时加载并激活健康插件 A 与故障插件 B（B 先注册一条贡献再触发 trap / 燃料耗尽 / 内存超限）；断言 B 崩溃后立即转入 `Failed` 且 B 的贡献被 `RegistryHandle` 自动清除，而 A 仍保持 `Running`、A 的贡献完整留存且可继续正常读取语义与提交 **Action**；同步覆盖畸形 **SemVer 2.0.0**、非法 **SPDX** 与不兼容 `api` 范围清单在实例化 WASM 之前即被拒绝
- [x] 验证全套测试在无网络、无图形环境、无额外 `rustup target` 的本机环境下 100% 确定性通过（`cargo test -p ironside-plugins --features wasm-sandbox` 及默认 `cargo test -p ironside-plugins`）
- [x] 保持所有测试与辅助源文件结构清晰，生产文件严格 ≤ 500 行，`fmt` 与 `clippy` 0 警告

## Comments

- 已落地 `crates/plugins/tests/wasm_sandbox.rs`（7 个离线 WASM Component 集成测试，覆盖全部 10 个 WIT 主机导入函数、`on-unload` 燃料保护、动态权限撤销、燃料耗尽、Epoch 超时、运行期与初始内存超限、多插件故障隔离及畸形清单拒绝），`cargo test -p ironside-plugins --features wasm-sandbox` 全量 23/23 通过。
