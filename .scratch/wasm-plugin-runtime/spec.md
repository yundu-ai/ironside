# WASM Component Model / WIT 运行期插件沙箱与注册表（阶段 2B）

**Status:** done

---

## 问题陈述

阶段 1 已完成无头确定性 **Agent Kernel**、统一 **Semantic Tree**（8 大标准语义族）、默认拒绝 **Capability** 策略引擎与标准外部契约体系（`ADR-0013`、`ADR-0014`），并将 `crates/plugins` 接入了统一的 `PluginManifest` 与 `CapabilityPolicy` 骨架。但以「运行期可安全加载第三方跨语言扩展」为目标审视现有 `crates/plugins` 实现，仍存在五类核心缺口：

1. **缺少运行期隔离执行环境与版本化 WIT 契约**：`crates/plugins/src/runtime.rs` 当前仅将 `PluginManifest` 登记为内存中的 `PluginInstance`（状态停留在 `Loaded`），尚未定义基于 **WebAssembly Component Model + WIT（WASI Preview 2）** 的版本化主机/插件接口，也未集成可隔离执行的 WASM Component 运行时，导致 `PluginRuntimeType::Wasm` 仍处于纸面声明阶段。
2. **`PluginManifest` 校验过于薄弱且缺少 SPDX 许可证真源**：`crates/plugins/src/api.rs` 中的 `PluginVersion::parse` 仅按 `.` 拆分 3 段 `u32`，不支持完整 **SemVer 2.0.0**（预发布、构建元数据与 `api`/依赖版本范围 `VersionReq` 兼容性校验）；同时 `crates/core/src/agent/plugin_manifest.rs` 的 `PluginInfo` 尚未包含 **SPDX** 许可证字段，与 `ADR-0014` 冻结的 `SemVer 2.0.0 + SPDX` 规范基线存在缺口。
3. **缺少运行期能力边界与故障隔离**：当前 `PluginRuntime::load_plugin` 仅在加载期以固定 `ActionRisk::Write` 评估一次 `CapabilityPolicy`，尚未建立运行期每次主机导入调用的实时鉴权（绑定受信任 `Actor::plugin(...)`、`SemanticKey` 前缀与真实风险等级），也缺乏燃料计量（fuel metering）、超时中断（epoch interruption）与内存/表项上限隔离，单个恶意或缺陷插件可能拖垮宿主进程或其他插件。
4. **`RegistryHandle` 扩展点注册表仍为 TODO 占位**：`crates/plugins/src/api.rs` 第 147 行的 `RegistryHandle` 为空结构体（`// TODO: 注册表操作`），且 `ExtensionPointId(pub &'static str)` 无法承载运行期动态字符串，导致 **Extension Point** 定义、受能力约束的贡献注册与停用/卸载/故障时的自动回收机制全部缺失。
5. **缺少离线确定性沙箱测试 Seam 与内核桥接闭环**：尚无零网络依赖、零预编译外部工具链的 WASM Component 沙箱集成回归体系，且 `crates/plugins` 与 **Agent Kernel** 之间缺乏在保持第 4 层零横向依赖前提下的标准宿主桥接契约。

## 解决方案

依照 `ADR-003`、`ADR-0013`、`ADR-0014` 与 `.agents/rules/ironside-architecture.md` 的五层单向依赖约束，在阶段 2B 完成 **Plugin** 运行期沙箱、强化清单校验与扩展点注册表闭环：

