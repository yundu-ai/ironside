//! Wasmtime Component Model plugin sandbox gated behind the `wasm-sandbox` feature.
//!
//! Plugins share a read-only [`WasmPluginEngine`] while each instance runs inside an isolated
//! `wasmtime::Store` enforcing fuel budgets, epoch deadlines, memory/table limits, and dual
//! runtime capability checks.

mod bindings;
mod host_impl;

use std::sync::mpsc;

use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Config, Engine, Store, Trap, UpdateDeadline};

use crate::api::{HostServices, PluginContext, PluginId};
use crate::error::PluginError;
use crate::runtime::{PluginBackend, SandboxLimits};

use bindings::{IronsidePlugin, map_plugin_context};
use host_impl::{HostCall, PluginStoreState, dispatch_host_call};

/// Embedded versioned WIT contract source (`package ironside:plugin@0.1.0`).
pub const WIT_CONTRACT_SOURCE: &str = include_str!("../../wit/ironside-plugin.wit");

const UNBOUNDED_EPOCH_STEP: u64 = 1_000_000;

/// Thread-safe handle for advancing the shared Wasmtime engine epoch from watchdog or test threads.
#[derive(Clone)]
pub struct EpochTicker {
    engine: Engine,
}

impl EpochTicker {
    pub fn increment(&self) {
        self.engine.increment_epoch();
    }

    pub fn advance_by(&self, ticks: u64) {
        for _ in 0..ticks {
            self.engine.increment_epoch();
        }
    }
}

impl std::fmt::Debug for EpochTicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EpochTicker").finish_non_exhaustive()
    }
}

/// Shared read-only Wasmtime engine and component linker template for WASM plugins.
pub struct WasmPluginEngine {
    engine: Engine,
    linker: Linker<PluginStoreState>,
}

impl WasmPluginEngine {
    /// Creates an engine configured with the Component Model, fuel metering, and epoch interruption.
    pub fn new() -> Result<Self, PluginError> {
        let mut config = Config::new();
        config.wasm_component_model(true);
        config.consume_fuel(true);
        config.epoch_interruption(true);

        let engine =
            Engine::new(&config).map_err(|err| PluginError::WasmCompile(err.to_string()))?;
        let mut linker = Linker::new(&engine);
        IronsidePlugin::add_to_linker::<_, HasSelf<_>>(&mut linker, |state| state)
            .map_err(|err| PluginError::WasmCompile(err.to_string()))?;

        Ok(Self { engine, linker })
    }

    pub fn increment_epoch(&self) {
        self.engine.increment_epoch();
    }

    pub fn epoch_ticker(&self) -> EpochTicker {
        EpochTicker {
            engine: self.engine.clone(),
        }
    }

    /// Compiles and instantiates a WASM component into an isolated `Store` bounded by `limits`.
    pub fn instantiate(
        &self,
        plugin_id: PluginId,
        plugin_key: &str,
        component_bytes: &[u8],
        limits: SandboxLimits,
    ) -> Result<WasmPluginInstance, PluginError> {
        let component = Component::new(&self.engine, component_bytes)
            .map_err(|err| PluginError::WasmCompile(err.to_string()))?;

        let state = PluginStoreState::new(&limits);
        let mut store = Store::new(&self.engine, state);
        store.limiter(|data| &mut data.limiter);
        configure_call_budgets(&mut store, &limits)?;

        let bindings = IronsidePlugin::instantiate(&mut store, &component, &self.linker)
            .map_err(|err| classify_instantiation_error(&store, &limits, plugin_key, err))?;

        Ok(WasmPluginInstance {
            plugin_id,
            plugin_key: plugin_key.to_string(),
            limits,
            store,
            bindings,
        })
    }
}

/// Isolated WASM component plugin instance owning its `Store` and linear memory.
pub struct WasmPluginInstance {
    plugin_id: PluginId,
    plugin_key: String,
    limits: SandboxLimits,
    store: Store<PluginStoreState>,
    bindings: IronsidePlugin,
}

impl WasmPluginInstance {
    fn invoke_scoped<T, F>(
        &mut self,
        host: &mut HostServices<'_>,
        call: F,
    ) -> Result<T, PluginError>
    where
        T: Send,
        F: FnOnce(&IronsidePlugin, &mut Store<PluginStoreState>) -> wasmtime::Result<T> + Send,
    {
        configure_call_budgets(&mut self.store, &self.limits)?;
        self.store.data_mut().limiter.memory_limit_exceeded = false;

        let (req_tx, req_rx) = mpsc::sync_channel::<HostCall>(0);
        let bindings = &self.bindings;
        let store = &mut self.store;

        let exec_result = std::thread::scope(|scope| {
            let worker = scope.spawn(move || {
                struct TxCleanup<'a>(&'a mut Store<PluginStoreState>);
                impl Drop for TxCleanup<'_> {
                    fn drop(&mut self) {
                        self.0.data_mut().host_tx = None;
                    }
                }

                store.data_mut().host_tx = Some(req_tx);
                let guard = TxCleanup(store);
                call(bindings, guard.0)
            });

            while let Ok(host_call) = req_rx.recv() {
                dispatch_host_call(host, host_call);
            }

            worker.join()
        });

        match exec_result {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(err)) => Err(classify_call_error(
                &self.store,
                &self.limits,
                &self.plugin_key,
                err,
            )),
            Err(_) => Err(PluginError::SandboxTrap {
                plugin_id: self.plugin_key.clone(),
                message: "wasm worker thread panicked".to_string(),
            }),
        }
    }
}

