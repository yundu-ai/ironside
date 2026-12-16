//! OpenTelemetry semantic conventions, kernel/protocol observers, offline memory test seam,
//! and optional pure-Rust OTLP/HTTP Protobuf export (`feature = "otel"` / `feature = "otel-otlp"`).

pub mod context;
pub mod http_bridge;
pub mod kernel;
#[cfg(feature = "otel-otlp")]
pub mod otlp;
pub mod protocol;
pub mod semconv;
pub mod testing;

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ironside_kernel::KernelAppMetadata;
use opentelemetry::metrics::MeterProvider;
use opentelemetry::trace::TracerProvider;
use opentelemetry::{InstrumentationScope, KeyValue};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::trace::SdkTracerProvider;

pub use http_bridge::{
    HttpObservabilityBridge, HttpRequestOutcomeMeta, HttpRequestSpanMeta, HttpSpanToken,
    OtelHttpBridge,
};
pub use kernel::OtelKernelTraceObserver;
#[cfg(feature = "otel-otlp")]
pub use otlp::{DEFAULT_OTLP_HTTP_ENDPOINT, OtlpExporterConfig};
pub use protocol::OtelProtocolTelemetry;
pub use testing::{
    InMemoryMetricExporter, InMemorySpanExporter, InMemoryTelemetryHarness, RecordedHistogramPoint,
    RecordedMetric, RecordedMetricData, RecordedResourceMetrics, RecordedSumPoint,
    assert_no_secret_leak, span_attr,
};

use semconv::{
    ATTR_APP_ID, ATTR_APP_VERSION, ATTR_SERVICE_NAME, ATTR_SERVICE_VERSION,
    INSTRUMENTATION_SCOPE_NAME, INSTRUMENTATION_SCOPE_VERSION,
};

/// Minimal OpenTelemetry `Resource` attributes attached to an isolated [`OtelTelemetryBundle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtelResourceConfig {
    pub service_name: String,
    pub service_version: String,
    pub app_id: Option<String>,
    pub app_version: Option<String>,
}

impl Default for OtelResourceConfig {
    fn default() -> Self {
        Self {
            service_name: "ironside-protocol".to_string(),
            service_version: env!("CARGO_PKG_VERSION").to_string(),
            app_id: None,
            app_version: None,
        }
    }
}

impl OtelResourceConfig {
    pub fn new(service_name: impl Into<String>) -> Self {
        Self {
            service_name: service_name.into(),
            ..Self::default()
        }
    }

    pub fn with_service_version(mut self, version: impl Into<String>) -> Self {
        self.service_version = version.into();
        self
    }

    pub fn with_app_metadata(mut self, metadata: &KernelAppMetadata) -> Self {
        self.app_id = Some(metadata.id.clone());
        self.app_version = Some(metadata.version.clone());
        self
    }

    pub fn build_resource(&self) -> Resource {
        let mut attrs = Vec::with_capacity(4);
        attrs.push(KeyValue::new(ATTR_SERVICE_NAME, self.service_name.clone()));
        attrs.push(KeyValue::new(
            ATTR_SERVICE_VERSION,
            self.service_version.clone(),
        ));
        if let Some(app_id) = &self.app_id {
            attrs.push(KeyValue::new(ATTR_APP_ID, app_id.clone()));
        }
        if let Some(app_version) = &self.app_version {
            attrs.push(KeyValue::new(ATTR_APP_VERSION, app_version.clone()));
        }
        Resource::builder_empty().with_attributes(attrs).build()
    }
}

/// Errors raised while configuring, flushing, or shutting down an [`OtelTelemetryBundle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OtelInitError {
    InvalidEndpoint(String),
    InvalidConfig(String),
    ExporterBuild(String),
    FlushFailed(String),
    ShutdownFailed(String),
}

impl fmt::Display for OtelInitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEndpoint(msg) => write!(f, "invalid OTLP endpoint: {msg}"),
            Self::InvalidConfig(msg) => write!(f, "invalid OTel configuration: {msg}"),
            Self::ExporterBuild(msg) => write!(f, "failed to build OTel exporter: {msg}"),
            Self::FlushFailed(msg) => write!(f, "failed to flush OTel providers: {msg}"),
            Self::ShutdownFailed(msg) => write!(f, "failed to shut down OTel providers: {msg}"),
        }
    }
}