1. **强化 `PluginManifest` 单一真源校验（`ironside-core` + `ironside-plugins` + `ironside-protocol`）**：在 `ironside-core` 的 `PluginInfo` 补齐 **SPDX** 许可证声明与 JSON Schema Draft 2020-12 约束，保持 `crates/core` 极简纯数据依赖；在 `crates/plugins` 引入纯 Rust 的 `semver` 与 `spdx` 校验器，执行完整 **SemVer 2.0.0** 版本、`api` 兼容范围、依赖约束与 **SPDX** 表达式校验，并由 `crates/protocol` 同步做 meta-schema 与正/反例实例回归。
2. **补齐受能力约束的 `RegistryHandle` 与 `PluginHostBridge` 协议（`ironside-plugins`）**：演进 `ExtensionPointId` 以同时兼容静态常量与运行期动态 ID，实现扩展点定义、能力门控注册、多维查询及插件停用/卸载/故障终止时的自动幂等回收；定义仅依赖 `ironside-core` 类型的对象安全 `PluginHostBridge` Trait，使 `crates/plugins` 继续维持第 4 层最轻量依赖（仅依赖第 2 层 `ironside-core`，零横向依赖，也不直接耦合 `ironside-kernel`）。
3. **定义版本化 WIT 接口并在可选 feature `wasm-sandbox` 下隔离运行期引擎（`ironside-plugins`）**：新增 `crates/plugins/wit/ironside-plugin.wit`（`package ironside:plugin@0.1.0`），暴露插件生命周期导出口与最小暴露面主机导入（只读语义查询、受控 **Action** 提交、**Extension Point** 注册、**Native View Island** 边界声明与受限诊断日志，默认屏蔽文件系统/网络/环境/真实时钟）；通过默认关闭的 Cargo feature `wasm-sandbox` 引入最小特性裁剪的 `wasmtime` Component 运行时，实现每插件独立 `Store`、燃料计量、Epoch 超时中断、内存/表项硬上限与加载期/运行期双重 Default-Deny **Capability** 鉴权。
4. **构建 100% 离线测试 Seam 与 `AgentKernel` 端到端装配（`ironside-plugins` + `ironside-ui`）**：在测试期采用纯 Rust `dev-dependencies`（`wat` + `wit-parser` + `wit-component`）直接基于仓库真源 `.wit` 离线组装极简合法 WASM Component fixture，覆盖正常调用、越权拦截、死循环燃料/超时中断、内存溢出隔离与多插件故障清场；在第 5 层 `crates/ui` 提供薄胶水 `KernelPluginBridge` 将 `AgentKernel<A>` 适配为 `PluginHostBridge`，端到端贯通插件驱动 **Agent Kernel**、**Revision** 演进、**Action Log** 归因、**EditLease** 保护与原生 **Approval** 挂起闭环。

## User Stories

### 清单契约与合规校验

1. 作为插件生态维护者，我希望 **Plugin Manifest** 严格校验 **SemVer 2.0.0** 插件版本号、依赖版本范围与宿主 `api` 兼容性范围，以便在加载期第一时间拒绝不兼容或畸形版本声明。
2. 作为企业合规管理员，我希望 **Plugin Manifest** 强制校验合法 **SPDX** 许可证标识与表达式，并与 **JSON Schema Draft 2020-12** 保持单一真源同步，以便自动化审计与外部工具链能够一致识别插件许可证信息。

### 扩展点注册表与生命周期自动回收

3. 作为宿主应用开发者，我希望通过 `RegistryHandle` 显式声明应用开放的 **Extension Point**（如 `app.sidebar`、`app.command`、`media.provider`）及其所需 **Capability** 与单插件注册配额，以便插件只能向受控位置贡献内容而无法篡改 **Widget Tree** 内部状态。
4. 作为插件运行时维护者，我希望当某个 **Plugin** 停用、卸载或因运行期故障被强制终止时，其在 `RegistryHandle` 中注册的全部贡献与声明的 **Native View Island** 边界被自动、幂等地回收清理，以便绝不残留悬空贡献或幽灵视图引用。

### 版本化 WIT 接口与受控宿主交互

5. 作为第三方跨语言 **Plugin** 开发者，我希望面向版本化 WIT 接口（`ironside:plugin@0.1.0`）实现标准生命周期导出口（`on-init`、`on-activate`、`on-deactivate`、`on-unload`），以便使用 Rust 或其他支持 WebAssembly Component Model 的语言编写可移植运行期插件。
6. 作为 **Plugin** 开发者，我希望通过受控主机导入接口按 **SemanticKey** 读取 **Semantic Tree** 摘要与局部节点信息，以便在无需耦合具体 **Renderer** 或几何坐标的前提下感知应用状态。
7. 作为 **Plugin** 开发者，我希望通过主机导入接口提交类型化 **Action** 请求并接收执行回执或 **Approval** 挂起结果，以便插件触发的状态变更与人类和 AI Agent 一样经过 **Agent Kernel** 的完整校验、并发保护与 **Action Log** 审计。
8. 作为高级插件开发者，我希望通过受控主机导入声明 **Native View Island** 宿主边界（遵循 `ADR-0013` 修订后的第三方插件边界），以便在宿主授权下接入外部原生或第三方视图，同时由宿主强制绑定受信任的 `provider_plugin_id`。

### 最小权限沙箱与故障隔离

9. 作为应用安全管理员，我希望 **Plugin** 在加载期和每次运行期主机调用均经过统一的 Default-Deny **Capability** 策略双重鉴权（基于受信任 `Actor::plugin(...)`、真实 `ActionRisk` 与目标 **SemanticKey** 前缀），且默认完全剥离文件系统、网络、环境变量与真实时钟访问能力，以便彻底杜绝越权调用与身份伪造。
10. 作为宿主应用用户，我希望当某个 WASM **Plugin** 发生 trap、陷入无限循环（耗尽燃料或超过 Epoch 期限）或申请内存超出上限时，沙箱能够立即终止并隔离该插件实例，同时确保宿主应用和同一运行时内的其他健康插件不受任何影响地继续运行。
11. 作为仅需无头核心或静态插件的框架使用者，我希望 WASM 运行时重依赖完全隔离在默认关闭的可选 Cargo feature `wasm-sandbox` 之后，以便默认构建保持极速轻量、零横向依赖且三目标平台 `clippy` 门禁稳定通过。

