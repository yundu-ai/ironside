# 01: PluginManifest 强化校验（SemVer 2.0.0 / SPDX / API 兼容性）与 JSON Schema 单一真源同步

**What to build:** 建立 `PluginManifest` 的单一真源强契约校验闭环：在 `ironside-core` 补齐 **SPDX** 许可证等元数据声明及 **JSON Schema Draft 2020-12** 约束导出，同时保持 `crates/core` 零重依赖；在 `crates/plugins` 引入纯 Rust 的 `semver` 与 `spdx` 校验器及统一结构化错误模块 `error.rs`，全面验证 **SemVer 2.0.0** 插件版本、依赖范围、宿主 `api` 兼容性范围与 **SPDX** 许可证表达式，并同步在 `crates/protocol` 完成 Schema 元模型与正/反例实例回归。

**Blocked by:** None

**Status:** done

- [x] 在 `crates/core/src/agent/plugin_manifest.rs` 为 `PluginInfo` 补充 `license`（SPDX 许可证标识，按 spec 确认结果设为必填或受控字段）及可选 `description` / `author` 字段，保持 `#[serde(deny_unknown_fields)]` 与 `crates/plugins/src/api.rs` 的 `PluginMetadata` 语义一致
- [x] 在 `crates/core/src/agent/plugin_manifest.rs` 的 `#[cfg(feature = "schema")]` 导出路径中补充 `id`、`version`（SemVer 2.0.0 模式）、`api`、`license` 的 JSON Schema Draft 2020-12 约束，确保 `crates/core` 不引入任何重运行时或校验库依赖
- [x] 在 `crates/plugins/src/error.rs` 建立统一结构化错误类型（`PluginError`、`ManifestValidationError`、`RegistryError`、`HostBridgeError`），替换现有散落的 `Result<_, String>` 契约并实现 `Display` + `std::error::Error`
- [x] 在 `crates/plugins/Cargo.toml` 引入纯 Rust、零 C 依赖的 `semver` 与 `spdx` 依赖；将 `crates/plugins/src/manifest.rs` 拆分为 `crates/plugins/src/manifest/{mod,validator,tests}.rs`，实现完整的 `validate_manifest(&PluginManifest, &HostManifestContext)` 校验器：
  - 校验 `plugin.id` 非空且符合合法标识符格式（拒绝空串、空白、路径分隔符与通配符注入）
  - 校验 `plugin.version` 为严格 **SemVer 2.0.0**（支持预发布与构建元数据，拒绝非法前导零或残缺段）
  - 校验 `plugin.api` 为合法 `semver::VersionReq` 并验证与宿主常量 `HOST_PLUGIN_API_VERSION` 兼容
  - 校验 `plugin.license` 通过 `spdx::Expression::parse` 验证（支持单许可证、`OR`/`AND`/`WITH` 表达式，拒绝无效 SPDX ID）
  - 校验 `dependencies[*].version` 为合法 `semver::VersionReq`，且 `capabilities` / `contributes[*].extension_point` 非空合法
- [x] 升级 `PluginVersion` 解析能力以支持完整 **SemVer 2.0.0**（保留 `major`/`minor`/`patch` 访问与 `crates/ui/src/lib.rs` 现有重导出兼容）
- [x] 在 `crates/plugins/src/manifest/tests.rs` 与 `crates/protocol/tests/semantic_and_schema_contracts.rs` 补齐正/反例契约测试：覆盖合法 SemVer/SPDX、预发布版本、复合 SPDX 表达式、畸形 SemVer、不兼容 `api` 范围、非法 SPDX、未知字段与 Draft 2020-12 meta-schema 验证
- [x] 所有涉及生产源文件严格 ≤ 500 行，且 `cargo fmt --all -- --check`、三目标 `clippy` 与 `cargo test --workspace --locked` 全部通过

## Comments

- 已于 Wave 1 完成落地，并在阶段 2B 验收中修复 `crates/plugins/tests/registry_and_manifest.rs` 中 TOML 顶层键顺序并通过 `ironside-plugins` 全部单测与集成测试。
