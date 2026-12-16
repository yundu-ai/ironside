//! Pure-Rust OTLP/HTTP Protobuf exporter configuration and bundle builder (`feature = "otel-otlp"`).

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::time::Duration;

use opentelemetry_otlp::{
    MetricExporter, Protocol, SpanExporter, WithExportConfig, WithHttpConfig,
};
use opentelemetry_sdk::metrics::{PeriodicReader, SdkMeterProvider};
use opentelemetry_sdk::trace::{BatchConfigBuilder, BatchSpanProcessor, SdkTracerProvider};

use super::{OtelInitError, OtelResourceConfig, OtelTelemetryBundle};

pub const DEFAULT_OTLP_HTTP_ENDPOINT: &str = "http://127.0.0.1:4318";

/// Configuration for exporting traces and metrics over pure-Rust OTLP/HTTP Protobuf (`rustls`).
///
/// The custom [`fmt::Debug`] implementation redacts all HTTP header values (`<redacted>`) so
/// authentication tokens cannot leak through logs or error reports.
#[derive(Clone, PartialEq, Eq)]
pub struct OtlpExporterConfig {
    pub endpoint: String,
    pub headers: BTreeMap<String, String>,
    pub timeout: Duration,
    pub batch_max_queue_size: usize,
    pub batch_scheduled_delay: Duration,
    pub metric_export_interval: Duration,
    pub resource: OtelResourceConfig,
}

impl Default for OtlpExporterConfig {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_OTLP_HTTP_ENDPOINT.to_string(),
            headers: BTreeMap::new(),
            timeout: Duration::from_secs(10),
            batch_max_queue_size: 2048,
            batch_scheduled_delay: Duration::from_secs(5),
            metric_export_interval: Duration::from_secs(60),
            resource: OtelResourceConfig::default(),
        }
    }
}

impl OtlpExporterConfig {
    pub fn new(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
            ..Self::default()
        }
    }

    pub fn with_header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(key.into(), value.into());
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn with_batch_max_queue_size(mut self, size: usize) -> Self {
        self.batch_max_queue_size = size;
        self
    }

    pub fn with_batch_scheduled_delay(mut self, delay: Duration) -> Self {
        self.batch_scheduled_delay = delay;
        self
    }

    pub fn with_metric_export_interval(mut self, interval: Duration) -> Self {
        self.metric_export_interval = interval;
        self
    }

    pub fn with_resource(mut self, resource: OtelResourceConfig) -> Self {
        self.resource = resource;
        self
    }

    pub fn validate(&self) -> Result<(), OtelInitError> {
        let trimmed = self.endpoint.trim();
        if trimmed.is_empty() {
            return Err(OtelInitError::InvalidEndpoint(
                "OTLP endpoint must not be empty".to_string(),
            ));
        }
        let rest = trimmed
            .strip_prefix("http://")
            .or_else(|| trimmed.strip_prefix("https://"))
            .ok_or_else(|| {
                OtelInitError::InvalidEndpoint(
                    "OTLP HTTP endpoint must start with `http://` or `https://`".to_string(),
                )
            })?;
        let authority = rest.split('/').next().unwrap_or("");
        if authority.is_empty() || rest.chars().any(char::is_whitespace) {
            return Err(OtelInitError::InvalidEndpoint(
                "OTLP HTTP endpoint must contain a valid host authority".to_string(),
            ));
        }
        if self.timeout.is_zero() {
            return Err(OtelInitError::InvalidConfig(
                "OTLP timeout must be greater than zero".to_string(),
            ));
        }
        if self.batch_max_queue_size == 0 {
            return Err(OtelInitError::InvalidConfig(
                "OTLP batch_max_queue_size must be greater than zero".to_string(),
            ));
        }
        if self.batch_scheduled_delay.is_zero() || self.metric_export_interval.is_zero() {
            return Err(OtelInitError::InvalidConfig(
                "OTLP batch/metric intervals must be greater than zero".to_string(),
            ));
        }
        Ok(())
    }

    fn signal_endpoint(&self, suffix: &str) -> String {
        let base = self.endpoint.trim().trim_end_matches('/');
        if base.ends_with(suffix) {
            base.to_string()
        } else {
            format!("{base}{suffix}")
        }
    }
}

impl fmt::Debug for OtlpExporterConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redacted_headers: BTreeMap<&str, &str> = self
            .headers
            .keys()
            .map(|k| (k.as_str(), "<redacted>"))
            .collect();
        f.debug_struct("OtlpExporterConfig")
            .field("endpoint", &self.endpoint)
            .field("headers", &redacted_headers)
            .field("timeout", &self.timeout)
            .field("batch_max_queue_size", &self.batch_max_queue_size)
            .field("batch_scheduled_delay", &self.batch_scheduled_delay)
            .field("metric_export_interval", &self.metric_export_interval)
            .field("resource", &self.resource)
            .finish()
    }
}