## 实现决策

### 1. 五层依赖边界与 `PluginHostBridge` 轻量化设计

严格遵循 `.agents/rules/ironside-architecture.md` 的十一包五层单向依赖规则：

- `crates/plugins`（第 4 层）**仅依赖第 2 层 `ironside-core`**（以及纯序列化/校验依赖 `serde`、`serde_json`、`toml`、`semver`、`spdx`，加可选 `wasmtime`）。
- **零第 4 层横向依赖**：不依赖 `ironside-platform`、`ironside-render-gpu`、`ironside-render-terminal` 或 `ironside-protocol`。
- **不反向耦合第 3 层 `ironside-kernel`**：`crates/plugins` 所需的语义观测与动作调度数据结构（`SemanticSummary`、`SemanticSubtree`、`SubtreeQuery`、`SemanticNode`、`SemanticKey`、`NativeIslandData`、`ActionRequest`、`ActionDescriptor`、`DispatchOutcome`、`ActionError`、`CapabilityPolicy`）已全部位于 `ironside-core`。因此在 `crates/plugins` 定义同步、对象安全的 **`PluginHostBridge` Trait**：

```rust
pub trait PluginHostBridge: Send {
    fn observe_summary(&self) -> Result<SemanticSummary, HostBridgeError>;
    fn query_node(&self, key: &SemanticKey) -> Result<Option<SemanticNode>, HostBridgeError>;
    fn query_subtree(&self, query: &SubtreeQuery) -> Result<SemanticSubtree, HostBridgeError>;
    fn describe_action(&self, action: &str) -> Option<ActionDescriptor>;
    fn dispatch_action(&mut self, request: ActionRequest) -> Result<DispatchOutcome, ActionError>;
    fn declare_native_island(
        &mut self,
        plugin_id: &str,
        key: &SemanticKey,
        island: NativeIslandData,
    ) -> Result<(), HostBridgeError>;
    fn revoke_native_island(
        &mut self,
        plugin_id: &str,
        key: &SemanticKey,
    ) -> Result<(), HostBridgeError>;
}
```

- 在第 5 层 `crates/ui`（已同时依赖 `ironside-kernel` 与 `ironside-plugins`）提供薄装配胶水 `KernelPluginBridge`，将任意 `AgentKernel<A>` 映射为 `PluginHostBridge`，使插件提交的 **Action** 完整走入 `AgentKernel::dispatch` 的 6 步确定性管线（含 `expected_revision`、**EditLease**、**Capability**、**Approval** 与 **Action Log**）。

### 2. 版本化 WIT 接口草案（`crates/plugins/wit/ironside-plugin.wit`）

基于 WebAssembly Component Model / WIT（WASI Preview 2 工具链基线），最小暴露面，**不导入** `wasi:filesystem`、`wasi:sockets`、`wasi:cli` 或 `wasi:clocks`：

```wit
package ironside:plugin@0.1.0;

interface types {
    enum log-level {
        trace,
        debug,
        info,
        warn,
        error,
    }

    enum host-error-code {
        permission-denied,
        invalid-argument,
        not-found,
        revision-conflict,
        lease-conflict,
        payload-too-large,
        extension-point-not-found,
        host-unavailable,
        internal,
    }

    record host-error {
        code: host-error-code,
        message: string,
    }

    record plugin-context {
        plugin-id: string,
        host-api-version: string,
        granted-capabilities: list<string>,
    }

    record semantic-summary-view {
        revision: u64,
        total-nodes: u32,
        pending-approvals: u32,
        summary-json: string,
    }

    record semantic-node-view {
        key: string,
        role: string,
        label: option<string>,
        value: option<string>,
        description: option<string>,
        fallback-summary: option<string>,
        actions: list<string>,
        child-keys: list<string>,
    }

    record action-call {
        action: string,
        target: option<string>,
        params-json: string,
        expected-revision: option<u64>,
    }

    record action-applied {
        revision: u64,
        output-json: string,
    }

    record pending-approval-info {
        approval-id: u64,
        impact-summary: string,
    }

    variant action-result {
        applied(action-applied),
        pending-approval(pending-approval-info),
    }

    record contribution-spec {
        extension-point: string,
        data-json: string,
    }

    record native-island-spec {
        key: string,
        host-kind: string,
        title: option<string>,
        interactive: bool,
    }
}

interface semantic-read {
    use types.{host-error, semantic-node-view, semantic-summary-view};

    observe-summary: func() -> result<semantic-summary-view, host-error>;
    get-node: func(key: string) -> result<option<semantic-node-view>, host-error>;
    query-subtree: func(
        root-key: option<string>,
        roles: option<list<string>>,
        offset: u32,
        limit: option<u32>,
    ) -> result<string, host-error>;
}

interface action-dispatch {
    use types.{action-call, action-result, host-error};

    dispatch: func(call: action-call) -> result<action-result, host-error>;
}

interface extension-registry {
    use types.{contribution-spec, host-error};

    register-contribution: func(spec: contribution-spec) -> result<string, host-error>;
    unregister-contribution: func(contribution-id: string) -> result<_, host-error>;
    list-extension-points: func() -> result<list<string>, host-error>;
}

interface native-island {
    use types.{host-error, native-island-spec};

    declare-island: func(spec: native-island-spec) -> result<_, host-error>;
    revoke-island: func(key: string) -> result<_, host-error>;
}

interface diagnostics {
    use types.{log-level};

    log: func(level: log-level, message: string);
}

interface lifecycle {
    use types.{plugin-context};

    on-init: func(ctx: plugin-context) -> result<_, string>;
    on-activate: func() -> result<_, string>;
    on-deactivate: func() -> result<_, string>;
    on-unload: func();
}

world ironside-plugin {
    import semantic-read;
    import action-dispatch;
    import extension-registry;
    import native-island;
    import diagnostics;

    export lifecycle;
}
```

