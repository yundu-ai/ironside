# 01 · 发布与 CI 门禁

> 这一类坑的共同点：**本地绿、main 绿、Release 绿是三件事**。发布链路上的失败很少来自代码本身——tag 指向旧提交、平台条件编译、runner 没有 GPU，每一条都能让一个"已经修好"的提交继续红。

`topic` release-ci · `pitfalls` 6 · `batch` 2026-12-15

---

<a id="deploy-01"></a>

### DEPLOY-01 · tag 停在旧提交，把修复推到 main 不会让失败的 Release 变绿

`batch` 2026-12-14 · `severity` 高 · `status` 已修 · `source` `claude-code/b1ac3248` CC:283-292

- **怎么出现**：Release run 49239410431（分支 `v0.3.0`）在 "Verify Release Gates" 失败。两个修复 `9dda39b`、`4643bae` 已经在 main 上，但 `git rev-parse v0.3.0^{commit}` 仍然是 `a8c24ce`，`git tag --contains 9dda39b` 没有任何输出。
- **怎么定位**：先看 `gh run view --json headSha` 拿到被构建的 SHA，再 `git log --oneline a8c24ce..origin/main` 对比，确认修复不在这个 SHA 里。
- **怎么修**：重跑旧 tag 没有意义；改为发 `v0.3.1`（tag 对象 `00aca41` → 提交 `73660b7`），父提交正是 `4643bae`。
- **验证到哪一步**：tag 与父提交用 `git tag` 核实过。`v0.3.1` 触发的 Release（run 49247584849）最终在 09:11:18 UTC 完成、`conclusion=success`——但它第一次 publish 撞了 token 403，重跑才通过（见 DEPLOY-06）。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-01

---

<a id="deploy-02"></a>

### DEPLOY-02 · macOS 上 clippy 全绿是假绿：Linux-only 模块根本没参与编译

`batch` 2026-12-14 · `severity` 高 · `status` 已修 · `source` `claude-code/b1ac3248` CC:326-350 · `dsh/session-f23ae609` DSH:1868-1930 · `agy/ab4803f4` export:9815-9828,10248-10259

- **怎么出现**：CI 报 `error: field \`placeholder\` is never read --> crates/platform/src/native_island/linux.rs:21:5`，而本机跑同一条 `cargo clippy --workspace --all-targets --locked -- -D warnings` 是通过的。
- **根因**：`native_island.rs` 里写的是 `#[cfg(target_os = "linux")] pub mod linux;`，宿主是 macOS 时这个模块根本不参与编译；Windows 模块同理。默认 target 的绿只覆盖了 macOS 那一半。
- **怎么定位与修**：`rustup target add x86_64-unknown-linux-gnu` 后加 `--target` 重跑，逐字复现 CI 的错误行号；删掉字段后立刻又报 `error: unused variable: \`placeholder\``，再把参数改成 `_placeholder`，`windows.rs` 的同型死字段一并处理。
- **2026-12-15 固化门禁**：`agy/ab4803f4` 在 `crates/xtask/src/main.rs` 加入 `CROSS_CLIPPY_TARGETS`（`x86_64-unknown-linux-gnu` 与 `x86_64-pc-windows-msvc`），把双目标交叉 `clippy` 写进 `cargo release` 第 4 步门禁（提交 `8c89930`）并同步进 `.agents/rules/ironside-architecture.md` 与 `docs/RELEASE.md`。补这 23 行当时一度把 `xtask/src/main.rs` 推到 508 行，超出单文件 500 行上限，后续会话 `01a2794a` 已将其拆为 `release/{mod,version,tests}.rs` 收回。
- **验证到哪一步**：Linux 与 Windows 两个 target 在 macOS 本机均 `Finished`（各 11–14 秒，不需链接器），但 clippy 只检查不链接，Linux/Win32 运行期行为没有验证；也没有回退 `9dda39b` 做负向复现，且新机器首次执行需先安装这两个 rustup target。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-02

---

<a id="deploy-03"></a>

### DEPLOY-03 · CI runner 没有 GPU：wgpu 找不到 adapter，装 lavapipe 才算真跑

`batch` 2026-12-14 · `severity` 高 · `status` 已修 · `source` `dsh/session-f23ae609` DSH:2284-2290,3147-3161,3241-3250

