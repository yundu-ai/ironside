# ironside-plugins

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 框架的插件扩展 API、清单解析器、权限门控与宿主运行时。

`ironside-plugins` 位于 Ironside 工作区架构的**第 4 层**，仅依赖 `ironside-core`、`serde`、`serde_json` 与 `toml`。它与 `ironside-kernel` 复用完全相同的 `PluginManifest` 与默认拒绝 `CapabilityPolicy` 契约，将插件治理与 Agent 权限治理统一于同一策略体系。

> **工作区状态**：当前通过 `publish = false` 暂缓公开发布，待 WASM Component Model / WIT 运行期沙箱完善后择机开放。

## 模块概览

| 模块       | 职责                                                                                                                                                                        |
| ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `api`      | 版本化插件宿主协议：`PluginId`、`PluginVersion`、`PluginMetadata`、`ExtensionPointId`、`ContributionDescriptor`、`PluginContext`、`HostServices` 与 `CapabilityHandle`      |
| `manifest` | 重新导出 `ironside_core::agent` 中的 `PluginManifest`、`PluginInfo`、`Contribution`、`Dependency`、`RuntimeType`，并提供 `PluginManifestTomlExt`（`from_toml` / `to_toml`） |
| `runtime`  | `PluginRuntime`、`PluginInstance` 与 `PluginState` 生命周期管理，在加载期执行 SemVer 校验与默认拒绝 `CapabilityPolicy` 核验                                                 |

## 使用示例

```rust
use ironside_core::agent::{ActorKind, ActorSelector, CapabilityPolicy, CapabilityRule};
use ironside_plugins::manifest::{PluginInfo, PluginManifest, PluginManifestTomlExt, RuntimeType};
use ironside_plugins::runtime::PluginRuntime;

let manifest = PluginManifest {
    plugin: PluginInfo {
        id: "com.example.hello".into(),
        name: "Hello Plugin".into(),
        version: "0.1.0".into(),
        api: "^0.1".into(),
        entry: "plugin.wasm".into(),
        runtime: RuntimeType::Wasm,
        targets: vec!["macos".into(), "linux".into()],
    },
    dependencies: vec![],
    capabilities: vec!["ui.panel.register".into()],
    contributes: vec![],
};

let toml_text = manifest.to_toml()?;
let parsed = PluginManifest::from_toml(&toml_text)?;

let policy = CapabilityPolicy::default_deny().with_rule(
    CapabilityRule::allow(ActorSelector::Kind { kind: ActorKind::Plugin })
        .with_action_pattern("ui.panel.*"),
);
let mut runtime = PluginRuntime::with_policy(policy);
let plugin_id = runtime.load_plugin(parsed)?;
assert_eq!(plugin_id.0, 1);
# Ok::<(), String>(())
```

## 测试

```bash
cargo test -p ironside-plugins --locked
```

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