设计要点：
- 结构化元字段采用原生 WIT 类型以提供强 ABI 约束；动态开放 JSON 载荷（`params-json`、`output-json`、`data-json`、`summary-json`）通过受单次调用字节上限保护的 UTF-8 JSON 字符串透传，既匹配 `ironside-core` 的 `serde_json::Value` 与 JSON Schema Draft 2020-12，也规避 WIT 无法定义无限递归 JSON 值类型的限制。
- `on-unload` 为尽力清理导出口（不返回业务错误），宿主在调用后无论其是否 trap 均强制丢弃 `Store` 并完成注册表与孤岛回收。

### 3. `PluginManifest` 单一真源校验（SemVer 2.0.0 + SPDX + JSON Schema）

- **`crates/core/src/agent/plugin_manifest.rs`**：
  - 保留作为全仓库 `PluginManifest` 单一数据模型与 JSON Schema Draft 2020-12 真源，不引入重校验依赖。
  - 在 `PluginInfo` 中补充 `license: String`（SPDX 许可证表达式，具体必填或可选见下方待确认决策点，推荐必填），并按需补充 `#[serde(default, skip_serializing_if = "Option::is_none")]` 的 `description` / `author` 与 `PluginMetadata` 对齐。
  - 在 `#[cfg(feature = "schema")]` 下为 `version`（SemVer 2.0.0 模式）、`api`（非空范围）、`license`（非空 SPDX 字符串）与 `id`（合法逆域名/标识符模式）输出更严格的 Schema 约束，确保 `crates/protocol/src/schema.rs` 导出的 `CoreSchemaName::PluginManifest` 经 Draft 2020-12 meta-schema 与正/反例实例回归验证。
- **`crates/plugins/src/manifest/validator.rs`**：
  - 引入纯 Rust 零 C 依赖的 **`semver = "1"`** 与 **`spdx = "0.10"`**（离线内嵌完整 SPDX License List 与布尔表达式解析器）。
  - 升级 `PluginVersion` 封装或兼容 `semver::Version`（支持主/次/修订号、预发布标签与构建元数据，同时保留 `major`/`minor`/`patch` 公开访问器与 `PluginVersion::new`/`parse` 兼容性）。
  - 校验链路：
    1. `plugin.id` 非空且仅含合法插件标识字符（如 `[a-z0-9._-]`），防止通配符注入或路径遍历；
    2. `plugin.version` 为严格 **SemVer 2.0.0**；
    3. `plugin.api` 为合法 `semver::VersionReq` 且匹配当前宿主常量 `HOST_PLUGIN_API_VERSION`；
    4. `plugin.license` 通过 `spdx::Expression::parse` 验证为合法 **SPDX** 许可证表达式；
    5. `dependencies[*].version` 为合法 `semver::VersionReq`；
    6. `capabilities` 与 `contributes[*].extension_point` 格式合法、无空串；
    7. 若声明 `targets` 非空，则支持校验当前运行平台是否命中目标列表。

### 4. 双重安全策略（Default-Deny `CapabilityPolicy`）与故障隔离