pub(crate) fn build_otlp_bundle(
    config: OtlpExporterConfig,
) -> Result<OtelTelemetryBundle, OtelInitError> {
    config.validate()?;

    let resource = config.resource.build_resource();
    let headers: HashMap<String, String> = config
        .headers
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let traces_endpoint = config.signal_endpoint("/v1/traces");
    let metrics_endpoint = config.signal_endpoint("/v1/metrics");

    let span_exporter = SpanExporter::builder()
        .with_http()
        .with_protocol(Protocol::HttpBinary)
        .with_endpoint(traces_endpoint)
        .with_timeout(config.timeout)
        .with_headers(headers.clone())
        .build()
        .map_err(|err| OtelInitError::ExporterBuild(err.to_string()))?;

    let batch_config = BatchConfigBuilder::default()
        .with_max_queue_size(config.batch_max_queue_size)
        .with_scheduled_delay(config.batch_scheduled_delay)
        .build();
    let batch_processor = BatchSpanProcessor::builder(span_exporter)
        .with_batch_config(batch_config)
        .build();

    let tracer_provider = SdkTracerProvider::builder()
        .with_resource(resource.clone())
        .with_span_processor(batch_processor)
        .build();

    let metric_exporter = MetricExporter::builder()
        .with_http()
        .with_protocol(Protocol::HttpBinary)
        .with_endpoint(metrics_endpoint)
        .with_timeout(config.timeout)
        .with_headers(headers)
        .build()
        .map_err(|err| OtelInitError::ExporterBuild(err.to_string()))?;

    let periodic_reader = PeriodicReader::builder(metric_exporter)
        .with_interval(config.metric_export_interval)
        .build();

    let meter_provider = SdkMeterProvider::builder()
        .with_resource(resource)
        .with_reader(periodic_reader)
        .build();

    Ok(OtelTelemetryBundle::from_providers(
        tracer_provider,
        meter_provider,
    ))
}

#[cfg(test)]
mod tests {
    use ironside_kernel::KernelAppMetadata;

    use super::*;

    #[test]
    fn rejects_empty_and_invalid_scheme_endpoints() {
        let empty = OtlpExporterConfig::new("   ");
        assert!(matches!(
            OtelTelemetryBundle::with_otlp(empty),
            Err(OtelInitError::InvalidEndpoint(_))
        ));

        let bad_scheme = OtlpExporterConfig::new("grpc://127.0.0.1:4317");
        assert!(matches!(
            OtelTelemetryBundle::with_otlp(bad_scheme),
            Err(OtelInitError::InvalidEndpoint(_))
        ));

        let missing_host = OtlpExporterConfig::new("http:///v1/traces");
        assert!(matches!(
            OtelTelemetryBundle::with_otlp(missing_host),
            Err(OtelInitError::InvalidEndpoint(_))
        ));
    }

    #[test]
    fn debug_output_redacts_all_header_values() {
        let secret = "Bearer SUPER_SECRET_OTLP_TOKEN_999";
        let cfg = OtlpExporterConfig::new("http://127.0.0.1:4318")
            .with_header("Authorization", secret)
            .with_header("X-Tenant-Secret", "TENANT_KEY_ABC");

        let rendered = format!("{cfg:?}");
        assert!(rendered.contains("Authorization"));
        assert!(rendered.contains("X-Tenant-Secret"));
        assert!(rendered.contains("<redacted>"));
        assert!(!rendered.contains(secret));
        assert!(!rendered.contains("TENANT_KEY_ABC"));
    }

    #[test]
    fn constructs_bundle_and_shuts_down_gracefully_with_unreachable_loopback() {
        let meta = KernelAppMetadata::new("demo.otlp", "Demo OTLP", "1.2.3");
        let cfg = OtlpExporterConfig::new("http://127.0.0.1:1")
            .with_timeout(Duration::from_millis(100))
            .with_batch_scheduled_delay(Duration::from_secs(60))
            .with_metric_export_interval(Duration::from_secs(60))
            .with_resource(OtelResourceConfig::new("ironside-otlp-test").with_app_metadata(&meta));

        let bundle = OtelTelemetryBundle::with_otlp(cfg).expect("otlp bundle builds cleanly");
        // Flushing or shutting down when no collector listens must never panic the host.
        let _ = bundle.force_flush();
        let _ = bundle.shutdown();
    }
}
