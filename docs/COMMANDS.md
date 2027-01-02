# Ironside 全仓命令总手册（Single Source of Truth）

> 本文档是 Ironside 仓库全部常用命令的**唯一权威索引**，与 `scripts/check-docs-ssot.py`（`cargo gate:docs`）自动对账。
> 其他文档（`README`、`CONTEXT.md`、`.agents/rules/`、`skills/`）仅保留该场景高频命令并指向本手册，严禁各处重复维护完整命令清单。

---

## 1. 本地质量门禁与审计（真源：`.cargo/config.toml`、`crates/xtask/src/gate/`）

内置零外部依赖编排器，与 `.github/workflows/ci.yml` 及 `.github/workflows/web.yml` 对齐，自动注入 `CARGO_INCREMENTAL=0`、`CARGO_PROFILE_DEV_DEBUG=0`，遵循 `NO_COLOR`/非 TTY 检测，支持 `--json`、`--dry-run`、`--skip-android`。

| 命令 | 对应线上流水线 / 用途 | 来源 |
| :--- | :--- | :--- |
| `cargo gate` / `cargo gate:ci` | 完整复刻 `.github/workflows/ci.yml`（`docs` + `crates` + `native` + `android`） | `.cargo/config.toml` |
| `cargo gate:crates` | 对应 `ci.yml` → `check`（fmt / 8/8 audit / macOS+Linux+Windows+WASM Clippy / 最小依赖树 / 全工作区与可选特性测试 / 示例 / bindgen / 移动离线契约） | `.cargo/config.toml` |
| `cargo gate:docs` | 对应 `ci.yml` → `docs-check`（`check-quickstart.py`、`check-docs-ssot.py`、`native_validation` 单测） | `.cargo/config.toml` |
| `cargo gate:native` | 对应 `ci.yml` → `native-desktop`（平台全特性 / GPU+Software / 核心套件 / budget / `debug_mode_e2e` / macOS iOS Sim 静态库） | `.cargo/config.toml` |
| `cargo gate:android` | 对应 `ci.yml` → `android-check`（自动探测 `ANDROID_HOME`/最新 NDK + `bindgen --check` + `build-android.sh --all --debug --aar`） | `.cargo/config.toml` |
| `cargo gate:web` | 对应 `web.yml` → `web`（`apps/web`: `pnpm typecheck` / `test` / `build`，并额外执行本地 `pnpm exec oxlint`） | `.cargo/config.toml` |
| `cargo gate:all` | 全仓门禁（`ci.yml` + `web.yml`） | `.cargo/config.toml` |
| `cargo xtask audit` | 8/8 生产零残留、五层单向依赖、六端 Platform Slice 与 `<= 500` 行结构红线审计 | `crates/xtask/src/release/` |
| `cargo xtask budget --json` | 6 项 Release 性能与静态库体积预算门禁 | `crates/xtask/src/budget/` |
| `cargo xtask bindgen --check` | 校验三端声明式控制面 ABI 绑定（58 符号）零漂移 | `crates/xtask/src/bindgen/` |

---

## 2. 版本发布与打包（真源：`crates/xtask/src/release/`、`.github/workflows/release.yml`）

| 命令 | 用途 | 来源 |
| :--- | :--- | :--- |
| `cargo release <version> --dry-run` | 发版全流程演练（改版本 → 同步 `Cargo.lock` → 7 道发版门禁与 `cargo publish --dry-run` → 自动还原） | `.cargo/config.toml` |
| `cargo release <version>` | 改版本、通过 7 道门禁、提交并打本地附注 Tag `v<version>`（不推送） | `.cargo/config.toml` |
| `cargo release <version> --push` | 执行完整发版并推送 `main` 与 `v<version>`，触发 GitHub Actions `release.yml`（OIDC Trusted Publishing） | `.cargo/config.toml` |
| `cargo xtask verify-release [--allow-dirty]` | 单独运行与 `release.yml` 同源的 7 道统一发版门禁 | `crates/xtask/src/release/gates.rs` |
| `cargo xtask package` | 六端原生安装包与 `artifact-manifest.json` 打包流水线 | `crates/xtask/src/package/` |
| `cargo xtask update-manifest` | 生成/签名桌面自动更新清单（Ed25519 + SHA-256） | `crates/xtask/src/package/update_manifest/` |
| `cargo publish --workspace --locked` | 按 Cargo 依赖拓扑顺序发布全部 19 个可发布 crate 至 crates.io | 根 `Cargo.toml` |

---

## 3. 开发者统一 CLI `is`（真源：`crates/cli/src/cli/args.rs`）

安装：`cargo install --path crates/cli --locked`（或 `cargo install ironside-cli --locked`）。AI Agent 调用一律追加全局 `--json`（`stdout` 纯 JSON 信封，`stderr` 人类诊断）。