- **双重能力鉴权（加载期 + 运行期）**：
  - 标准内置插件能力命名空间约定：
    - `semantic.read`（只读观测 **Semantic Tree** 摘要/节点/子树，运行期以 `ActionRisk::Read` + 目标 `SemanticKey` 鉴权）
    - `extension.register` 或 `extension.register.<extension_point_id>`（向指定 **Extension Point** 注册贡献，运行期以 `ActionRisk::Write` 鉴权）
    - `island.declare`（声明/撤销 **Native View Island** 边界，运行期以 `ActionRisk::Write` + 目标 `SemanticKey` 鉴权）
    - 业务动作名或其 `<domain>.*` 模式（如 `todo.add`、`media.*`，运行期查询 `PluginHostBridge::describe_action` 获取真实 `ActionRisk`，再按 `(Actor::plugin(id), action, risk, target)` 实时评估）
  - **加载期最小权限收敛**：`PluginRuntime` 核验 Manifest 声明的每项 capability 是否获得 `CapabilityPolicy` 允许（未命中一律拒绝）；并将获批列表固化为该插件实例的 `granted_capabilities` 上限。
  - **运行期不可伪造与不可提权**：每次 WIT Host Import 调用时，宿主强制使用内部记录的受信任 `Actor::plugin(manifest.plugin.id)`，同时验证请求同时满足：**（1）落在插件 `granted_capabilities` 声明范围内** 与 **（2）实时通过 `CapabilityPolicy::evaluate`**（支持运行期动态撤销权限立即生效）。声明 `NativeIslandData` 时，宿主强制覆写 `provider_plugin_id = Some(trusted_plugin_id)`，杜绝冒充。
- **故障隔离与 `SandboxLimits` 资源配额**：
  - 所有 WASM 插件共享一个只读 `wasmtime::Engine`（启用 `consume_fuel(true)` 与 `epoch_interruption(true)`），每个插件实例拥有**完全隔离的独立 `Store<PluginStoreState>`**。
  - 定义 `SandboxLimits`：
    - `max_fuel_per_call: u64`（默认如 `1_000_000` 燃料单位，每次跨边界调用前通过 `store.set_fuel(...)` 重置，防止死循环与 CPU 饥饿）
    - `epoch_deadline_ticks: Option<u64>`（配置 `store.set_epoch_deadline(...)` + `epoch_deadline_trap()`，暴露显式 `WasmPluginEngine::increment_epoch()` 与可选宿主看门狗线程，既支撑 Sans-I/O 确定性超时测试也支持真实墙钟超时中断）
    - `max_memory_bytes: usize`（默认如 `16 * 1024 * 1024`，通过 `wasmtime::StoreLimitsBuilder` 实施 `ResourceLimiter`，阻断 `memory.grow` 内存炸弹）
    - `max_table_elements: usize`（默认如 `10_000`）与 `max_instances: usize`（默认如 `10`）
    - `max_host_payload_bytes: usize`（默认如 `256 * 1024`，在反序列化 JSON 前直接拦截超长字符串载荷）
  - **单插件故障自动隔离与清场**：一旦某插件触发 WASM trap、`Trap::OutOfFuel`、`Trap::Interrupt`（Epoch 超时）或内存增长超限错误，运行时捕获错误并映射为结构化 `PluginError`，将该插件标记为 `PluginState::Failed(reason)`，立即销毁其 `Store` 释放全部线性内存，自动调用 `RegistryHandle::revoke_all_for_plugin(id)` 与撤销其全部已声明的 `NativeIsland`；同一运行时内其他已加载插件的 `Store`、贡献与运行状态保持 100% 完好。

### 5. `RegistryHandle` 扩展点注册表设计

- 将 `ExtensionPointId` 升级为 `pub struct ExtensionPointId(Cow<'static, str>)`：保留既有 `pub const fn new(id: &'static str) -> Self` 常量构造兼容性（不破坏 `crates/ui/src/lib.rs` 重导出），同时新增 `from_owned` 运行期构造与格式校验。
- `RegistryHandle` 维护：
  - 已开放扩展点目录 `BTreeMap<ExtensionPointId, ExtensionPointDefinition>`（含 `description`、`required_capability`、`max_contributions_per_plugin`、`allow_multiple`）；
  - 贡献存储与按 `ExtensionPointId` / `PluginId` 的双向索引，条目为 `RegisteredContribution { id: ContributionId, plugin_id: PluginId, plugin_key: String, extension_point_id: ExtensionPointId, data: Value }`。
- 生命周期耦合：
  - 插件 `activate` 时自动注册 Manifest 中声明的 `contributes`（均经能力与配额校验；若注册失败则回滚该插件已注册条目并转入失败状态）；运行期亦可通过 WIT `extension-registry` 增量注册/注销；
  - 插件 `deactivate`、`unload` 或发生故障转入 `Failed` 时，`PluginRuntime` 统一执行 `registry.revoke_all_for_plugin(plugin_id)`，彻底消除悬空贡献。

