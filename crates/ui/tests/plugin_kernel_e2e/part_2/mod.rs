#[cfg(feature = "wasm-sandbox")]
use super::*;

#[cfg(feature = "wasm-sandbox")]
mod todo_e2e;

#[cfg(feature = "wasm-sandbox")]
use ironside_plugins::runtime::SandboxLimits;
#[cfg(feature = "wasm-sandbox")]
use ironside_plugins::wasm::WIT_CONTRACT_SOURCE;

#[cfg(feature = "wasm-sandbox")]
fn compile_component_from_wat(wat_source: &str) -> Vec<u8> {
    let mut core_wasm = wat::parse_str(wat_source).expect("WAT fixture must parse");
    let mut resolve = wit_parser::Resolve::default();
    let pkg = resolve
        .push_str("ironside-plugin.wit", WIT_CONTRACT_SOURCE)
        .expect("WIT_CONTRACT_SOURCE must parse");
    let world = resolve
        .select_world(pkg, Some("ironside-plugin"))
        .expect("world `ironside-plugin` must exist");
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

#[cfg(feature = "wasm-sandbox")]
struct DataBuilder {
    base: usize,
    bytes: Vec<u8>,
}

#[cfg(feature = "wasm-sandbox")]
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
        for &byte in &self.bytes {
            use std::fmt::Write as _;
            let _ = write!(&mut escaped, "\\{byte:02x}");
        }
        format!(r#"(data (i32.const {}) "{escaped}")"#, self.base)
    }
}

// Canonical ABI memory layout: 0..16 Ok(()) slot, 16..28 Err(msg) slot, 512..1536 scratch retptrs, heap >= 16384.
#[cfg(feature = "wasm-sandbox")]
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

#[cfg(feature = "wasm-sandbox")]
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
            description: Some("Offline WASM E2E plugin for TodoKernelApp".to_string()),
            author: Some("Ironside".to_string()),
        },
        dependencies: vec![],
        capabilities: capabilities.into_iter().map(str::to_string).collect(),
        contributes,
    }
}

#[cfg(feature = "wasm-sandbox")]
#[test]
fn wasm_plugin_runtime_policy_revocation_blocks_read_and_dispatch_immediately() {
    let plugin_key = "org.ironside.todo-revoke-rt";
    let mut data = DataBuilder::new(2048);
    let (act_add_ptr, act_add_len) = data.push_str("todo.add");
    let (add_params_ptr, add_params_len) = data.push_str(r#"{"title":"运行时撤权测试"}"#);
    let (err_read_ptr, err_read_len) =
        data.push_str("revoked observe-summary was not permission-denied");
    let (err_dispatch_ptr, err_dispatch_len) =
        data.push_str("revoked dispatch was not permission-denied");
    let data_seg = data.wat_data_segment();

    let wat = format!(
        r#"
(module
  (import "ironside:plugin/semantic-read@0.1.0" "observe-summary"
    (func $observe_summary (param i32)))
  (import "ironside:plugin/action-dispatch@0.1.0" "dispatch"
    (func $dispatch (param i32 i32 i32 i32 i32 i32 i32 i32 i64 i32)))
  {COMMON_MEMORY_AND_REALLOC}
  {data_seg}

  (func (export "ironside:plugin/lifecycle@0.1.0#on-init")
    (param i32 i32 i32 i32 i32 i32) (result i32)
    (i32.const 0))

  (func (export "ironside:plugin/lifecycle@0.1.0#on-activate") (result i32)
    (i32.const 0))

  (func (export "ironside:plugin/lifecycle@0.1.0#on-deactivate") (result i32)
    ;; observe-summary returns result<semantic-summary-view, host-error>: Err tag @512=1, code @520=0.
    (call $observe_summary (i32.const 512))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 512)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 520)) (i32.const 0)))
      (then (return (call $err_result (i32.const {err_read_ptr}) (i32.const {err_read_len})))))

    (call $dispatch
      (i32.const {act_add_ptr}) (i32.const {act_add_len})
      (i32.const 0) (i32.const 0) (i32.const 0)
      (i32.const {add_params_ptr}) (i32.const {add_params_len})
      (i32.const 0) (i64.const 0)
      (i32.const 640))
    (if (i32.or
          (i32.ne (i32.load8_u (i32.const 640)) (i32.const 1))
          (i32.ne (i32.load8_u (i32.const 648)) (i32.const 0)))
      (then (return (call $err_result (i32.const {err_dispatch_ptr}) (i32.const {err_dispatch_len})))))
    (i32.const 0))

  (func (export "ironside:plugin/lifecycle@0.1.0#on-unload"))
)
"#
    );

    let component = compile_component_from_wat(&wat);
    let policy = todo_plugin_policy(plugin_key);
    let mut kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        KernelConfig::default().with_policy(policy.clone()),
    )
    .expect("mount TodoKernelApp");

    let mut runtime = PluginRuntime::with_policy(policy);
    let manifest = wasm_manifest(plugin_key, vec!["semantic.read", "todo.add"], vec![]);
    let plugin_id = runtime
        .load_wasm_plugin(manifest, &component, SandboxLimits::default())
        .expect("load wasm plugin");

    let mut bridge = KernelPluginBridge::new(&mut kernel);
    runtime
        .init_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("init succeeds");
    runtime
        .activate_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("activate succeeds");

    runtime.set_policy(CapabilityPolicy::default_deny());
    runtime
        .deactivate_plugin_with_bridge(plugin_id, &mut bridge)
        .expect("runtime policy revocation immediately blocks both semantic.read and dispatch");
    assert_eq!(bridge.kernel().revision(), Revision::initial());
    assert!(bridge.kernel().action_log().unwrap().is_empty());
}