impl PluginBackend for WasmPluginInstance {
    fn on_init(
        &mut self,
        context: &PluginContext,
        host: &mut HostServices<'_>,
    ) -> Result<(), PluginError> {
        let wit_ctx = map_plugin_context(context);
        let guest_result = self.invoke_scoped(host, move |bindings, store| {
            bindings
                .ironside_plugin_lifecycle()
                .call_on_init(store, &wit_ctx)
        })?;
        guest_result.map_err(|reason| PluginError::LifecycleFailed {
            plugin_id: self.plugin_id,
            phase: "on_init",
            reason,
        })
    }

    fn on_activate(&mut self, host: &mut HostServices<'_>) -> Result<(), PluginError> {
        let guest_result = self.invoke_scoped(host, |bindings, store| {
            bindings.ironside_plugin_lifecycle().call_on_activate(store)
        })?;
        guest_result.map_err(|reason| PluginError::LifecycleFailed {
            plugin_id: self.plugin_id,
            phase: "on_activate",
            reason,
        })
    }

    fn on_deactivate(&mut self, host: &mut HostServices<'_>) -> Result<(), PluginError> {
        let guest_result = self.invoke_scoped(host, |bindings, store| {
            bindings
                .ironside_plugin_lifecycle()
                .call_on_deactivate(store)
        })?;
        guest_result.map_err(|reason| PluginError::LifecycleFailed {
            plugin_id: self.plugin_id,
            phase: "on_deactivate",
            reason,
        })
    }

    fn on_unload(&mut self, host: &mut HostServices<'_>) {
        let _ = self.invoke_scoped(host, |bindings, store| {
            bindings.ironside_plugin_lifecycle().call_on_unload(store)
        });
    }
}

fn configure_call_budgets(
    store: &mut Store<PluginStoreState>,
    limits: &SandboxLimits,
) -> Result<(), PluginError> {
    store
        .set_fuel(limits.max_fuel_per_call)
        .map_err(|err| PluginError::WasmCompile(format!("failed to configure fuel: {err}")))?;
    match limits.epoch_deadline_ticks {
        Some(ticks) => {
            store.epoch_deadline_trap();
            store.set_epoch_deadline(ticks);
        }
        None => {
            store.epoch_deadline_callback(|_| Ok(UpdateDeadline::Continue(UNBOUNDED_EPOCH_STEP)));
            store.set_epoch_deadline(UNBOUNDED_EPOCH_STEP);
        }
    }
    Ok(())
}

fn find_trap(err: &wasmtime::Error) -> Option<Trap> {
    if let Some(trap) = err.downcast_ref::<Trap>() {
        return Some(*trap);
    }
    err.chain()
        .find_map(|cause| cause.downcast_ref::<Trap>().copied())
}

fn classify_call_error(
    store: &Store<PluginStoreState>,
    limits: &SandboxLimits,
    plugin_key: &str,
    err: wasmtime::Error,
) -> PluginError {
    if store.data().limiter.memory_limit_exceeded {
        return PluginError::MemoryLimitExceeded {
            plugin_id: plugin_key.to_string(),
            max_bytes: limits.max_memory_bytes,
        };
    }
    match find_trap(&err) {
        Some(Trap::OutOfFuel) => PluginError::FuelExhausted {
            plugin_id: plugin_key.to_string(),
            limit: limits.max_fuel_per_call,
        },
        Some(Trap::Interrupt) => PluginError::ExecutionTimeout {
            plugin_id: plugin_key.to_string(),
        },
        _ => PluginError::SandboxTrap {
            plugin_id: plugin_key.to_string(),
            message: err.to_string(),
        },
    }
}

fn classify_instantiation_error(
    store: &Store<PluginStoreState>,
    limits: &SandboxLimits,
    plugin_key: &str,
    err: wasmtime::Error,
) -> PluginError {
    if store.data().limiter.memory_limit_exceeded {
        return PluginError::MemoryLimitExceeded {
            plugin_id: plugin_key.to_string(),
            max_bytes: limits.max_memory_bytes,
        };
    }
    match find_trap(&err) {
        Some(Trap::OutOfFuel) => PluginError::FuelExhausted {
            plugin_id: plugin_key.to_string(),
            limit: limits.max_fuel_per_call,
        },
        Some(Trap::Interrupt) => PluginError::ExecutionTimeout {
            plugin_id: plugin_key.to_string(),
        },
        Some(_) => PluginError::SandboxTrap {
            plugin_id: plugin_key.to_string(),
            message: err.to_string(),
        },
        None => PluginError::WasmCompile(err.to_string()),
    }
}