- **怎么出现**：`test_gpu_renderer_headless_creation ... FAILED`，panic 文本是 `no compatible wgpu adapter found: ... vulkan drivers/libraries could not be loaded, metal support not compiled in, dx12 support not compiled in ...`。
- **根因**：GitHub 托管 runner 没有 GPU；macOS 本机有 Metal，所以推送前 `cargo test --workspace` 的 35 个 `test result: ok` 完全掩盖了这个环境依赖。
- **怎么修**：在 `ci.yml` 与 `release.yml` 的 test 步骤之前插入 `sudo apt-get update && sudo apt-get install -y mesa-vulkan-drivers libvulkan1`，提交 `4643bae`。
- **验证到哪一步**：run 49246432360 绿，并且日志里 `headless_gpu_renders_solid_rectangle_exact_pixels`、`headless_gpu_enforces_push_clip_and_restores_on_pop_clip`、`cosmic_text_measurer_*` 逐条 `ok`——证明测试真的执行了，不是被 ignore 或 skip。`release.yml` 里同一段是否在 tag 路径生效，当时没有验证。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-03

---

<a id="deploy-04"></a>

### DEPLOY-04 · 在 main 上 workflow_dispatch dry_run 不等于验证 tag 发布

`batch` 2026-12-14 · `severity` 中 · `status` 已修 · `source` `dsh/session-f23ae609` DSH:1350-1360,3272-3286

- **怎么出现**：修完两个红灯后，在 main 上触发 `gh workflow run release.yml -f dry_run=true`，返回的 run 49247089679 事件是 `workflow_dispatch`。
- **根因**：`release.yml` 里 "Verify tag matches workspace version" 这一步带 `if: startsWith(github.ref, 'refs/tags/v')`，main 上直接跳过；publish job 又被 `inputs.dry_run == false` 的条件跳过。于是"tag 与版本号一致"和 `cargo publish` 这两道真正的发布门禁一次都没执行。
- **正确的验证姿势**：要么在真实 tag 上跑一次；要么显式接受"这次只验证了 verify job 在装了 lavapipe 后能过"，并在报告里写清覆盖边界。
- **验证到哪一步**：会话结束时 run 仍在 `in_progress`。事后 `gh run list` 显示 49247089679 `completed success`，但这只证明 verify job 能过；`v0.3.1` 的 tag 路径后来确实跑了：Verify Release Gates 通过，publish 先 403 再重跑成功（见 DEPLOY-06）。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-04

---

<a id="deploy-05"></a>

### DEPLOY-05 · 0.1.0 早已发布：`cargo publish --dry-run` 通过不代表版本可发

`batch` 2026-12-14 · `severity` 中 · `status` 已修 · `source` `magent/01a26b10`（export:25158-25171；chat_history 第 620–713 行）

- **怎么出现**：`cargo publish --workspace --dry-run` 与 `cargo search` 之后才发现，"这 5 个核心 crate 的 `0.1.0` 版本已经存在于 crates.io 索引上"；另一个实现会话里的 dry-run 直接 `exit 101`，错误是 `crate ironside-types@0.2.0 already exists on crates.io index`。
- **根因**：早期实验已经把这些版本发出去过。`--dry-run` 只做本地打包与编译，不会查索引；发布检查清单里没有"查 crates.io"这一步。
- **怎么修**：用户拍板改用 `0.2.0`，整仓 bump 后重跑 dry-run 通过；后续 0.3.0、0.3.1 都是新版本号。
- **验证到哪一步**：dry-run 通过、后续版本实际发出。但"索引上 0.2.0 确实不存在"当时没有直接查询，是从 dry-run 通过间接推断的。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-05

---

<a id="deploy-06"></a>

### DEPLOY-06 · Release Verify 全绿，publish 仍会 403：CARGO_REGISTRY_TOKEN 缺 `publish-new` / `publish-update`

`batch` 2026-12-14 · `severity` 高 · `status` 已修 · `source` `dsh/session-f23ae609` export:3542-3562,3849-3872

- **怎么出现**：`v0.3.1` 的 Release 里 Verify 与 CI 都已通过，`Publish to crates.io and GitHub Release` job 却在第一条 publish 就失败：`error: failed to publish ironside-core v0.3.1 ... the remote server responded with an error (status 403 Forbidden): this token does not have the required permissions to perform this action`。
- **怎么定位**：查 crates.io API：`ironside-reactivity` 已有 0.1.0 / 0.2.0，而 `ironside-core`、`ironside-engine`、`ironside-platform`、`ironside-render-gpu`、`ironside-render-terminal` 五个名字都还不存在。所以不是"名字被占"，是 `CARGO_REGISTRY_TOKEN` 缺 `publish-new` / `publish-update`。
- **怎么修**：新建带两个 scope 的 token，更新仓库 `release` environment 里的 `CARGO_REGISTRY_TOKEN`，然后 `gh run rerun 49247584849 --failed`（不必重新打 tag）。该 run 在 09:11:18 UTC 变为 `completed` / `success`。
- **教训**：verify 绿只说明代码门禁过了，不等于能发布；403 不要先猜成名字冲突，先查 crates.io API 与 token scope。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-06