### 6. Cargo Feature 隔离与三目标跨平台编译分析（Linux / Windows / macOS）

- **特性隔离策略**：
  - `crates/plugins/Cargo.toml` 定义：`[features] default = []`、`wasm-sandbox = ["dep:wasmtime"]`。
  - `wasmtime` 必须关闭全部非必要默认特性（禁用 `async`、`cache`、`debug-builtins`、`demangle`、`gc`、`parallel-compilation`、`pooling-allocator`、`profiling`、`threads`、`wat`），仅启用最小组合：
    `wasmtime = { version = "<锁定兼容 MSRV 1.85 的稳定版>", default-features = false, features = ["component-model", "cranelift", "runtime", "std"], optional = true }`。
- **跨目标编译与 Cranelift / Wasmtime 风险分析**：
  1. **默认构建零影响**：在默认特性下，`wasmtime` 完全不参与依赖解析，现有三条 `clippy` 门禁（本机 + `x86_64-unknown-linux-gnu` + `x86_64-pc-windows-msvc`）保持零增量耗时与 100% 稳定通过。
  2. **Cranelift 架构覆盖**：Cranelift 后端支持 `x86_64` 与 `aarch64` 两大主流桌面/服务器架构（覆盖 macOS Apple Silicon/Intel、Linux x86_64/arm64、Windows x86_64），在三大目标平台均可提供原生 JIT 执行与 fuel/epoch 插桩。
  3. **跨目标 `clippy --features wasm-sandbox` 的 C 胶水（`build.rs`）风险**：`wasmtime` 的运行时子 crate（如信号 trap 处理 `helpers.c` 或压缩依赖）在部分版本/特性下会通过 `cc` crate 在 `build.rs` 中调用目标平台 C 编译器。在 macOS 或 Linux 上运行 `cargo clippy --target x86_64-pc-windows-msvc --features wasm-sandbox` 时，`cargo clippy` 会执行 `build.rs`，若宿主机未安装对应目标的 C 交叉编译器（如 MSVC `cl.exe` 或 `x86_64-linux-gnu-gcc`），就会在构建脚本阶段直接报错。
  4. **应对方案**：
     - 在 Issue 03 首步实际锁定兼容 `rust-version = "1.85"` 的 `wasmtime` 版本并实测关闭 `signals-based-traps` 等可选特性后是否仍触发 `cc`；
     - 若存在无法绕过的目标 C `build.rs`，则明确区分验证路径：宿主机本机目标（及 CI Linux / Windows 原生 Runner）全量执行 `--features wasm-sandbox` 的 `clippy -D warnings` 与 `test`，跨目标无交叉 C 工具链的 `clippy` 维持默认特性全量检查，严禁用伪造 `#[cfg]` stub 掩盖平台差异。
  5. **`unsafe_code = "warn"` 门禁治理**：仓库根目录开启 `[workspace.lints.rust] unsafe_code = "warn"`。将 `wasmtime::component::bindgen!` 隔离在独立的 `crates/plugins/src/wasm/bindings.rs` 中，优先验证 `wasmtime` 宏自身生成的属性是否满足 0 警告；若宏展开代码触发 `unsafe_code` 警告，仅对该宏调用模块做最小粒度 `#[allow(unsafe_code)]` 并附简短注释说明原因，手写业务逻辑严格保持 0 `unsafe`。

### 7. `crates/plugins/src/` 子模块规划（严格 ≤ 500 行红线）

```text
crates/plugins/
├── Cargo.toml
├── wit/
│   └── ironside-plugin.wit            # 版本化 WIT 契约（package ironside:plugin@0.1.0）
├── src/
│   ├── lib.rs                         # 模块导出与特性门控汇总（≤ 80 行）
│   ├── error.rs                       # PluginError / RegistryError / HostBridgeError（≤ 200 行）
│   ├── api/
│   │   ├── mod.rs                     # PluginId、PluginVersion、PluginMetadata、CapabilityHandle、PluginLifecycle（≤ 300 行）
│   │   ├── bridge.rs                  # PluginHostBridge Trait 与语义/孤岛桥接 DTO（≤ 220 行）
│   │   ├── registry.rs                # ExtensionPointId、ExtensionPointDefinition、RegistryHandle（≤ 320 行）
│   │   └── tests.rs                   # API 与注册表单测（≤ 300 行）
│   ├── manifest/
│   │   ├── mod.rs                     # 复用 PluginManifest + TOML 扩展（≤ 120 行）
│   │   ├── validator.rs               # SemVer 2.0.0 / VersionReq / SPDX / 目标与能力校验（≤ 320 行）
│   │   └── tests.rs                   # 清单正反例单测（≤ 250 行）
│   ├── runtime/
│   │   ├── mod.rs                     # PluginRuntime、PluginState、SandboxLimits、生命周期与故障隔离编排（≤ 420 行）
│   │   ├── static_loader.rs           # Static 插件装载适配器（≤ 180 行）
│   │   └── tests.rs                   # 运行时生命周期与权限回收单测（≤ 300 行）
│   └── wasm/                          # #[cfg(feature = "wasm-sandbox")] 特性隔离目录
│       ├── mod.rs                     # WasmPluginEngine、WasmPluginInstance、Fuel/Epoch/StoreLimits 管理（≤ 350 行）
│       ├── bindings.rs                # wasmtime::component::bindgen! 与 WIT↔core 类型映射（≤ 280 行）
│       └── host_impl.rs               # WIT Host Import 实现、实时双重鉴权与载荷限额（≤ 350 行）
└── tests/
    ├── registry_and_manifest.rs       # 默认特性集成测试
    └── wasm_sandbox_integration.rs    # #[cfg(feature = "wasm-sandbox")] 离线沙箱集成测试
```