impl std::error::Error for OtelInitError {}

/// Instance-isolated OpenTelemetry SDK bundle managing providers, kernel/protocol observers, and
/// graceful `force_flush()` / `shutdown()` without mutating `opentelemetry::global`.
pub struct OtelTelemetryBundle {
    tracer_provider: SdkTracerProvider,
    meter_provider: SdkMeterProvider,
    kernel_observer: Arc<OtelKernelTraceObserver>,
    protocol_telemetry: Arc<OtelProtocolTelemetry>,
    http_bridge: Arc<OtelHttpBridge>,
    is_shutdown: AtomicBool,
}

impl OtelTelemetryBundle {
    /// Builds a bundle from caller-supplied SDK providers (never touches global singletons).
    pub fn from_providers(
        tracer_provider: SdkTracerProvider,
        meter_provider: SdkMeterProvider,
    ) -> Self {
        let scope = InstrumentationScope::builder(INSTRUMENTATION_SCOPE_NAME)
            .with_version(INSTRUMENTATION_SCOPE_VERSION)
            .build();
        let meter = meter_provider.meter_with_scope(scope.clone());
        let kernel_observer = Arc::new(OtelKernelTraceObserver::new(
            tracer_provider.tracer_with_scope(scope.clone()),
            &meter,
        ));
        let protocol_telemetry = Arc::new(OtelProtocolTelemetry::new(
            tracer_provider.tracer_with_scope(scope.clone()),
            &meter,
        ));
        let http_bridge = Arc::new(OtelHttpBridge::new(
            tracer_provider.tracer_with_scope(scope),
            &meter,
        ));

        Self {
            tracer_provider,
            meter_provider,
            kernel_observer,
            protocol_telemetry,
            http_bridge,
            is_shutdown: AtomicBool::new(false),
        }
    }

    /// Constructs a 100% offline, isolated in-memory telemetry harness for deterministic testing.
    pub fn in_memory(config: OtelResourceConfig) -> InMemoryTelemetryHarness {
        InMemoryTelemetryHarness::new(config)
    }

    /// Constructs a production bundle exporting traces and metrics via pure-Rust OTLP/HTTP Protobuf.
    #[cfg(feature = "otel-otlp")]
    pub fn with_otlp(config: OtlpExporterConfig) -> Result<Self, OtelInitError> {
        otlp::build_otlp_bundle(config)
    }

    pub fn tracer_provider(&self) -> &SdkTracerProvider {
        &self.tracer_provider
    }

    pub fn meter_provider(&self) -> &SdkMeterProvider {
        &self.meter_provider
    }

    pub fn kernel_observer(&self) -> Arc<OtelKernelTraceObserver> {
        Arc::clone(&self.kernel_observer)
    }

    pub fn protocol_telemetry(&self) -> Arc<OtelProtocolTelemetry> {
        Arc::clone(&self.protocol_telemetry)
    }

    pub fn http_bridge(&self) -> Arc<OtelHttpBridge> {
        Arc::clone(&self.http_bridge)
    }

    /// Flushes buffered spans and metrics from both SDK providers.
    pub fn force_flush(&self) -> Result<(), OtelInitError> {
        let mut errors = Vec::new();
        if let Err(err) = self.tracer_provider.force_flush() {
            errors.push(format!("trace flush: {err}"));
        }
        if let Err(err) = self.meter_provider.force_flush() {
            errors.push(format!("metric flush: {err}"));
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(OtelInitError::FlushFailed(errors.join("; ")))
        }
    }

    /// Gracefully flushes and shuts down both SDK providers.
    pub fn shutdown(self) -> Result<(), OtelInitError> {
        self.shutdown_inner()
    }

    fn shutdown_inner(&self) -> Result<(), OtelInitError> {
        if self.is_shutdown.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let mut errors = Vec::new();
        if let Err(err) = self.tracer_provider.shutdown() {
            errors.push(format!("trace shutdown: {err}"));
        }
        if let Err(err) = self.meter_provider.shutdown() {
            errors.push(format!("metric shutdown: {err}"));
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(OtelInitError::ShutdownFailed(errors.join("; ")))
        }
    }
}

impl Drop for OtelTelemetryBundle {
    fn drop(&mut self) {
        let _ = self.shutdown_inner();
    }
}

#[cfg(test)]
mod tests;
