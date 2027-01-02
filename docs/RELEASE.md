# Ironside 发布指南（Release Guide）

本文面向维护者，说明如何通过 **一条本地 CLI 命令 + GitHub Actions** 将 Ironside 发布到 **crates.io**（Rust 官方包注册表，类比前端的 npm）并同步创建 **GitHub Release**。

> 核心原则：**永远由 GitHub Actions 执行最终上传**，不在本机直接跑 `cargo publish`；并且发版前务必确认版本号（crates.io 与 npm 一样，**已发布的版本号无法删除，只能 `yank` 标记弃用**）。

---

## 一、一键发版命令（最常用）

仓库内置了零外部依赖的 Rust 发布 CLI（`crates/xtask`，已通过 `.cargo/config.toml` 配置 `cargo release` 别名），自动串起：**校验分支与工作区 → 修改 `[workspace.package].version` 与全部 `ironside-*` 内部依赖版本 → 更新 `Cargo.lock` → 跑完 7 项全量 CI 门禁与 crates.io 打包干跑 → 自动 commit 与打 Tag →（可选）推送触发 GitHub Actions**。

```bash
# 推荐第 1 步（先演练，不会提交也不会推送，结束后自动还原 Cargo.toml / Cargo.lock）：
cargo release 0.7.1 --dry-run

# 正式发布（一条命令完成改版本 + 全量门禁 + commit + 打 Tag v0.7.1 + 推送触发自动发版）：
cargo release 0.7.1 --push
```

如果你习惯推送前自己先看一眼提交，也可以拆成两条命令（不加 `--push`）：

```bash
cargo release 0.7.1
git push origin main && git push origin v0.7.1
```

> 预发布测试版直接传带 `-` 的版本号即可（例如 `cargo release 0.7.1-alpha.1 --push`），GitHub Actions 会自动为它勾选 **Pre-release**。
>
> 门禁中的 clippy 除本机目标外，还会对 `x86_64-unknown-linux-gnu` 与 `x86_64-pc-windows-msvc` 做交叉检查，提前暴露只在 Linux CI 才会触发的告警（如 `cfg(target_os)` 门控宿主代码里的 dead-code）。首次使用请先执行 `rustup target add x86_64-unknown-linux-gnu x86_64-pc-windows-msvc`。

---

## 二、首次发布前的一次性配置（仅需做一次）

### 1. 在 GitHub 仓库配置受保护的 `release` Environment

1. 打开仓库页面：`https://github.com/yundu-ai/ironside` → **Settings** → **Environments** → **New environment**。
2. 环境名称必须填写：**`release`**（与 `.github/workflows/release.yml` 一致）。
3. 建议勾选 **Required reviewers** 并添加你自己，每次推送 Tag 时等你点一次 **Approve** 才真正上传到 crates.io，防止手滑误发。

### 2. 配置 crates.io OIDC Trusted Publishing（推荐，默认方案）

`.github/workflows/release.yml` 的 `publish` Job 默认使用 **crates.io OIDC Trusted Publishing**（通过 `permissions: id-token: write` 与 `rust-lang/crates-io-auth-action@v1` 动态换取短期发布令牌，无需在 GitHub 保存长期 API Token）：

1. 在 crates.io 上为各个已发布的 `ironside*` crate 打开 **Settings → Trusted Publishing → Add**。
2. 绑定 GitHub Actions 信息：
   - Repository owner: `yundu-ai`
   - Repository name: `ironside`
   - Workflow filename: `release.yml`
   - Environment: `release`
3. 首次发布尚未在 crates.io 注册过的**全新 crate 名**时，或临时需要手动回退时，可采用备选方案：在 <https://crates.io/settings/tokens> 生成具备 `publish-new` / `publish-update` 权限的 API Token，并配置为 `release` Environment 的 `CARGO_REGISTRY_TOKEN` secret（或临时通过本地/受控工作流完成首次建包后再切回 OIDC Trusted Publishing）。

---

## 三、当前自动发布范围（Workspace 清单）

当前 workspace 为 **22 个成员：19 个可发布 crate + 3 个 `publish = false` 内部/展示 crate**（`ironside-testing`、`ironside-ui`、`ironside-xtask`）。CI 中通过 **`cargo publish --workspace --locked`** 自动按依赖拓扑顺序发布全部 19 个可发布 crate：

`ironside-debug` → `ironside-core` → `ironside-widget-macros` → `ironside-reactivity` → `ironside-kernel` → `ironside-engine` → `ironside-platform` → `ironside-plugins` → `ironside-protocol` → `ironside-updater` → `ironside-render-embedded` → `ironside-render-pdf` → `ironside-render-gpu` → `ironside-render-software` → `ironside-render-terminal` → `ironside-widget` → `ironside` → `ironside-devtools` → `ironside-cli`。

> **如何调整发布范围**：需要暂缓发布某个 crate 时在其 `Cargo.toml` 加上 `publish = false`；需要新增发布时移除 `publish = false`（注意：被它依赖的内部 crate 须同样为可发布状态）。

### 0.7.0 与 0.6.0 差异说明

- 22 成员五层架构（**19 个可发布 + 3 个内部包**）：新增 `crates/extras/updater`（`ironside-updater`，独立 Ed25519 + `rustls` HTTPS 桌面自动更新器），开放 `ironside-plugins` 发布至 crates.io（Tier 3），`ironside-platform` 零 TLS/更新器依赖。
- 落地 `ironside-core::system_ui` 一等 System UI 契约、原生 `Position::Sticky`、实时 7 面板回环 Web DevTools（`is dev --devtools`）、`cargo xtask verify-release` 单一真源发版门禁、`cargo gate:*` 本地 CI 门禁与 `ci.yml` / `web.yml` / `nightly.yml` / `release.yml` 四条独立流水线。
- 历史 0.6.0 版本说明：21 成员五层架构，开放 `ironside-debug`、`ironside-widget-macros`、`ironside-render-embedded`（`#![no_std]`）、`ironside-render-pdf`、`ironside-render-software`、`ironside-widget`、`ironside`、`ironside-devtools`、`ironside-cli` 并同步既有包至 0.6.0。

---

## 四、云端干跑演练与常见问题

### 1. GitHub Actions 云端干跑（不打 Tag、不上传）

在 GitHub 仓库 → **Actions** → **Release** → **Run workflow**，保持 `dry_run = true` 运行即可。

### 2. `--dry-run` 提示 `already exists on crates.io index` 或找不到新 API

- 已发布过的版本号（例如 `0.7.0` 及更早版本）不能重复验证同号新改动，必须传入一个尚未发布的新版本号（例如 `cargo release 0.7.1 --dry-run`）。

### 3. Linux CI Runner 上 `ironside-render-gpu` 提示 `no compatible wgpu adapter found`

- GitHub Actions 的 `ubuntu-latest` 无物理显卡；`.github/workflows/ci.yml` 与 `release.yml` 已内置安装 Mesa Lavapipe 软件 Vulkan 驱动（`mesa-vulkan-drivers libvulkan1`）。若在自定义 Linux 环境或容器中复现此报错，请确认已安装相同驱动包，或在具备 GPU 的平台（如 `macos-latest`）执行无头 GPU 测试。

### 4. 发错版本如何补救？

- crates.io **不能覆盖或删除已发版本**；发现严重问题时执行撤回并发布下一个补丁版本（如 `0.7.1`）：
  ```bash
  cargo yank --vers 0.7.0 ironside-engine
  ```
