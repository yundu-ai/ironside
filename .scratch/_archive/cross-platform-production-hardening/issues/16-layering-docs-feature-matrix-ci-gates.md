# 16: 第 5 层拓扑纠偏、全仓单源文档/官网对齐、`FEATURE_MATRIX.md` 与 CI 全门禁

**What to build:** 收口架构治理与对外真相源：在根清单、架构规则、`xtask` 与全部文档中将 `ironside-devtools` 正式归正为第 5 层（门禁守卫第 4 层零横向依赖）；统一中英文 README、架构规则与官网 `apps/web` 的 16 包拓扑、版本号（`0.6.0`）与 MCP `2026-07-28` 口径并移除官网虚假的 Slang / Ray Tracing 描述；落地根目录 `FEATURE_MATRIX.md` 实证能力矩阵；将 `--features debug`、无 `winit-host` 最小特性构建与扩展后的 macOS/Windows 测试纳入 CI 并全量验绿。

**Blocked by:** 06 (`06-platform-winit-feature-decoupling`), 13 (`13-mobile-safe-area-hit-test-and-generic-ffi`), 14 (`14-desktop-services-event-loop-and-preferences`), 15 (`15-windows-named-pipe-ondemand-doctor-frame-capture`)

**Status:** resolved

- [x] 根 `Cargo.toml` 注释与分组、`.agents/rules/ironside-architecture.md`、`xtask` 发布清单将 `ironside-devtools` 正式归入第 5 层，并用自动化依赖检查验证第 4 层彼此零横向依赖（仅保留 ADR-0015 豁免的 `ironside-widget -> ironside-widget-macros`）
- [x] 同步更新 `README.md`、`README.zh-CN.md` 与 `apps/web/` 官网中英文文案和文档目录，统一 16 包架构、版本号与 MCP `2026-07-28` 口径，彻底移除仓库不存在的 Slang / Ray Tracing 宣传，且 `apps/web` 通过 `pnpm typecheck && pnpm test && pnpm build && pnpm exec oxlint`
- [x] 新增根目录 `FEATURE_MATRIX.md`，按平台与能力域如实标注 `Verified`/`Partial`/`Scaffold`/`Unsupported` 四档状态及对应验证依据
- [x] 更新 `.github/workflows/ci.yml`：补齐 `--features debug` 门禁测试、`ironside-platform`/`ironside-ui` 无 `winit-host` 最小特性编译检查、`ironside-debug` WASM 检查，以及 macOS/Windows Runner 扩展测试覆盖
- [x] 全量通过提交前质量门禁：`cargo fmt --all -- --check`、本机/Linux/Windows/WASM 全目标 `clippy`、`cargo test --workspace --locked`、`cargo test -p ironside-ui --features debug --locked`、默认构建零 Debug 残留验证与全仓生产源文件 ≤ 500 行检查
