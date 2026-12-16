//! Zero-network, zero-tokio in-memory OpenTelemetry exporters and deterministic test harness.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use opentelemetry::KeyValue;
use opentelemetry::trace::Status;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::{OTelSdkError, OTelSdkResult};
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData, ResourceMetrics};
use opentelemetry_sdk::metrics::exporter::PushMetricExporter;
use opentelemetry_sdk::metrics::{PeriodicReader, SdkMeterProvider, Temporality};
use opentelemetry_sdk::trace::{SdkTracerProvider, SimpleSpanProcessor, SpanData, SpanExporter};

use super::http_bridge::OtelHttpBridge;
use super::kernel::OtelKernelTraceObserver;
use super::protocol::OtelProtocolTelemetry;
use super::{OtelInitError, OtelResourceConfig, OtelTelemetryBundle};

/// Pure-Rust in-memory [`SpanExporter`] paired with [`SimpleSpanProcessor`] for deterministic tests.
#[derive(Clone, Debug)]
pub struct InMemorySpanExporter {
    spans: Arc<Mutex<Vec<SpanData>>>,
    resource: Arc<Mutex<Resource>>,
    shutdown: Arc<AtomicBool>,
}

impl Default for InMemorySpanExporter {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemorySpanExporter {
    pub fn new() -> Self {
        Self {
            spans: Arc::new(Mutex::new(Vec::new())),
            resource: Arc::new(Mutex::new(Resource::builder_empty().build())),
            shutdown: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn finished_spans(&self) -> Vec<SpanData> {
        self.spans
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn resource(&self) -> Resource {
        self.resource
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| Resource::builder_empty().build())
    }

    pub fn reset(&self) {
        if let Ok(mut guard) = self.spans.lock() {
            guard.clear();
        }
    }

    pub fn is_shutdown(&self) -> bool {
        self.shutdown.load(Ordering::Relaxed)
    }
}

impl SpanExporter for InMemorySpanExporter {
    async fn export(&self, batch: Vec<SpanData>) -> OTelSdkResult {
        if self.shutdown.load(Ordering::Relaxed) {
            return Err(OTelSdkError::AlreadyShutdown);
        }
        self.spans
            .lock()
            .map(|mut guard| guard.extend(batch))
            .map_err(|_| OTelSdkError::InternalFailure("span exporter mutex poisoned".into()))
    }

    fn shutdown_with_timeout(&mut self, _timeout: Duration) -> OTelSdkResult {
        self.shutdown.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn set_resource(&mut self, resource: &Resource) {
        if let Ok(mut guard) = self.resource.lock() {
            *guard = resource.clone();
        }
    }
}

#[derive(Debug, Clone)]
pub struct RecordedSumPoint<T> {
    pub attributes: Vec<KeyValue>,
    pub value: T,
}

#[derive(Debug, Clone)]
pub struct RecordedHistogramPoint {
    pub attributes: Vec<KeyValue>,
    pub count: u64,
    pub sum: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Debug, Clone)]
pub enum RecordedMetricData {
    SumU64(Vec<RecordedSumPoint<u64>>),
    SumI64(Vec<RecordedSumPoint<i64>>),
    SumF64(Vec<RecordedSumPoint<f64>>),
    HistogramF64(Vec<RecordedHistogramPoint>),
    Other,
}

#[derive(Debug, Clone)]
pub struct RecordedMetric {
    pub name: String,
    pub unit: String,
    pub description: String,
    pub data: RecordedMetricData,
}

#[derive(Debug, Clone)]
pub struct RecordedResourceMetrics {
    pub resource_attributes: Vec<KeyValue>,
    pub metrics: Vec<RecordedMetric>,
}

/// Pure-Rust in-memory [`PushMetricExporter`] storing owned metric snapshots for deterministic tests.
#[derive(Clone, Debug)]
pub struct InMemoryMetricExporter {
    snapshots: Arc<Mutex<Vec<RecordedResourceMetrics>>>,
    temporality: Temporality,
    shutdown: Arc<AtomicBool>,
}

impl Default for InMemoryMetricExporter {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryMetricExporter {
    pub fn new() -> Self {
        Self {
            snapshots: Arc::new(Mutex::new(Vec::new())),
            temporality: Temporality::Cumulative,
            shutdown: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn finished_metrics(&self) -> Vec<RecordedResourceMetrics> {
        self.snapshots
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn latest_metrics(&self) -> Option<RecordedResourceMetrics> {
        self.snapshots
            .lock()
            .ok()
            .and_then(|guard| guard.last().cloned())
    }

    pub fn reset(&self) {
        if let Ok(mut guard) = self.snapshots.lock() {
            guard.clear();
        }
    }

    pub fn sum_u64(&self, metric_name: &str, required_attrs: &[(&str, &str)]) -> u64 {
        let Some(snapshot) = self.latest_metrics() else {
            return 0;
        };
        snapshot
            .metrics
            .iter()
            .filter(|m| m.name == metric_name)
            .map(|m| match &m.data {
                RecordedMetricData::SumU64(points) => points
                    .iter()
                    .filter(|pt| matches_all_attrs(&pt.attributes, required_attrs))
                    .map(|pt| pt.value)
                    .sum::<u64>(),
                _ => 0,
            })
            .sum()
    }

    pub fn histogram_count(&self, metric_name: &str, required_attrs: &[(&str, &str)]) -> u64 {
        let Some(snapshot) = self.latest_metrics() else {
            return 0;
        };
        snapshot
            .metrics
            .iter()
            .filter(|m| m.name == metric_name)
            .map(|m| match &m.data {
                RecordedMetricData::HistogramF64(points) => points
                    .iter()
                    .filter(|pt| matches_all_attrs(&pt.attributes, required_attrs))
                    .map(|pt| pt.count)
                    .sum::<u64>(),
                _ => 0,
            })
            .sum()
    }
}

impl PushMetricExporter for InMemoryMetricExporter {
    async fn export(&self, metrics: &ResourceMetrics) -> OTelSdkResult {
        if self.shutdown.load(Ordering::Relaxed) {
            return Err(OTelSdkError::AlreadyShutdown);
        }
        let resource_attributes = metrics
            .resource()
            .iter()
            .map(|(k, v)| KeyValue::new(k.clone(), v.clone()))
            .collect();
        let mut recorded = Vec::new();
        for scope in metrics.scope_metrics() {
            for metric in scope.metrics() {
                let data = match metric.data() {
                    AggregatedMetrics::U64(MetricData::Sum(sum)) => RecordedMetricData::SumU64(
                        sum.data_points()
                            .map(|pt| RecordedSumPoint {
                                attributes: pt.attributes().cloned().collect(),
                                value: pt.value(),
                            })
                            .collect(),
                    ),
                    AggregatedMetrics::I64(MetricData::Sum(sum)) => RecordedMetricData::SumI64(
                        sum.data_points()
                            .map(|pt| RecordedSumPoint {
                                attributes: pt.attributes().cloned().collect(),
                                value: pt.value(),
                            })
                            .collect(),
                    ),
                    AggregatedMetrics::F64(MetricData::Sum(sum)) => RecordedMetricData::SumF64(
                        sum.data_points()
                            .map(|pt| RecordedSumPoint {
                                attributes: pt.attributes().cloned().collect(),
                                value: pt.value(),
                            })
                            .collect(),
                    ),
                    AggregatedMetrics::F64(MetricData::Histogram(hist)) => {
                        RecordedMetricData::HistogramF64(
                            hist.data_points()
                                .map(|pt| RecordedHistogramPoint {
                                    attributes: pt.attributes().cloned().collect(),
                                    count: pt.count(),
                                    sum: pt.sum(),
                                    min: pt.min(),
                                    max: pt.max(),
                                })
                                .collect(),
                        )
                    }
                    _ => RecordedMetricData::Other,
                };
                recorded.push(RecordedMetric {
                    name: metric.name().to_string(),
                    unit: metric.unit().to_string(),
                    description: metric.description().to_string(),
                    data,
                });
            }
        }
        self.snapshots
            .lock()
            .map(|mut guard| {
                guard.push(RecordedResourceMetrics {
                    resource_attributes,
                    metrics: recorded,
                });
            })
            .map_err(|_| OTelSdkError::InternalFailure("metric exporter mutex poisoned".into()))
    }

    fn force_flush(&self) -> OTelSdkResult {
        Ok(())
    }

    fn shutdown_with_timeout(&self, _timeout: Duration) -> OTelSdkResult {
        self.shutdown.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn temporality(&self) -> Temporality {
        self.temporality
    }
}

/// Self-contained offline testing seam wrapping an [`OtelTelemetryBundle`] and its in-memory exporters.
pub struct InMemoryTelemetryHarness {
    bundle: OtelTelemetryBundle,
    span_exporter: InMemorySpanExporter,
    metric_exporter: InMemoryMetricExporter,
}

impl InMemoryTelemetryHarness {
    pub(crate) fn new(config: OtelResourceConfig) -> Self {
        let resource = config.build_resource();
        let span_exporter = InMemorySpanExporter::new();
        let tracer_provider = SdkTracerProvider::builder()
            .with_resource(resource.clone())
            .with_span_processor(SimpleSpanProcessor::new(span_exporter.clone()))
            .build();

        let metric_exporter = InMemoryMetricExporter::new();
        let periodic_reader = PeriodicReader::builder(metric_exporter.clone())
            .with_interval(Duration::from_secs(3600))
            .build();
        let meter_provider = SdkMeterProvider::builder()
            .with_resource(resource)
            .with_reader(periodic_reader)
            .build();

        let bundle = OtelTelemetryBundle::from_providers(tracer_provider, meter_provider);
        Self {
            bundle,
            span_exporter,
            metric_exporter,
        }
    }

    pub fn bundle(&self) -> &OtelTelemetryBundle {
        &self.bundle
    }

    pub fn kernel_observer(&self) -> Arc<OtelKernelTraceObserver> {
        self.bundle.kernel_observer()
    }

    pub fn protocol_telemetry(&self) -> Arc<OtelProtocolTelemetry> {
        self.bundle.protocol_telemetry()
    }

    pub fn http_bridge(&self) -> Arc<OtelHttpBridge> {
        self.bundle.http_bridge()
    }

    pub fn span_exporter(&self) -> &InMemorySpanExporter {
        &self.span_exporter
    }

    pub fn metric_exporter(&self) -> &InMemoryMetricExporter {
        &self.metric_exporter
    }

    pub fn flush(&self) -> Result<(), OtelInitError> {
        self.bundle.force_flush()
    }

    pub fn finished_spans(&self) -> Vec<SpanData> {
        self.span_exporter.finished_spans()
    }

    pub fn finished_metrics(&self) -> Vec<RecordedResourceMetrics> {
        self.metric_exporter.finished_metrics()
    }

    pub fn counter_sum(&self, metric_name: &str, required_attrs: &[(&str, &str)]) -> u64 {
        self.metric_exporter.sum_u64(metric_name, required_attrs)
    }

    pub fn histogram_count(&self, metric_name: &str, required_attrs: &[(&str, &str)]) -> u64 {
        self.metric_exporter
            .histogram_count(metric_name, required_attrs)
    }

    pub fn reset(&self) {
        self.span_exporter.reset();
        self.metric_exporter.reset();
    }

    pub fn shutdown(self) -> Result<(), OtelInitError> {
        self.bundle.shutdown()
    }
}

/// Scans every exported span (name, attributes, events, status) and metric (name, labels) to
/// assert that a sensitive sentinel string never leaked anywhere into OpenTelemetry telemetry.
pub fn assert_no_secret_leak(
    spans: &[SpanData],
    metrics: &[RecordedResourceMetrics],
    sentinel: &str,
) {
    for span in spans {
        assert!(
            !span.name.contains(sentinel),
            "sentinel leaked in span name `{}`",
            span.name
        );
        if let Status::Error { description } = &span.status {
            assert!(
                !description.contains(sentinel),
                "sentinel leaked in span status `{description}`"
            );
        }
        for kv in &span.attributes {
            let rendered = format!("{}={}", kv.key.as_str(), kv.value.as_str());
            assert!(
                !rendered.contains(sentinel),
                "sentinel leaked in span `{}` attribute `{rendered}`",
                span.name
            );
        }
        for event in span.events.iter() {
            assert!(
                !event.name.contains(sentinel),
                "sentinel leaked in event name `{}`",
                event.name
            );
            for kv in &event.attributes {
                let rendered = format!("{}={}", kv.key.as_str(), kv.value.as_str());
                assert!(
                    !rendered.contains(sentinel),
                    "sentinel leaked in event `{}` attribute `{rendered}`",
                    event.name
                );
            }
        }
    }

    for snapshot in metrics {
        check_kv_slice(&snapshot.resource_attributes, "resource", sentinel);
        for metric in &snapshot.metrics {
            assert!(
                !metric.name.contains(sentinel),
                "sentinel leaked in metric name `{}`",
                metric.name
            );
            match &metric.data {
                RecordedMetricData::SumU64(pts) => {
                    for pt in pts {
                        check_kv_slice(&pt.attributes, &metric.name, sentinel);
                    }
                }
                RecordedMetricData::SumI64(pts) => {
                    for pt in pts {
                        check_kv_slice(&pt.attributes, &metric.name, sentinel);
                    }
                }
                RecordedMetricData::SumF64(pts) => {
                    for pt in pts {
                        check_kv_slice(&pt.attributes, &metric.name, sentinel);
                    }
                }
                RecordedMetricData::HistogramF64(pts) => {
                    for pt in pts {
                        check_kv_slice(&pt.attributes, &metric.name, sentinel);
                    }
                }
                RecordedMetricData::Other => {}
            }
        }
    }
}

fn check_kv_slice(attrs: &[KeyValue], owner: &str, sentinel: &str) {
    for kv in attrs {
        let rendered = format!("{}={}", kv.key.as_str(), kv.value.as_str());
        assert!(
            !rendered.contains(sentinel),
            "sentinel leaked in `{owner}` attribute `{rendered}`"
        );
    }
}

/// Helper to read a string-rendered attribute from a [`SpanData`].
pub fn span_attr(span: &SpanData, key: &str) -> Option<String> {
    span.attributes
        .iter()
        .find(|kv| kv.key.as_str() == key)
        .map(|kv| kv.value.as_str().into_owned())
}

fn matches_all_attrs(attrs: &[KeyValue], required: &[(&str, &str)]) -> bool {
    required.iter().all(|(k, v)| {
        attrs
            .iter()
            .any(|kv| kv.key.as_str() == *k && kv.value.as_str() == *v)
    })
}