## 测试决策

- **什么构成好测试**：仅针对公开协议边界验证真实可观察行为——真实 TOML/JSON 清单文本、真实 JSON Schema Draft 2020-12 校验器、真实合法 WASM Component 字节流在真实 Wasmtime 沙箱中执行的结果、以及接入真实 `AgentKernel` 后的 **Revision** / **Action Log** / **Approval** / **EditLease** / **RegistryHandle** 状态变化；不测试内部私有字段或跳过沙箱引擎的假桩。
- **100% 离线 WASM Component 测试 Seam 方案对比与选型**：
  - **推荐方案（方案 A — `dev-dependencies` 纯 Rust 内存实时编码）**：在 `crates/plugins` 的 `[dev-dependencies]` 中引入纯 Rust、零外部工具链依赖的 `wat` + `wit-parser` + `wit-component`。测试辅助模块直接解析仓库真源 `crates/plugins/wit/ironside-plugin.wit`，将几十行可读 WAT（实现最小 Canonical ABI 导出与主机导入调用）经 `wit_component::embed_component_metadata` 与 `ComponentEncoder` 在内存中即时编译为合法 WASM Component 字节流（每个仅数百字节，毫秒级生成）。
    - **优势**：100% 离线确定性、零预编译二进制入库（易于 Code Review 与安全审计）、无需 CI 额外安装 `wasm32-wasip2` target 或 `cargo-component` CLI、WIT 接口变更时测试自动联动校验、可按用例灵活定制死循环/内存炸弹/越权探测/正常业务组件。
  - **备选方案（方案 B — 仓库内置小型预编译 `.wasm` fixture）**：使用独立 guest crate 编译后提交 `.wasm` 二进制。优势是覆盖真实 Rust `wit-bindgen` guest 产物；劣势是引入不可读二进制（约 300–500 KB）且每次修改 WIT 都需本机安装 `wasm32-wasip2` 重新生成。
- **三大测试 Seam 与必测场景清单**：
  1. **契约与注册表 Seam（默认特性，`cargo test --workspace` 始终运行）**：
     - 合法/非法 **SemVer 2.0.0**（含预发布、构建元数据、非法前导零、畸形 `VersionReq`）与合法/非法 **SPDX**（含 `MIT OR Apache-2.0`、`Apache-2.0 WITH LLVM-exception`、未知许可证 ID）清单拒绝；
     - `crates/protocol` 对 `CoreSchemaName::PluginManifest` 的 Draft 2020-12 meta-schema 与实例正/反例校验；
     - `RegistryHandle` 扩展点定义、能力拦截、单插件配额上限、停用/卸载/故障自动回收与防悬空验证。
  2. **离线 WASM Component 沙箱 Seam（`--features wasm-sandbox`）**：
     - **全链路正例**：加载 → 初始化 → 激活 → 读取 `SemanticKey` 摘要与节点 → 提交受控 **Action** → 注册 **Extension Point** 贡献 → 声明 **Native View Island** → 停用/卸载自动清空贡献；
     - **越权拦截**：未授权只读前缀、未授权 **Action**、尝试超出 Manifest 能力声明范围提权、未授权扩展点注册与未授权孤岛声明均返回 `permission-denied` 且宿主状态零变更；
     - **死循环燃料与超时隔离**：无限循环 WASM 组件在 `on-activate` 中分别被燃料耗尽（`FuelExhausted`）与 Epoch 超时中断（`ExecutionTimeout`）精准终止并标记为 `Failed`；
     - **内存超限隔离**：持续 `memory.grow` 超过 `SandboxLimits.max_memory_bytes` 被 `ResourceLimiter` 拦截并隔离为 `Failed`；
     - **多插件故障隔离**：同一 `PluginRuntime` 内同时运行健康插件 A 与故障插件 B，触发 B trap/超限崩溃后，B 的贡献被自动清场，而 A 保持 `Running` 且后续语义查询与 **Action** 提交完全正常。
  3. **跨层 `AgentKernel` 端到端闭环 Seam（`crates/ui`，通过 `KernelPluginBridge`）**：
     - 将真实 `AgentKernel<TodoKernelApp>` 接入 `PluginRuntime`，验证插件提交低风险 `todo.add` 产生 `Revision` 递增与 `Actor::plugin(...)` 的 **Action Log** 审计记录、高风险 `todo.delete` 挂起为原生 **Approval** 单并经人类裁决执行、活动 **EditLease** 保护下插件写入被正确拦截。

