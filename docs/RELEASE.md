# Ironside 发布指南（Release Guide）

本文面向维护者，说明如何通过 **一条本地 CLI 命令 + GitHub Actions** 将 Ironside 发布到 **crates.io**（Rust 官方包注册表，类比前端的 npm）并同步创建 **GitHub Release**。

> 核心原则：**永远由 GitHub Actions 执行最终上传**，不在本机直接跑 `cargo publish`；并且发版前务必确认版本号（crates.io 与 npm 一样，**已发布的版本号无法删除，只能 `yank` 标记弃用**）。

---

## 一、一键发版命令（最常用）

仓库内置了零外部依赖的 Rust 发布 CLI（`crates/xtask`，已通过 `.cargo/config.toml` 配置 `cargo release` 别名），自动串起：**校验分支与工作区 → 修改 `[workspace.package].version` 与全部 `ironside-*` 内部依赖版本 → 更新 `Cargo.lock` → 跑完 5 项全量 CI 门禁与 crates.io 打包干跑 → 自动 commit 与打 Tag →（可选）推送触发 GitHub Actions**。

```bash
# 推荐第 1 步（先演练，不会提交也不会推送，结束后自动还原 Cargo.toml / Cargo.lock）：
cargo release 0.3.2 --dry-run

# 正式发布（一条命令完成改版本 + 全量门禁 + commit + 打 Tag v0.3.2 + 推送触发自动发版）：
cargo release 0.3.2 --push
```

如果你习惯推送前自己先看一眼提交，也可以拆成两条命令（不加 `--push`）：

```bash
cargo release 0.3.2
git push origin main && git push origin v0.3.2
```

> 预发布测试版直接传带 `-` 的版本号即可（例如 `cargo release 0.3.2-alpha.1 --push`），GitHub Actions 会自动为它勾选 **Pre-release**。
>
> 门禁中的 clippy 除本机目标外，还会对 `x86_64-unknown-linux-gnu` 与 `x86_64-pc-windows-msvc` 做交叉检查，提前暴露只在 Linux CI 才会触发的告警（如 `cfg(target_os)` 门控宿主代码里的 dead-code）。首次使用请先执行 `rustup target add x86_64-unknown-linux-gnu x86_64-pc-windows-msvc`。

---

## 二、首次发布前的一次性配置（仅需做一次）

### 1. 在 crates.io 生成 API Token

1. 登录 <https://crates.io/settings/tokens>，点击 **New Token**。
2. 勾选权限：
   - **`publish-new`**（首次发布像 `ironside-core`、`ironside-engine` 这样尚未注册过的新包名时需要）
   - **`publish-update`**（给已有包发布新版本时需要）
3. 妥善保存生成的 Token（只显示一次）。

### 2. 在 GitHub 仓库配置受保护的 `release` Environment

1. 打开仓库页面：`https://github.com/yundu-ai/ironside` → **Settings** → **Environments** → **New environment**。
2. 环境名称必须填写：**`release`**（与 `.github/workflows/release.yml` 一致）。
3. 建议勾选 **Required reviewers** 并添加你自己，每次推送 Tag 时等你点一次 **Approve** 才真正上传到 crates.io，防止手滑误发。
4. 在该 `release` Environment 下点击 **Add environment secret**：
   - Name: **`CARGO_REGISTRY_TOKEN`**
   - Value: 刚才在 crates.io 生成的 Token。

---

## 三、当前自动发布范围（Workspace 清单）

凡是未在自身 `Cargo.toml` 中设置 `publish = false` 的 workspace 成员，都会随 `cargo publish --workspace` 按五层单向依赖拓扑顺序自动发布（当前共 **8 个可发布 crate**；未发布成员 `ironside-plugins`、`ironside-ui`、`ironside-xtask` 通过 `publish = false` 自动跳过）：

| 层级                    | 可发布 crate                                                                                | 依赖拓扑与职责说明                                                                                                                                                                                                                                                                                               |
| ----------------------- | ------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1（响应式内核）         | `ironside-reactivity`                                                                       | 零内外依赖，按 ADR-002 可独立分发与发布（最先发布）                                                                                                                                                                                                                                                              |
| 2（共享协议内核）       | `ironside-core`                                                                             | 纯数据、统一 `Semantic Tree` 与 8 大语义族、`Actor`/`Action`/`Revision`/`EditLease`/`Capability`/`Approval` 协议、组件与渲染 trait（可选 `schema` feature 隔离 JSON Schema 导出）                                                                                                                                |
| 3（双核心运行时层）     | `ironside-kernel`、`ironside-engine`                                                        | `ironside-kernel` 仅依赖 `ironside-core`，承载 Sans-I/O 无头确定性 `Agent Kernel`；`ironside-engine` 单向依赖 `ironside-core`、`ironside-reactivity`、`ironside-kernel` 与 `taffy`，承载响应式 `runtime`、布局、Hit Test、`SceneBuilder`、语义默认渲染映射与 `memory_renderer`                                   |
| 4（平台、后端与协议层） | `ironside-platform`、`ironside-render-gpu`、`ironside-render-terminal`、`ironside-protocol` | 彼此零横向依赖：`ironside-platform`（依赖 `core`）承载窗口/Surface/Native View Island；`ironside-render-gpu` 与 `ironside-render-terminal`（依赖 `core` + `engine`）承载 GPU 与终端渲染后端；`ironside-protocol`（依赖 `core` + `kernel`）承载 JSON Schema Draft 2020-12 校验、JSON-RPC 2.0 / MCP 适配与无头 CLI |

> **通过 `publish = false` 跳过的 3 个 Workspace 成员**：
>
> - `ironside-plugins`（第 4 层，待 WASM Component Model / WIT 运行期沙箱落地后择机开放发布）
> - `ironside-ui`（第 5 层，应用门面与跨端示例集合）
> - `ironside-xtask`（第 5 层，内部工程治理与发布 CLI）
>
> **如何调整发布范围**：需要暂缓发布某个 crate 时在其 `Cargo.toml` 加上 `publish = false`；需要新增发布时移除 `publish = false`（注意：被它依赖的内部 crate 须同样为可发布状态）。

---

## 四、云端干跑演练与常见问题

### 1. GitHub Actions 云端干跑（不打 Tag、不上传）

在 GitHub 仓库 → **Actions** → **Release** → **Run workflow**，保持 `dry_run = true` 运行即可。

### 2. `--dry-run` 提示 `already exists on crates.io index` 或找不到新 API

- 已发布过的版本号（例如 `0.3.1` 及更早版本）不能重复验证同号新改动，必须传入一个尚未发布的新版本号（例如 `cargo release 0.3.2 --dry-run`）。

### 3. Linux CI Runner 上 `ironside-render-gpu` 提示 `no compatible wgpu adapter found`

- GitHub Actions 的 `ubuntu-latest` 无物理显卡；`.github/workflows/ci.yml` 与 `release.yml` 已内置安装 Mesa Lavapipe 软件 Vulkan 驱动（`mesa-vulkan-drivers libvulkan1`）。若在自定义 Linux 环境或容器中复现此报错，请确认已安装相同驱动包，或在具备 GPU 的平台（如 `macos-latest`）执行无头 GPU 测试。

### 4. 发错版本如何补救？

- crates.io **不能覆盖或删除已发版本**；发现严重问题时执行撤回并发布下一个补丁版本（如 `0.3.3`）：
  ```bash
  cargo yank --vers 0.3.2 ironside-engine
  ```
