#![cfg(feature = "wasm-sandbox")]

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use ironside_core::agent::{
    ActionDescriptor, ActionRisk, Actor, ActorKind, ActorSelector, CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTreeBuilder,
};
use ironside_plugins::api::{
    ExtensionPointDefinition, ExtensionPointId, InMemoryHostBridge, PluginLogLevel,
};
use ironside_plugins::error::{ManifestValidationError, PluginError};
use ironside_plugins::manifest::{Contribution, PluginInfo, PluginManifest, RuntimeType};
use ironside_plugins::runtime::{PluginRuntime, PluginState, SandboxLimits};
use serde_json::json;

mod part_1;
mod part_2;
mod part_3;
mod part_4;

fn compile_component_from_wat(wat_source: &str) -> Vec<u8> {
    let mut core_wasm = wat::parse_str(wat_source).expect("WAT fixture must parse");
    let mut resolve = wit_parser::Resolve::default();
    let wit_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("wit");
    let (pkg, _) = resolve
        .push_dir(&wit_dir)
        .expect("crates/plugins/wit/ironside-plugin.wit must parse");
    let world = resolve
        .select_world(pkg, Some("ironside-plugin"))
        .expect("world `ironside-plugin` must exist in WIT");
    wit_component::embed_component_metadata(
        &mut core_wasm,
        &resolve,
        world,
        wit_component::StringEncoding::UTF8,
    )
    .expect("embed component-type custom section");
    wit_component::ComponentEncoder::default()
        .module(&core_wasm)
        .expect("attach core module")
        .validate(true)
        .encode()
        .expect("encode validated WASM Component")
}

struct DataBuilder {
    base: usize,
    bytes: Vec<u8>,
}

impl DataBuilder {
    fn new(base: usize) -> Self {
        Self {
            base,
            bytes: Vec::new(),
        }
    }

    fn push_str(&mut self, text: &str) -> (usize, usize) {
        let offset = self.base + self.bytes.len();
        self.bytes.extend_from_slice(text.as_bytes());
        (offset, text.len())
    }

    fn wat_data_segment(&self) -> String {
        let mut escaped = String::with_capacity(self.bytes.len() * 4);
        for &b in &self.bytes {
            use std::fmt::Write as _;
            let _ = write!(&mut escaped, "\\{b:02x}");
        }
        format!(r#"(data (i32.const {}) "{escaped}")"#, self.base)
    }
}

// Canonical ABI memory layout: 0..16 zeroed Ok(()) slot, 16..28 Err(msg) slot, 512..1536 scratch retptrs, heap >= 16384.
const COMMON_MEMORY_AND_REALLOC: &str = r#"
  (memory (export "memory") 1)
  (global $heap (mut i32) (i32.const 16384))
  (func (export "cabi_realloc")
    (param $old_ptr i32) (param $old_size i32) (param $align i32) (param $new_size i32)
    (result i32)
    (local $mask i32)
    (local $ptr i32)
    (local.set $mask (i32.sub (local.get $align) (i32.const 1)))
    (local.set $ptr
      (i32.and
        (i32.add (global.get $heap) (local.get $mask))
        (i32.xor (local.get $mask) (i32.const -1))))
    (global.set $heap (i32.add (local.get $ptr) (local.get $new_size)))
    (local.get $ptr))
  (func $err_result (param $ptr i32) (param $len i32) (result i32)
    (i32.store (i32.const 16) (i32.const 1))
    (i32.store (i32.const 20) (local.get $ptr))
    (i32.store (i32.const 24) (local.get $len))
    (i32.const 16))
"#;

fn wasm_manifest(
    id: &str,
    capabilities: Vec<&str>,
    contributes: Vec<Contribution>,
) -> PluginManifest {
    PluginManifest {
        plugin: PluginInfo {
            id: id.to_string(),
            name: format!("WASM Plugin {id}"),
            version: "1.0.0".to_string(),
            api: "^0.1".to_string(),
            license: "MIT OR Apache-2.0".to_string(),
            entry: "plugin.wasm".to_string(),
            runtime: RuntimeType::Wasm,
            targets: vec![],
            description: Some("Offline WASM integration test plugin".to_string()),
            author: Some("Ironside".to_string()),
        },
        dependencies: vec![],
        capabilities: capabilities.into_iter().map(str::to_string).collect(),
        contributes,
    }
}

fn demo_host_bridge() -> InMemoryHostBridge {
    let mut builder = SemanticTreeBuilder::new();
    let root = builder
        .set_root(
            SemanticNodeDraft::new(SemanticKey::new("app").unwrap(), SemanticRole::Document)
                .with_label("Workspace"),
        )
        .unwrap();
    let public = builder
        .add_child(
            root,
            SemanticNodeDraft::new(
                SemanticKey::new("app/public").unwrap(),
                SemanticRole::Section,
            )
            .with_label("Public Section"),
        )
        .unwrap();
    builder
        .add_child(
            public,
            SemanticNodeDraft::new(
                SemanticKey::new("app/public/item-1").unwrap(),
                SemanticRole::ListItem,
            )
            .with_label("First Todo")
            .with_action(ActionBinding::new("todo.add")),
        )
        .unwrap();
    builder
        .add_child(
            root,
            SemanticNodeDraft::new(
                SemanticKey::new("app/secret/token").unwrap(),
                SemanticRole::Text,
            )
            .with_label("Secret Token"),
        )
        .unwrap();

    InMemoryHostBridge::new()
        .with_tree(builder.build().unwrap())
        .with_action(ActionDescriptor::new(
            "todo.add",
            "Add Todo",
            "Creates a todo item",
            ActionRisk::Write,
            json!({ "type": "object" }),
        ))
        .with_action(ActionDescriptor::new(
            "todo.delete",
            "Delete Todo",
            "Deletes a todo item",
            ActionRisk::Destructive,
            json!({ "type": "object" }),
        ))
        .with_action(ActionDescriptor::new(
            "admin.wipe",
            "Admin Wipe",
            "Wipes workspace",
            ActionRisk::Destructive,
            json!({ "type": "object" }),
        ))
}

fn infinite_loop_component() -> Vec<u8> {
    let wat = format!(
        r#"
(module
  {COMMON_MEMORY_AND_REALLOC}
  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param i32 i32 i32 i32 i32 i32) (result i32)
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32)
    (loop $spin
      (br $spin))
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32)
    (i32.const 0))
  (func (export "ironside:plugin/lifecycle@0.1.0#on-unload"))
)
"#
    );
    compile_component_from_wat(&wat)
}
