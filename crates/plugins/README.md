# ironside-plugins

**English** | [简体中文](README.zh-CN.md)

Plugin extension API, manifest parser, capability gates, and host runtime for the [Ironside](https://github.com/yundu-ai/ironside) framework.

`ironside-plugins` sits at **Layer 4** of the Ironside workspace architecture and depends only on `ironside-core`, `semver`, `serde`, `serde_json`, `spdx`, and `toml` (plus optional `wasmtime` when the `wasm-sandbox` feature is enabled). It reuses the exact same `PluginManifest` and Default-Deny `CapabilityPolicy` contracts enforced by `ironside-kernel`, keeping plugin governance unified with Agent governance.

## Modules

| Module     | Responsibilities                                                                                                                                                                     |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `api`      | Versioned plugin host protocol: `PluginId`, `PluginVersion`, `PluginMetadata`, `ExtensionPointId`, `ContributionDescriptor`, `PluginContext`, `HostServices`, and `CapabilityHandle` |
| `error`    | Typed `PluginError` and `ManifestValidationError` diagnostics covering SemVer, SPDX license, target, capability, contribution point, and sandbox execution failures                  |
| `manifest` | Re-exports `PluginManifest`, `PluginInfo`, `Contribution`, `Dependency`, and `RuntimeType` from `ironside_core::agent`, plus `PluginManifestTomlExt` (`from_toml` / `to_toml`)       |
| `runtime`  | `PluginRuntime`, `PluginInstance`, and `PluginState` lifecycle management with SemVer/SPDX validation and Default-Deny `CapabilityPolicy` enforcement on load                        |
| `wasm`     | (`wasm-sandbox` feature) Wasmtime Component Model sandbox (`WasmPluginEngine`, `EpochTicker`, `WIT_CONTRACT_SOURCE`) with fuel budgets, epoch deadlines, and dual capability checks  |

## Feature Flags

| Feature        | Default | Dependencies | Description                                                                                                       |
| -------------- | ------- | ------------ | ----------------------------------------------------------------------------------------------------------------- |
| `wasm-sandbox` | No      | `wasmtime`   | Enables the Wasmtime Component Model (`ironside:plugin@0.1.0` WIT) plugin sandbox with fuel and epoch isolation   |

## Usage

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
        license: "Apache-2.0".into(),
        entry: "plugin.wasm".into(),
        runtime: RuntimeType::Wasm,
        targets: vec!["macos".into(), "linux".into()],
        description: None,
        author: None,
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
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Testing

```bash
cargo test -p ironside-plugins --locked
```

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
