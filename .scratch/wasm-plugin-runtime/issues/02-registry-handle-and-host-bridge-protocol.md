# 02: 补齐 RegistryHandle 扩展点注册表、生命周期自动回收与 PluginHostBridge 协议

**What to build:** 替换 `crates/plugins/src/api.rs` 中的 `RegistryHandle` TODO 占位并建立完整的非 WASM 插件宿主骨架：将 `api.rs` 与 `runtime.rs` 按高内聚子目录拆分，实现受 **Capability** 约束的 **Extension Point** 注册表、仅依赖 `ironside-core` 的 `PluginHostBridge` 宿主桥接 Trait、`PluginRuntime` 完整状态机（加载→初始化→激活→停用→卸载/故障隔离）以及插件停用、卸载或故障终止时的注册表自动回收机制。

**Blocked by:** `01: PluginManifest 强化校验（SemVer 2.0.0 / SPDX / API 兼容性）与 JSON Schema 单一真源同步`

**Status:** done

- [x] 将 `crates/plugins/src/api.rs` 拆分为 `crates/plugins/src/api/{mod,registry,bridge,tests}.rs`，保持 `crates/ui/src/lib.rs` 既有公开重导出（`ExtensionPointId`、`PluginId`、`PluginMetadata`、`PluginVersion`）向后兼容
- [x] 演进 `ExtensionPointId` 为 `Cow<'static, str>`（保留 `const fn new(&'static str)` 常量构造，补充运行期 `from_owned` 与格式校验），替换原 `RegistryHandle` TODO 占位并落地完整能力：
  - `ExtensionPointDefinition`（`id`、`description`、`required_capability`、`max_contributions_per_plugin`、`allow_multiple`）与 `define_extension_point`
  - `ContributionId`、`RegisteredContribution`（携带归属 `PluginId`、`plugin_key`、`ExtensionPointId` 与结构化 `serde_json::Value` 载荷）
  - 受 `CapabilityHandle` 鉴权的 `register_contribution` / `unregister_contribution`（含跨插件注销越权拦截与单插件配额上限检查）
  - 按 `ExtensionPointId`、按 `PluginId` 及按 `ContributionId` 的确定性查询接口
  - 幂等的 `revoke_all_for_plugin(PluginId)` 全量回收接口
- [x] 在 `crates/plugins/src/api/bridge.rs` 定义对象安全、仅依赖 `ironside-core` 类型的 `PluginHostBridge` Trait（含 `observe_summary`、`query_node`、`query_subtree`、`describe_action`、`dispatch_action`、`declare_native_island`、`revoke_native_island`），保证 `crates/plugins` 零第 4 层横向依赖且不直接耦合 `ironside-kernel`；同时提供用于独立测试的 `NoopHostBridge` / 内存测试桩
- [x] 将 `crates/plugins/src/runtime.rs` 拆分为 `crates/plugins/src/runtime/{mod,static_loader,tests}.rs`，完善 `PluginRuntime`：
  - 集成 Issue 01 的 `validate_manifest` 与加载期 Default-Deny `CapabilityPolicy` 核验（固化每插件 `granted_capabilities` 能力上限）
  - 定义统一内部插件实例后端 Trait，先完成 `Static` 插件装载路径（复用 `PluginLifecycle` Trait）
  - 补齐 `init_plugin`、`activate_plugin`、`deactivate_plugin`、`unload_plugin` 与 `mark_plugin_failed` 状态机跃迁校验，杜绝非法状态跳转
  - 在 `activate_plugin` 时自动经 `RegistryHandle` 校验并注册 Manifest `contributes`（失败时原子回滚）；在 `deactivate_plugin`、`unload_plugin` 与 `mark_plugin_failed` 路径上自动调用 `RegistryHandle::revoke_all_for_plugin` 及撤销已登记的 **Native View Island**，防止悬空贡献
- [x] 在 `crates/plugins/tests/registry_and_manifest.rs` 与子模块单测中验证：扩展点能力门控、配额拦截、跨插件注销拒绝、Manifest 贡献自动注册与停用/卸载/故障自动回收、以及 `Static` 插件完整生命周期
- [x] 所有涉及生产源文件严格 ≤ 500 行，且 `cargo fmt --all -- --check`、三目标 `clippy` 与 `cargo test --workspace --locked` 全部通过

## Comments

- 已完成 `api/{mod,bridge,memory_bridge,registry,tests}.rs` 与 `runtime/{mod,state,static_loader,tests}.rs` 拆分；并将 `runtime/mod.rs` 进一步收敛至 473 行（严格 ≤ 500 行）。
