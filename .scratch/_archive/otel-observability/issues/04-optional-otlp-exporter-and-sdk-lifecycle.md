# 04: 可选 `otel-otlp` 导出器与 SDK 生命周期管理

**What to build:** 在第 4 层 `crates/protocol`（`ironside-protocol`）新增默认关闭的子特性 `otel-otlp`，基于纯 Rust OTLP/HTTP Protobuf（零 `tonic`、零 `protoc`、零 OpenSSL C 依赖）封装面向生产 Collector 的批量 Span 与周期性指标导出器，完善 `OtelTelemetryBundle` 的 Resource 元数据注入、敏感 Header 脱敏打印与优雅 `force_flush` / `shutdown` 生命周期管理，确保全特性组合与三目标交叉编译稳定零告警。

**Blocked by:** `02: 协议层 otel 特性隔离、语义约定与内核 Span/指标导出器`

**Status:** done

## 目标文件与行数预算（单文件严格 ≤ 500 行）

- `Cargo.toml` 与 `crates/protocol/Cargo.toml`
- `crates/protocol/src/otel/otlp.rs`（新增，约 150 行）：`OtlpExporterConfig` 与 OTLP/HTTP Protobuf 导出装配
- `crates/protocol/src/otel/mod.rs`（更新后约 190 行）：统一初始化错误与优雅刷盘/停机生命周期

## 交付清单

- [x] **二级 Cargo Feature 与最小纯 Rust 依赖**：
  - 在 `crates/protocol/Cargo.toml` 新增默认关闭的子特性 `otel-otlp = ["otel", "dep:opentelemetry-otlp", "dep:tokio"]`，绝不污染 `default` 或纯本地 `otel` 特性
  - 锁定与 `opentelemetry` / `opentelemetry_sdk` 一致的 `opentelemetry-otlp` 版本，仅启用纯 Rust OTLP/HTTP Protobuf 导出（`http-proto` + 纯 Rust TLS/HTTP 客户端），严禁引入系统 `protoc` 或 C `openssl` 编译期依赖
- [x] **OTLP 配置与批处理导出器封装（`otel/otlp.rs`）**：
  - 定义 `OtlpExporterConfig`：支持配置 `endpoint`（默认 `http://127.0.0.1:4318`，校验非空 URL）、自定义认证/租户 `headers`、`timeout`、`batch_max_queue_size`、`batch_scheduled_delay`、`metric_export_interval` 及 Resource 属性（`service.name`、`service.version`、`ironside.app.id`、`ironside.app.version`）
  - 手写 `OtlpExporterConfig` 的 `Debug` 实现并对全部 `headers` 值掩码脱敏（输出 `<redacted>`），杜绝认证令牌经日志或错误消息明文泄露
  - 实现 `OtelTelemetryBundle::with_otlp(config: OtlpExporterConfig) -> Result<Self, OtelInitError>`，采用 `BatchSpanProcessor` 与 `PeriodicReader` 构造实例隔离的 `SdkTracerProvider` 与 `SdkMeterProvider`（不覆盖全局静态 Provider）
- [x] **优雅刷盘、停机与离线容错测试（`otel/{mod,otlp}.rs`）**：
  - 完善 `OtelTelemetryBundle::force_flush()` 与 `shutdown(self)` 生命周期管理，确保退出前尽量刷出内存队列并释放后台任务，且 Collector 不可达时绝不阻断或 panic 宿主业务 **Action**
  - 编写 100% 离线单测覆盖以下场景：
    - 非法空 `endpoint` 或错误协议前缀被 `OtelInitError` 明确拒绝
    - `OtlpExporterConfig` 含 `Authorization: Bearer ...` 头时 `format!("{config:?}")` 不含明文令牌且输出 `<redacted>`
    - 合法未监听环回地址配置成功构造 `OtelTelemetryBundle`、注入 `service.name`/`ironside.app.id` Resource 属性并完成无 panic 优雅 `shutdown()`
- [x] **分层与特性组合纯净度验证**：
  - 确认 `ironside-core`、`ironside-kernel` 依然零新增外部依赖，第 4 层各 crate 零横向依赖
  - 验证 `--no-default-features`、默认、`--features otel` 与 `--features otel-otlp` 四档特性均可无告警编译与测试

## 验收标准与质量门禁

- 执行以下全量门禁全部通过（0 error、0 warning）：
  - `cargo fmt --all -- --check`
  - `cargo check -p ironside-protocol --no-default-features --locked`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo clippy -p ironside-protocol --all-targets --features otel --locked -- -D warnings`
  - `cargo clippy -p ironside-protocol --all-targets --features otel-otlp --locked -- -D warnings`
  - Linux（`x86_64-unknown-linux-gnu`）与 Windows（`x86_64-pc-windows-msvc`）三目标交叉 `clippy -D warnings`（覆盖默认、`otel`、`otel-otlp`）
  - `cargo test --workspace --locked` 与 `cargo test -p ironside-protocol --features otel-otlp --locked`
- 扫描确认全部生产源文件严格 ≤ 500 行

## Comments
