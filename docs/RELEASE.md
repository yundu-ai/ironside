# Ironside 发布指南（Release Guide）

本文面向维护者，说明如何通过 **GitHub Actions** 将 Ironside 发布到 **crates.io**（Rust 官方包注册表，类比前端的 npm）并同步创建 **GitHub Release**。

> 核心原则：**永远优先走 GitHub Actions 自动发版**，不在本机直接跑 `cargo publish`；并且发版前务必先确认版本号（crates.io 与 npm 一样，**已发布的版本号无法删除，只能 `yank` 标记弃用**）。

---

## 一、当前可发布范围（Workspace 清单）

根 `Cargo.toml` 包含 20 个活跃 crate。其中 **7 个核心 crate** 会随 `cargo publish --workspace` 按依赖拓扑序自动发布，其余 13 个目前在各自的 `Cargo.toml` 中标记了 `publish = false`（自动跳过）：

| 层级 | 当前随 `release.yml` 发布的 crate（7 个） | 说明 |
| ---- | ---------------------------------------- | ---- |
| 1（基础层） | `ironside-types`、`ironside-geometry`、`ironside-reactivity` | 零或极低依赖；`ironside-reactivity` 按 ADR-002 可独立使用 |
| 2（样式与组件） | `ironside-style`、`ironside-component`、`ironside-widget` | 样式值类型、声明式组件协议与 `WidgetTree` 快照 |
| 3（运行时） | `ironside-runtime` | 响应式重建、身份对齐、事件冒泡与焦点管理 |

> **如何扩大发布范围**：后续当你想把 `ironside-layout`、`ironside-scene`、`ironside-render*`、`ironside-platform` 或门面 `ironside-ui` 一并对外发布时，只需删除对应 crate `Cargo.toml` 中的 `publish = false` 即可（注意：被它依赖的内部 crate 也必须同样移除 `publish = false`）。

---

## 二、首次发布前的一次性配置（仅需做一次）

### 1. 在 crates.io 生成 API Token

1. 登录 <https://crates.io/settings/tokens>，点击 **New Token**。
2. 勾选权限：
   - **`publish-new`**（首次发布像 `ironside-geometry`、`ironside-style` 这样尚未注册过的新包名时需要）
   - **`publish-update`**（给已有包发布新版本时需要）
3. 妥善保存生成的 Token（只显示一次）。

### 2. 在 GitHub 仓库配置受保护的 `release` Environment

1. 打开仓库页面：`https://github.com/yundu-ai/ironside` → **Settings** → **Environments** → **New environment**。
2. 环境名称必须填写：**`release`**（与 `.github/workflows/release.yml` 一致）。
3. 建议勾选 **Required reviewers** 并添加你自己，这样每次推送 tag 时会先等你点一次 **Approve** 才真正上传到 crates.io，防止手滑误发。
4. 在该 `release` Environment 下点击 **Add environment secret**：
   - Name: **`CARGO_REGISTRY_TOKEN`**
   - Value: 刚才在 crates.io 生成的 Token。

---

## 三、标准发版步骤（4 步完成）

假设本次要发布 **`0.3.0`**（若是测试版则用 **`0.3.0-alpha.1`**，带 `-` 的 tag 会被自动标为 GitHub Pre-release）：

### 第 1 步：升级版本号并更新锁文件

编辑仓库根目录的 `Cargo.toml`：
1. 将 `[workspace.package]` 中的 `version` 改为 `"0.3.0"`；
2. 将 `[workspace.dependencies]` 中所有 `ironside-*` 内部依赖的 `version` 同步改为 `"0.3.0"`。

然后刷新 `Cargo.lock`：

```bash
cargo test --workspace
```

> 检查 `git diff Cargo.lock`，应只看到 `ironside-*` 内部包的版本号变更，外部第三方依赖版本不会变动。

### 第 2 步：本地运行完整门禁 + 打包干跑（不会真的上传）

这一步运行的命令与 GitHub Actions 完全一致：

