use crate::api::{HostServices, PluginContext, PluginLifecycle};
use crate::error::PluginError;

pub(crate) trait PluginBackend: Send {
    fn on_init(
        &mut self,
        context: &PluginContext,
        host: &mut HostServices<'_>,
    ) -> Result<(), PluginError>;

    fn on_activate(&mut self, host: &mut HostServices<'_>) -> Result<(), PluginError>;

    fn on_deactivate(&mut self, host: &mut HostServices<'_>) -> Result<(), PluginError>;

    fn on_unload(&mut self, host: &mut HostServices<'_>);
}

pub(crate) struct StaticPluginBackend {
    inner: Box<dyn PluginLifecycle>,
}

impl StaticPluginBackend {
    pub(crate) fn new(plugin: Box<dyn PluginLifecycle>) -> Self {
        Self { inner: plugin }
    }
}

impl PluginBackend for StaticPluginBackend {
    fn on_init(
        &mut self,
        context: &PluginContext,
        host: &mut HostServices<'_>,
    ) -> Result<(), PluginError> {
        self.inner
            .on_init(context, host)
            .map_err(|reason| PluginError::LifecycleFailed {
                plugin_id: context.plugin_id,
                phase: "on_init",
                reason,
            })
    }

    fn on_activate(&mut self, host: &mut HostServices<'_>) -> Result<(), PluginError> {
        self.inner
            .on_activate(host)
            .map_err(|reason| PluginError::LifecycleFailed {
                plugin_id: host.plugin_id(),
                phase: "on_activate",
                reason,
            })
    }

    fn on_deactivate(&mut self, host: &mut HostServices<'_>) -> Result<(), PluginError> {
        self.inner
            .on_deactivate(host)
            .map_err(|reason| PluginError::LifecycleFailed {
                plugin_id: host.plugin_id(),
                phase: "on_deactivate",
                reason,
            })
    }

    fn on_unload(&mut self, _host: &mut HostServices<'_>) {
        self.inner.on_unload();
    }
}
