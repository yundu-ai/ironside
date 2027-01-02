# 08: 0.6.0 公开分发：crates.io 发布与可安装验证

**What to build:** 让外部开发者不再只能从本仓编译：全部可发布 crate 以 `0.6.0` 发布到 crates.io，干净环境按 README / 安装脚本可拉取并运行最小示例，并说明与既有 `0.5.0` 的差异；文档中的版本与命令与实际发布状态一致。

**Blocked by:** None (can start immediately)

**Status:** done

关联 ADR-0048 决策 6④，遵循 ADR-0046 的公开状态一致性要求。当前 crates.io 仅存在旧版 `0.5.0`，由 01 的文档一致性检查联动收口。

- [x] 全部可发布 crate 以 `0.6.0` 发布到 crates.io（若有未发布项，明确列出并说明原因），元数据与依赖不引用本地路径。
- [x] 干净环境按 README / 安装脚本可 `cargo add` / `cargo install` 拉取 `0.6.0` 并运行最小示例；`0.5.0` 与 `0.6.0` 差异说明更新。
- [x] 发布后文档中的版本号、成员数与命令与实际 crates.io 状态一致，并由 01 的检查持续守卫。（已发布并复核 0.6.0 公开索引与文档一致性。）

## Comments

- 2026-12-30 预检完成，**未执行实际 `cargo publish`**（代码冻结前发布会让并行/后续改动无法进入 0.6.0，当前工作树还有并行重构未提交；当前工作区已演进为 21 成员 / 17 可发布 crate，含顶层 `ironside`，`scripts/publish-crates.sh` 需按最新 `cargo metadata` 的 17 包清单发布）：
  - 元数据预检：可发布 crate 元数据齐全，`cargo package --workspace --locked --allow-dirty --no-verify` 生成全部候选 `.crate`，清单无 path/workspace 残留；单包完整 verify 对无未发布依赖的 crate 通过。
  - crates.io 只读探测：`~/.cargo/credentials.toml` token 认证通过但 scope 未只读确认（`publish-new`/`publish-update` 需首包发布验证）；现有 10 个包在 0.5.0、多个新包名 404。
  - 候选包本地目录源验证：全部候选 `.crate`（当前工作区为 17 个，含顶层 `ironside`）离线可解析，仓外干净工程与模板可离线编译运行；`scripts/publish-crates.sh` 已按 17 包拓扑清单更新（默认 `--check`，显式 `--publish` 才发布）。
  - 发布顺序（拓扑）：debug → core → widget-macros → reactivity → kernel → engine → platform → protocol → render-embedded → render-pdf → render-gpu → render-software → render-terminal → widget → ironside → devtools → cli。
  - 后续待办：等并发改动冻结并提交后，按上述顺序 `bash scripts/publish-crates.sh --publish`，再用公开索引复查 `cargo install ironside-cli --version 0.6.0 --locked` / `cargo add ironside-core@0.6.0` 与文档版本一致。注：当前工作区已扩展到 17 个可发布 crate，发布清单需按最新 `cargo metadata` 刷新。
- 2026-12-31 **已实际发布 0.6.0 并公开验证**（发布代码基线为合并后的 `e7f596c`；发布前清理了工作区并完成 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings`、`scripts/publish-crates.sh --check`、`scripts/check-quickstart.py` 与 `scripts/native_validation` 14 项单测）：
  - `bash scripts/publish-crates.sh --publish` 按拓扑顺序成功发布全部 17 个 crate：`ironside-debug`、`ironside-core`、`ironside-widget-macros`、`ironside-reactivity`、`ironside-kernel`、`ironside-engine`、`ironside-platform`、`ironside-protocol`、`ironside-render-embedded`、`ironside-render-pdf`、`ironside-render-gpu`、`ironside-render-software`、`ironside-render-terminal`、`ironside-widget`、`ironside`、`ironside-devtools`、`ironside-cli`；每包均实际 `Uploaded ... to registry crates-io` / `Published ... at registry crates-io`，末尾 `All 17 publishable crates published.`（日志 `/tmp/publish-0.6.0.log`）。
  - crates.io 公开 API 逐包核验 17/17 均含 `0.6.0`（`ironside-core` 首次探测 SSL EOF 后重试成功；`ironside-cli` 仅 `0.6.0`，`ironside` 含 `0.6.0`/`0.0.1`）。
  - 干净临时目录 `/var/folders/f2/q461y29d7h3d5gqnmzy32dt00000gn/T/deveco/release-verify-0.6.0`：`cargo install ironside-cli --version 0.6.0 --locked --root <tmp>/cargo-root` 成功，`is --version` 输出 `is 0.6.0`，`is --json schema list` 返回 22 个 Draft 2020-12 schema；`cargo init` 工程 `cargo add ironside-core@0.6.0` + `cargo add ironside@0.6.0` 后 `cargo check` 通过；安装的 `is new demo-min --template minimal` 生成工程 `cargo test` 通过（`counter_exports_default_accesskit_and_increments_on_click` 1 passed），`cargo run` 启动最小桌面窗口（GUI 阻塞至测试超时后清理进程）。
  - `docs/RELEASE.md` 更新 21 成员/17 可发布清单、拓扑顺序、0.6.0 与 0.5.0 差异及 0.6.0 命令示例；`FEATURE_MATRIX.md` Single-Crate Public Entry 项更新为 `Verified`（已发布 0.6.0）；`CONTEXT.md` 与 `python3 scripts/check-quickstart.py` 复核通过。
