# 03: 版本化 WIT 接口契约与 wasm-sandbox 特性隔离的 WASM Component 运行时

**What to build:** 在 `crates/plugins` 建立版本化 **WebAssembly Component Model / WIT** 接口契约，并将基于 `wasmtime` 的运行期插件沙箱隔离在默认关闭的可选 Cargo feature `wasm-sandbox` 下，实现最小暴露面主机导入、运行期双重 Default-Deny **Capability** 鉴权，以及基于燃料计量（fuel metering）、Epoch 超时中断与内存/表项上限的单插件故障隔离引擎。

**Blocked by:** `02: 补齐 RegistryHandle 扩展点注册表、生命周期自动回收与 PluginHostBridge 协议`

**Status:** done

- [x] 新增版本化 WIT 接口文件 `crates/plugins/wit/ironside-plugin.wit`（`package ironside:plugin@0.1.0`），定义：
  - 插件导出接口 `lifecycle`（`on-init`、`on-activate`、`on-deactivate`、`on-unload`）
  - 最小暴露面主机导入接口：`semantic-read`（`observe-summary`、`get-node`、`query-subtree`）、`action-dispatch`（`dispatch`）、`extension-registry`（`register-contribution`、`unregister-contribution`、`list-extension-points`）、`native-island`（`declare-island`、`revoke-island`）与受限诊断日志 `diagnostics`（`log`）
  - 显式确保 world `ironside-plugin` 不导入任何 `wasi:filesystem`、`wasi:sockets`、`wasi:cli` 或 `wasi:clocks` 宿主系统能力
- [x] 在 `crates/plugins/Cargo.toml` 新增 `[features] wasm-sandbox = ["dep:wasmtime"]`（默认 `default = []` 不启用），引入关闭非必要默认特性的最小 `wasmtime` 依赖（`default-features = false, features = ["component-model", "cranelift", "runtime", "std"]`，锁定满足根目录 `rust-version = "1.85"` 的稳定版本），并实测记录 Linux / Windows / macOS 三目标编译与 `cc` 交叉依赖边界
- [x] 在 `crates/plugins/src/wasm/` 下按职责拆分实现（受 `#[cfg(feature = "wasm-sandbox")]` 门控）：
  - `bindings.rs`：封装 `wasmtime::component::bindgen!` 及 WIT 类型与 `ironside-core` 数据结构之间的确定性双向转换（严禁手写无必要 `unsafe`，满足 `[workspace.lints.rust] unsafe_code = "warn"`）
  - `host_impl.rs`：实现全部 WIT 主机导入 Trait，严格执行运行期安全守卫：
    - 强制使用宿主内部持有的受信任 `Actor::plugin(plugin_key)`，拒绝任何来自插件侧的身份伪造
    - 每次调用执行**双重能力校验**（必须同时落在加载期 `granted_capabilities` 范围内，且实时通过 `CapabilityPolicy::evaluate` 检查 `ActionRisk` 与目标 `SemanticKey` 前缀，支持运行期权限撤销立即生效）
    - 校验单次主机调用 JSON 载荷字节大小不超过 `SandboxLimits.max_host_payload_bytes`
    - 声明 **Native View Island** 时由宿主强制写入 `NativeIslandData.provider_plugin_id = Some(trusted_plugin_id)`
  - `mod.rs`：实现 `SandboxLimits`、`WasmPluginEngine`（共享 `Engine` 配置 `consume_fuel(true)` 与 `epoch_interruption(true)`，提供显式 `increment_epoch()` 与资源配置）与每插件独立 `WasmPluginInstance`（独占 `Store<PluginStoreState>` + `wasmtime::StoreLimitsBuilder` 内存/表项/实例硬上限）
- [x] 在 `PluginRuntime` 中接入 WASM 装载入口（例如 `load_wasm_plugin(manifest, component_bytes, limits)`），实现统一故障捕获与隔离编排：
  - 将 `Trap::OutOfFuel`、`Trap::Interrupt`（Epoch 超时）、内存分配/增长受限 trap 与普通 WASM trap 精准映射为结构化 `PluginError`（`FuelExhausted`、`ExecutionTimeout`、`MemoryLimitExceeded`、`SandboxTrap`）
  - 任何生命周期调用触发故障时自动将该插件置为 `PluginState::Failed(reason)`、立即销毁其 `Store` 释放内存、自动调用 `RegistryHandle::revoke_all_for_plugin` 并撤销其已声明的全部 **Native View Island**，绝不影响宿主及其他已加载插件
- [x] 验证默认特性下三目标 `clippy` 与测试 0 回归，并在 `--features wasm-sandbox` 下通过本机 `cargo clippy --no-deps -p ironside-plugins --all-targets --features wasm-sandbox -- -D warnings`；所有新增/修改生产文件严格 ≤ 500 行

## Comments

- 锁定 `wasmtime = "34.0"`（实际解析 `34.0.2`，兼容 `rust-version = "1.85"`）；`wasmtime::component::bindgen!` 在 `[workspace.lints.rust] unsafe_code = "warn"` 下 0 告警，全部手写业务逻辑保持 0 `unsafe`。
- 跨目标实测结论：默认特性下 macOS 本机、`x86_64-unknown-linux-gnu` 与 `x86_64-pc-windows-msvc` 三目标 `clippy --no-deps -- -D warnings` 全部 0 警告通过；启用 `--features wasm-sandbox` 时 `wasmtime 34.0.2` 的 `build.rs` 需通过 `cc` 编译 `src/runtime/vm/helpers.c`（依赖目标平台 C 交叉编译器/MSVC SDK），故 `--features wasm-sandbox` 按 `spec.md` §6.4 策略在宿主机本机及各平台原生 CI Runner 上验证。