## Out of Scope

- Native Dynamic Library（`.so` / `.dylib` / `.dll`）C ABI 动态插件加载器（按 `ADR-003` 归属后期可选阶段）
- 插件包归档分发格式（如 `.irpkg` 压缩包）、数字签名验证与远程插件市场拉取
- 移动端（Android / iOS / HarmonyOS）上 WASM Runtime 的 AOT 预编译与实机验证（保留给独立移动端宿主验证阶段）
- 插件自定义 **Widget** / **Component** 渲染节点工厂与跨 WASM 边界的 GPU 绘制指令透传（当前阶段仅通过 **Semantic Tree**、**Action**、**Extension Point** 与 **Native View Island** 边界契约交互）
- HTTP / OpenAPI / SSE 远端网关（阶段 2A）与音视频解码 Provider（阶段 2C）

## 待用户确认的决策点

请在正式进入实现（将 Issue 状态推进至 `ready-for-agent`）前确认以下五项关键权衡：

1. **`PluginInfo.license`（SPDX）字段在 `ironside-core` 中是必填还是可选？**
   - **推荐（选项 A）**：在 `ironside_core::agent::PluginInfo` 中直接设为**必填 `pub license: String`**，与 `ADR-0014` 强制 SPDX 基线保持完全一致，同步更新 Schema 与现有 3 处测试 fixture。
   - **备选（选项 B）**：设为 `Option<String>`，仅对 `runtime = "wasm"` 插件在加载期强制要求非空合法 SPDX。
2. **启用 `--features wasm-sandbox` 时的跨目标 `clippy` 门禁策略**：
   - 默认构建（关闭 `wasm-sandbox`）继续 100% 跑通本机 + Linux + Windows 三目标 `clippy`。
   - **推荐**：在 Issue 03 锁定兼容 Rust `1.85` 的 `wasmtime` 最小特性集并实测是否存在 `cc` 交叉 C 编译依赖；若无 C 交叉依赖则三目标均跑 `--features wasm-sandbox`，若存在则宿主机本机目标与 CI 原生 Linux/Windows 环境跑 `--features wasm-sandbox`，跨目标无交叉 C 工具链环境继续跑默认特性全量检查。
3. **离线 WASM Component 测试 Fixture 构造方式**：
   - **推荐（选项 A）**：使用 `dev-dependencies` 纯 Rust（`wat` + `wit-parser` + `wit-component`）按真源 `.wit` 在测试期内存编码极简合法 Component（零二进制入库、零 `wasm32-wasip2` 工具链依赖）。
   - **备选（选项 B）**：向仓库提交小型预编译 `.wasm` 二进制 fixture。
4. **加载期遇到 `CapabilityEffect::RequireApproval` 的语义**：
   - **推荐**：允许该 **Plugin** 完成加载（因为该能力未被 `Deny`），并在运行期每次实际触发对应 **Action** 时交由 **Agent Kernel** 走原生 **Approval** 挂起与人工裁决流程；是否确认采用该策略，还是要求加载期仅接受 `Allow`？
5. **`crates/plugins` 的 `publish` 状态与 MSRV（`rust-version = "1.85"`）边界**：
   - **推荐**：阶段 2B 保持 `crates/plugins/Cargo.toml` 为 `publish = false`，并优先锁定兼容 Rust `1.85` 的 `wasmtime` 稳定版本而不提升仓库 MSRV；如该版本 `wasmtime` 在 Component Model 关键能力上确需更高 MSRV，将在 Issue 03 锁版阶段显式汇报后再决定是否调整 MSRV。

## 补充说明

- 本规格严格遵循根目录 `GLOSSARY.md` 领域词汇、`ADR-003`、`ADR-0013`、`ADR-0014` 与 `.agents/rules/ironside-architecture.md` 的五层单向依赖及单文件 ≤ 500 行红线。
- 实施拆分为 5 个垂直切片 Issue，按依赖顺序存放在 `.scratch/wasm-plugin-runtime/issues/01-*.md` 至 `05-*.md`。