### 3.1 工程脚手架、热更新开发、运行与打包

| 子命令 | 用途 |
| :--- | :--- |
| `is new <name> [--template minimal\|desktop-agent\|six-platform] [--dir <path>]` | 基于单一公开包 `ironside` 与 `rsx!` 创建纯原生新项目 |
| `is dev [--target desktop\|ios\|android\|harmonyos\|esp32] [--devtools] [--qr] [--usb] [--once]` | 启动开发循环：Level 1 资产热载 + Action-Log 保活重启、7 面板本地 Web DevTools（`--devtools`）、移动端扫码预览（`--qr`）或 ESP32 免烧录预览 |
| `is run [--target desktop\|ios\|android\|harmonyos\|esp32] [--device <id>] [--release] [--dry-run]` | 一键编译、签名、安装并运行目标平台应用 |
| `is package [--target desktop\|ios\|android\|harmonyos\|esp32]` | 调用统一打包与零残留审计产出目标平台发布包 |

### 3.2 诊断、发现与嵌入式硬件

| 子命令 | 用途 |
| :--- | :--- |
| `is doctor [--target desktop\|macos\|linux\|windows\|ios\|android\|harmonyos\|esp32]` | 离线检查工具链、协议版本、22 个核心 Schema 与本地发现目录 |
| `is apps <list\|resolve> ...` | 发现或解析本地 Debug Mode 运行中的 Ironside 应用 |
| `is hardware <list\|resolve\|inspect\|init-bridge\|flash-bridge\|send-input\|frame> ...` | 发现/探测/初始化/烧录/驱动 ESP32 与内置虚拟屏（`sim-st7789`/`sim-ssd1306`） |

### 3.3 只读观测、受控写入、契约与协议服务

| 子命令 | 用途 |
| :--- | :--- |
| `is observe [--pid <pid> \| --endpoint <path>] [--key <semantic-key>] [--full]` | 只读观测在线应用的 `Semantic Tree` |
| `is actions [--pid <pid> \| --endpoint <path>]` | 列出在线应用当前授权的 `Action` 清单与参数 Schema |
| `is invoke <action> --params '<json>' [--expected-revision <n>] [--dry-run]` | 带乐观并发与 `--dry-run` 校验执行类型化 `Action` |
| `is schema <list\|export\|validate> ...` | 离线列出、导出或校验 22 个核心 JSON Schema Draft 2020-12 契约 |
| `is trace <summary\|export\|replay> ...` | 汇总、导出 Perfetto Trace 或只读时间旅行回放 `Action Log` |
| `is rpc <method> [--params '<json>'] [--pid <pid> \| --endpoint <path>]` | 原始 JSON-RPC 2.0 逃生舱 |
| `is mcp [--transport stdio\|http] [--bind 127.0.0.1:7788]` | 启动开发者 MCP `2026-07-28` 服务端（14 个 `ironside_*` 工具） |
| `is completions <bash\|zsh\|fish\|powershell>` | 生成覆盖全部 15 个子命令的 Shell 补全脚本 |

---

## 4. 原生平台宿主脚本（真源：`platform-shells/scripts/`）

| 脚本命令 | 用途 |
| :--- | :--- |
| `bash platform-shells/scripts/check-mobile-env.sh [--skip-cargo]` | 校验三端 58 符号 C-FFI 原型、双模式 C11 编译链接、宿主文件 `<= 600` 行与 iOS 三模式 Swift 类型检查 |
| `bash platform-shells/scripts/build-ios.sh [--all\|--device\|--sim] [--release\|--debug]` | 构建零 `winit` / 零 Web DOM 的 iOS `IronsideCore.xcframework` |
| `bash platform-shells/scripts/build-android.sh [--all\|--sim] [--debug\|--release] [--aar]` | 通过 `cargo-ndk` + 多模块 Gradle 构建 Android APK / AAR |
| `bash platform-shells/scripts/build-harmonyos.sh [--install] [--run]` | 编译 OHOS `libironside_ui.so`、打包 `@ironside/shell` HAR 与签名 HAP |

---

## 5. 官网文档站与 Agent Skills（真源：`apps/web/package.json`、`skills/`）

| 命令 | 用途 |
| :--- | :--- |
| `cd apps/web && pnpm typecheck && pnpm test && pnpm build && pnpm exec oxlint` | 等价于根目录一键命令 `cargo gate:web` |
| `npx skills add yundu-ai/ironside` | 为外部 AI Coding Agent 安装本仓公开 Skills（含 `ironside-rsx`、`ironside`、`ironside-cli`、`ironside-hardware`、`ironside-protocol`） |
| `cargo run -p ironside --example counter --locked` | 运行单包公开入口 `rsx!` 计数器示例 |
| `cargo run -p ironside-ui --example daypulse --locked` | 运行仓内旗舰触感吃狗粮应用 Daypulse |
