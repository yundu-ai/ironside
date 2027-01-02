//! Native desktop OS capability host attachment and governed gateway helpers for [`DesktopApp`]
//! (ADR-0035).

use std::sync::Arc;

use ironside_core::agent::CapabilityPolicy;
use ironside_core::os_capabilities::{DeviceStateSnapshot, OsCapabilityHost, OsCapabilityResult};
use ironside_kernel::{KernelMountError, OsCapabilityGateway};
use ironside_platform::DesktopOsCapabilityHost;

use super::DesktopApp;

pub(super) fn default_desktop_os_capabilities() -> Arc<dyn OsCapabilityHost> {
    Arc::new(DesktopOsCapabilityHost::new())
}

impl DesktopApp {
    /// Returns the attached native OS capability host (defaults to [`DesktopOsCapabilityHost`]).
    pub fn os_capabilities(&self) -> &Arc<dyn OsCapabilityHost> {
        &self.os_capabilities
    }

    /// Replaces the attached OS capability host (e.g. for custom deep-link schemes or test doubles).
    pub fn set_os_capabilities(&mut self, host: Arc<dyn OsCapabilityHost>) {
        self.os_capabilities = host;
    }

    /// Queries the live OS device-state snapshot (power, battery, thermal, memory pressure) from
    /// the attached capability host.
    pub fn device_state(&self) -> OsCapabilityResult<DeviceStateSnapshot> {
        self.os_capabilities.device_state_snapshot()
    }

    /// Mounts an `AgentKernel`-governed [`OsCapabilityGateway`] backed by this desktop host's
    /// attached [`OsCapabilityHost`] using a strict Default-Deny capability policy.
    pub fn os_capability_gateway_default_deny(
        &self,
    ) -> Result<OsCapabilityGateway<Arc<dyn OsCapabilityHost>>, KernelMountError> {
        OsCapabilityGateway::default_deny(Arc::clone(&self.os_capabilities))
    }

    /// Mounts an `AgentKernel`-governed [`OsCapabilityGateway`] backed by this desktop host's
    /// attached [`OsCapabilityHost`] with an explicit [`CapabilityPolicy`].
    pub fn os_capability_gateway(
        &self,
        policy: CapabilityPolicy,
    ) -> Result<OsCapabilityGateway<Arc<dyn OsCapabilityHost>>, KernelMountError> {
        OsCapabilityGateway::new(Arc::clone(&self.os_capabilities), policy)
    }
}