```bash
# 1. 代码格式检查
cargo fmt --all -- --check

# 2. 全量 Clippy 静态检查（含 Rust 1.85 MSRV，0 警告通过）
cargo clippy --workspace --all-targets --locked -- -D warnings

# 3. 运行全量测试
cargo test --workspace --locked

# 4. 校验示例编译
cargo build -p ironside-ui --examples --locked

# 5. 模拟 crates.io 打包与依赖交叉验证（干跑，不上传）
cargo publish --workspace --dry-run --locked --allow-dirty
```

### 第 3 步：提交发版版本变更并推送 `main`

```bash
git add Cargo.toml Cargo.lock
git commit -m "chore(release): bump workspace version to 0.3.0"
git push origin main
```

确认 GitHub Actions 的 **`CI`** 流水线在 `main` 上全部变绿。

### 第 4 步：打 Tag 并推送，触发自动发版

```bash
git tag -a v0.3.0 -m "v0.3.0"
git push origin v0.3.0
```

推送后打开 GitHub 仓库的 **Actions → Release** 页面：
1. **`verify` 任务**会自动重跑 `fmt`、`clippy`、`test --locked`、校验 Tag 版本与 `Cargo.toml` 版本一致、并执行 `--dry-run`；
2. 如果开启了人工审批，在页面点击 **Review deployments → Approve and deploy**；
3. **`publish` 任务**会自动按依赖顺序将全部可发布 crate 上传到 crates.io，并自动生成 **GitHub Release `v0.3.0`**（带 `-` 的 tag 如 `v0.3.0-alpha.1` 会自动勾选 Pre-release）。

---

## 四、演练发布（Dry-Run，不打 Tag、不上传）

想在正式打 Tag 前先在 GitHub Actions 云端跑一遍校验：
1. 打开 GitHub 仓库 → **Actions** → 选择左侧 **Release**；
2. 点击 **Run workflow**；
3. 保持 `dry_run` 为 **`true`** 并运行，流水线只执行 `verify` 不会上传到 crates.io。

---

## 五、常见问题与排错

### 1. `--dry-run` 提示 `crate ironside-xxx@0.2.0 already exists on crates.io index` 或编译报错找不到新 API
- **原因**：`0.2.0` 已经发布过，Cargo 验证同版本号的包时会优先对照 crates.io 上的旧包。
- **解决**：先完成「第 1 步」把根 `Cargo.toml` 升级到一个尚未发布的新版本号（如 `0.3.0` 或 `0.3.0-alpha.1`），再重新运行 `--dry-run`。

### 2. Tag 推送后 `verify` 报错 `Tag vX.Y.Z does not match workspace version A.B.C`
- **原因**：推送的 Git Tag（去掉前缀 `v`）与根 `Cargo.toml` 中 `[workspace.package].version` 不一致。
- **解决**：修正版本号提交后再打对应 Tag；如需删除刚推错的 Tag：
  ```bash
  git tag -d v0.3.0
  git push origin :refs/tags/v0.3.0
  ```

### 3. Linux CI Runner 上 `ironside-render-gpu` 无头 GPU 测试提示 `no compatible wgpu adapter found`
- **原因**：GitHub Actions 默认 `ubuntu-latest` 虚拟机没有物理显卡；若未安装软件 Vulkan 驱动（Mesa Lavapipe），`wgpu` 找不到渲染适配器。
- **解决**：在 `.github/workflows/ci.yml` / `release.yml` 中安装软件驱动（如 `sudo apt-get update && sudo apt-get install -y mesa-vulkan-drivers`），或将 GPU 无头像素测试放到 `macos-latest` runner 上执行。

### 4. 发错版本如何补救？
- crates.io **不能覆盖或删除已发版本**；发现严重问题时可执行撤回（隐藏该版本不被新项目默认拉取），然后直接发下一个补丁版本（如 `0.3.1`）：
  ```bash
  cargo yank --vers 0.3.0 ironside-runtime
  ```

### 5. 只想单独发某一个 crate（例如按 ADR-002 独立发 `ironside-reactivity`）
- 可在本地（或单独增加 tag 规则）指定包名发布：
  ```bash
  cargo publish --dry-run -p ironside-reactivity --locked
  cargo publish -p ironside-reactivity --locked
  ```
