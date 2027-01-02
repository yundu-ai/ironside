# 01 · 发布与 CI 门禁

> 这一类坑的共同点：**本地绿、main 绿、Release 绿是三件事**。发布链路上的失败很少来自代码本身——tag 指向旧提交、平台条件编译、runner 没有 GPU，每一条都能让一个"已经修好"的提交继续红。

`topic` release-ci · `pitfalls` 13 · `batch` 2027-01-01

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

`batch` 2026-12-14 · `severity` 高 · `status` 已修 · `source` `claude-code/b1ac3248` CC:326-350 · `dsh/session-f23ae609` DSH:1868-1930 · `agy/ab4803f4` export:9815-9828,10248-10259 · `magent/01a279ba` export:24691-24702 · `magent/01a27d8c` export:23565-23620 · `claude-code/cd7bfb06` export:5228-5247

- **怎么出现**：CI 报 `error: field \`placeholder\` is never read --> crates/platform/src/native_island/linux.rs:21:5`，而本机跑同一条 `cargo clippy --workspace --all-targets --locked -- -D warnings` 是通过的。
- **根因**：`native_island.rs` 里写的是 `#[cfg(target_os = "linux")] pub mod linux;`，宿主是 macOS 时这个模块根本不参与编译；Windows 模块同理。默认 target 的绿只覆盖了 macOS 那一半。
- **怎么定位与修**：`rustup target add x86_64-unknown-linux-gnu` 后加 `--target` 重跑，逐字复现 CI 的错误行号；删掉字段后立刻又报 `error: unused variable: \`placeholder\``，再把参数改成 `_placeholder`，`windows.rs` 的同型死字段一并处理。
- **2026-12-15 固化门禁**：`agy/ab4803f4` 在 `crates/xtask/src/main.rs` 加入 `CROSS_CLIPPY_TARGETS`（`x86_64-unknown-linux-gnu` 与 `x86_64-pc-windows-msvc`），把双目标交叉 `clippy` 写进 `cargo release` 第 4 步门禁（提交 `8c89930`）并同步进 `.agents/rules/ironside-architecture.md` 与 `docs/RELEASE.md`。补这 23 行当时一度把 `xtask/src/main.rs` 推到 508 行，超出单文件 500 行上限，后续会话 `01a2794a` 已将其拆为 `release/{mod,version,tests}.rs` 收回。
- **2026-12-16~17 反向边界（C/汇编与 `pkg-config` 依赖打断交叉 `clippy`）**：macOS 无交叉 C 链接器与 Linux sysroot 时，开启拉入原生构建脚本的可选特性或依赖会立刻打断交叉 `clippy`——`01a279ba` 开启 `otel-otlp` 拉入 `ring v0.17.14` 报 `ToolNotFound: failed to find tool "x86_64-linux-gnu-gcc"`，`01a27d24-6dd8` 开启 `wasm-sandbox` 在交叉目标编译 `wasmtime v34.0.2` 失败，`01a27d8c` 在 `crates/ui` 引入 `rfd`/`muda`/`tray-icon` 时先因 `rfd` 单开 `xdg-portal` 漏配 `tokio` 触发 `build.rs` panic，补上后又因 Linux `muda`/`tray-icon` 拉入 `gobject-sys v0.18.0` 报 `pkg-config has not been configured to support cross-compilation`；另外 `cd7bfb06` 与 `01a27d8c` 在 Linux 剔除托盘后均触发 `ShowFromTray` 变体 `dead_code` 告警。解法是将 `otel-otlp`/`wasm-sandbox` 保持默认关闭特性隔离，`rfd` 使用 `default-features = false, features = ["xdg-portal", "tokio"]`，`muda`/`tray-icon` 仅挂 macOS/Windows `dev-dependencies`，并将托盘命令枚举限定到对应目标；同期 3A 阶段已把原先的 `linux.rs`/`windows.rs` placeholder 升级为真实 X11/Wayland 与 Win32 `EDIT` 宿主模块。
- **验证到哪一步**：Linux 与 Windows 两个 target 在 macOS 本机默认特性均 `Finished`（不需链接器），但 clippy 只检查不链接，Linux/Win32 运行期行为仍未在实机验证；新机器首次执行需先安装这两个 rustup target。
- **2026-12-30 ~ 2027-01-01 补充（Ubuntu Runner 磁盘写爆、黄金图系统字体漂移与 Android `kotlinc` 盲区）**：`agy/b8f07064` 在 macOS 本地跑完 `verify-release` 全绿后推线上 CI 连续 3 轮爆红——(1) `ubuntu-latest` 仅 ~14 GB 可用磁盘，默认 `-C debuginfo=2` 叠加多目标 Clippy 写爆空间报 `No space left on device (os error 28)` 与 `ld` `Bus error`；(2) `SoftwareRenderer::new()` 与 `GpuRenderer::new_headless()` 会加载宿主机字体，9 张黄金基线混入 macOS 系统字体在无桌面字体 Ubuntu 上回退内置 `Tuffy.ttf` 产生 1480 像素差异；(3) 本机缺 `ANDROID_HOME`/`kotlinc`，漏检 Kotlin 目录错位与 `= when (op)` 块返回语法错。后通过注入 `CARGO_INCREMENTAL=0` / `CARGO_PROFILE_DEV_DEBUG=0`、CI 清理预装目录、双渲染后端隔离字体只用 `Tuffy.ttf` 及本机补齐 NDK/`kotlinc` 解决；`codex/01a2bf8b-8313` 亦验证 macOS 免 Docker `--target x86_64-unknown-linux-gnu` 可直接复现 Linux `dead_code` 报错。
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
- **2027-01-01 补充（三轨门禁漂移收敛为单一真源）**：`agy/b8f07064` 比对发现本地 `cargo release --dry-run`、线上 `release.yml` 与 `ci.yml` 三边命令严重漂移（本地仅跑 6/8 `audit`、漏软件渲染 WASM Clippy 与 `bindgen --check`，线上 `release.yml` 完全没跑 `xtask audit`），且 `ironside-plugins` 错标 `publish = false`。现已收敛为 `cargo xtask verify-release`（及 `cargo gate:*`）单一真源入口，并拆出独立 `web.yml`。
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
- **2026-12-21 ~ 12-29 补充（Secret 未更新防呆与 GitHub 组织 `push: false` 权限）**：`codex/01a2bf8b-8313` 在用户要求重试前先查 `CARGO_REGISTRY_TOKEN` 的 `updated_at`，拦截了一次无效重跑；`magent/01a2943c` 证实组织普通成员（`role: "member"`）在 `yundu-ai/ironside` 上默认为 `push: false` 只读权限，触发 `git push` 403（同时提醒勿将浏览器 Cookie 误贴入会话）。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-06

---

<a id="deploy-07"></a>

### DEPLOY-07 · 悬空 `160000` gitlink、Worker 改名与 `devEngines: pnpm` 三连拦截 Cloudflare Workers 自动部署

`batch` 2026-12-20 · `severity` 高 · `status` 已修 · `source` `agy/bc287359`（export:5025-5055,5229-5255,6322-6352,7481-7496；Original line 122, 133, 177, 212）· `agy/74d3cff1`（export:4621-4622）· `magent/01a27c87`（export:8911-8935）

- **怎么出现**：将 `apps/web` 通过 GitHub 自动构建挂到自定义域名 `ironside.rs` 时连续四次受阻：① `cf` 默认登录账号下查不到 `ironside.rs` Zone；② 手动绑定 GitHub 后触发构建 `9465e8a9`，12 秒即失败：`Cloning repository... Failed: error occurred while updating repository submodules`（前一天 GitHub Actions `v0.4.0` 发布日志里也已出现 `fatal: No url found for submodule path 'crates-publish/ironside' in .gitmodules` 告警）；③ 修复克隆并推送 `805bbab` 后，构建通过但部署步骤报错：`Executing user deploy command: npx cf deploy --prebuilt` → `npm error code EBADDEVENGINES` / `Invalid name "pnpm" does not match "npm" for "packageManager"`。
- **怎么定位**：`cf` 多账号排查确认 `ironside.rs` 托管在另一账号（`cyrus-me` profile）；检查 Git 索引发现早期占坑包目录 `crates-publish/ironside` 内含独立 `.git` 且在初始提交 `e5f32d1` 时被误记为 `160000` gitlink，后续加进 `.gitignore` 无法清除已追踪索引；同时云端 Worker 名称为 `ironside-rs`，而本地 `apps/web/cloudflare.config.ts` 仍写着 `name: "ironside-web"`；最后定位 `apps/web/package.json` 的 `devEngines.packageManager` 强制锁定 `pnpm`，直接拒绝了 Cloudflare Workers Builds 默认生成的 `npx` 部署命令。
- **方案与取舍**：相比直接删掉本地占坑目录或放宽 `devEngines`，选择在本地完整保留 `crates-publish/ironside` 仅移除 Git 索引（`git rm --cached crates-publish/ironside`）、把 `cloudflare.config.ts` 的 `name` 对齐为 `"ironside-rs"`，并通过 Cloudflare API 将生产与预览部署命令改为 `pnpm exec cf deploy --prebuilt` 与 `pnpm exec cf previews deploy`。
- **怎么修与验证到哪一步**：提交 `805bbab` 推送 `main` 并更新部署命令后，重触发构建 `d87847e4` 返回 `build_outcome: success`（Worker 版本 `2ef764f9`），实测请求 `https://ironside.rs/` 返回最新静态产物（仅绑定了裸域名 `ironside.rs`，`www.ironside.rs` 未配置）。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-07

---

<a id="deploy-08"></a>

### DEPLOY-08 · Linux CI 软件 Vulkan 驱动 Mesa `lavapipe` 在并行单测下偶发 `SIGSEGV (signal: 11)`

`batch` 2026-12-20 · `severity` 高 · `status` 已修 · `source` `agy/c85eca0c`（export:125-136,3213-3246；Original line 6, 40）· `magent/01a2cd4e-2a8b`（export:8830-8895）

- **怎么出现**：仅改版本号的 `v0.5.0` 提交 `fdd0ae3` 触发 GitHub Actions `CI`（run `50021900425` / job `154197227351`），在 `Run test suite` 执行 `cargo test --workspace --locked` 时崩溃：`error: test failed, to rerun pass '-p ironside-render-gpu --test headless_primitives'`，进程以 `signal: 11, SIGSEGV: invalid memory reference` 异常退出。
- **怎么定位**：核查 `crates/render/gpu` 确认全库零 `unsafe` 代码，且同一提交 `fdd0ae3` 在同样运行于 `ubuntu-latest` + Mesa `lavapipe` 的另外两个任务（`CI` 的 `Rust Code Coverage` 与 `Release` 的 `Verify Release Gates`）均顺利通过。对照 `crates/render/gpu/tests/headless_primitives.rs` 与 `renderer/mod.rs` 锁定原因：Cargo 默认多线程并行运行 3 个测试，每个测试同时调用 `GpuRenderer::new_headless_async()` 创建并销毁独立 `wgpu::Instance` / `Device` 与 WGSL→LLVM JIT 上下文，触发软件驱动 `lavapipe` / `llvmpipe` 的多线程对象销毁竞态。
- **2027-01-01 复发与根治**：在 `magent/01a2cd4e-2a8b` 复跑线上 CI 时先为 `ironside-render-gpu` 加上 `--test-threads=1`（`8f00918`），但随即在 `ironside-ui --lib` 的 29 个单元测试（同样并发创建 `GpuRenderer::new_headless()`）再次触发同一 `SIGSEGV`。最终在 `847f7f4` 新增 `crates/render/gpu/src/renderer/software_guard.rs` 实现进程级、同线程可重入且支持跨线程 `Drop` 的 `SoftwareDriverPermit`：仅对 `wgpu::DeviceType::Cpu` 串行化持有（置为 `GpuRenderer` 最后一个字段 `_software_driver_permit`，保证先析构 `Device`/`Queue` 再释放许可），硬件 GPU 零损耗。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-08

---

<a id="deploy-09"></a>

### DEPLOY-09 · `cargo release --push` 先落本地提交与 Tag 再被远端 `403` 与代理缺失截断，留下半发布态

`batch` 2026-12-20 · `severity` 中 · `status` 未修 · `source` `magent/01a292be`（export:13179-13187,13225-13244；Original line 260, 267）· `current session 2026-12-20`

- **怎么出现**：在 `01a292be` 中执行 `git push origin main` 与在 `2026-12-20` 当前会话中执行 `cargo release 0.6.0 --push` 时先后撞上两层阻碍：① macOS 系统代理（`127.0.0.1:7897`）未自动同步至非交互终端环境变量，直连 `https://github.com` 报 `curl: (28) Operation timed out` 或 `git ls-remote` 长时间挂起；② 注入代理执行 `cargo release 0.6.0 --push` 后，全部 5 步门禁与打包干跑通过，第 6 步已在本地创建发版提交 `a50d645`（`chore(release): bump workspace version to 0.6.0`）并打上注解 Tag `v0.6.0`，最后一步 `git push origin main` 却返回 `remote: Permission to yundu-ai/ironside.git denied to Mt-Youya.` / `The requested URL returned error: 403`（`exit 128`），发布流程在已改版本、已占 Tag 但未推送的状态下中止。
- **怎么定位**：执行 `gh auth status` 与 `git config --show-origin --get-regexp credential` 确认，本机 `git` HTTPS 凭据委托给 `gh auth git-credential`，当前活跃账号为对 `yundu-ai/ironside` 无写权限的 `Mt-Youya`，而保存的另一账号 `cyrus-doyle` 返回 `HTTP 403: Sorry. Your account was suspended`，且本机未配置 GitHub SSH 密钥指纹。
- **方案与取舍**：`crates/xtask/src/release/mod.rs` 当前在第 1 步只检查分支与工作区干净，不校验远端连通性与推送写权限；应在改动 `Cargo.toml` 或打 Tag 之前增加远端访问/账号预检（如 `--push` 模式下先检查 `git push --dry-run` 或 `gh` 权限）。在已落本地 Tag 的半发布态下，切勿重复执行 `cargo release 0.6.0`（会被同名 Tag 拦截），只需修复账号权限后直接推送 `main` 与 `v0.6.0`。
- **怎么修与验证到哪一步**：截至 `2026-12-20`，`v0.6.0` 仍停留在本地提交 `a50d645` 与本地 Tag `v0.6.0` 待用户重新授权后推送，`xtask` 推送前预检尚未实现。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-09

---

<a id="deploy-10"></a>

### DEPLOY-10 · `xtask package` 打包清单脱节、虚假审计声明与 `is new` 脚手架模板锁死未发布版本

`batch` 2027-01-01 · `severity` 高 · `status` 部分修复 · `source` `magent/01a2a912-296f`（export:20545-20608）· `magent/01a2a912-296e`（export:25444-25453,25525-25605）· `magent/01a2c5bc-9e12`（export:36145-36196）· `codex/01a2c3e5-761c`（export:1246-1275）

- **怎么出现**：① `xtask package` 早期存在多项静默漂移：`ios.rs` 写 `module IronsideBridge`（缺 `C` 前缀，Swift 侧引 `CIronsideBridge` 无法编译）且写 `.iOS(.v15)`；Android/HarmonyOS 原样拷贝带相对路径的 `CMakeLists.txt` 且漏同步新拆分的 `.c`/`.kt`/`.ets` 文件（`package/mobile/tests.rs` 只查旧文件名形成假绿）；`manifest.rs` 硬编码 `"zero_debug_residue": "enforced"` 却从未扫描移动二进制；`validate_safe_ident` 漏过滤 shell 元字符；`web_guard.rs` 与 `residue.rs` 规则分裂；② `codex/01a2c3e5` 在仓外实测 `is new` 全部 3 套模板（`minimal`/`desktop-agent`/`six-platform`）时，模板锁定 crates.io 上尚未发布的 `ironside-core 0.6.0` 导致 `cargo build` 全部失败，切本地源码后也仅打印控制台文本、无交互窗口。
- **怎么定位与修**：`01a2a91c` 修复 `CIronsideBridge`、`.iOS(.v16)`、动态 `CMakeLists.txt`、诚实输出 `"pending_binary_build"`、元字符校验与 `web_guard` 收口；`01a2c5bc` 后补齐三端打包文件清单同步与单包 `ironside` 模板迁移。
- **验证到哪一步**：`crates/xtask` 修复已过 `cargo test -p ironside-xtask` 与后续 `cargo gate:crates`；`is new` 仓外模板在 `v0.7.0` 发布后由 `new_scaffold.rs` 覆盖，但部分移动真机打包分支（如 Android `gradlew` 完整 AAR 实机产物）仍受本机环境限制。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-10

---

<a id="deploy-11"></a>

### DEPLOY-11 · 跨端 C-FFI 胶水治理四连雷与 iOS `xcodebuild` 纯头文件 Target / 条件宏双连坑

`batch` 2027-01-01 · `severity` 高 · `status` 已修 · `source` `magent/01a2ba86-153e`（export:3165-3195,13931-13950）· `magent/01a2c480-f102`（export:5435-5455,8810-8820）· `magent/01a2cac2-79a7`（export:8085-8150,9235-9315）· `magent/01a2a7d2-b878`（export:39244-39312,44044-44130）

- **怎么出现**：① Android `ironside_jni.c` 与 HarmonyOS `ironside_napi.c` 潜伏 9 处双前缀拼写错误（`ironside_jni_ironside_jni_*` / `ironside_napi_ironside_napi_*`），原 `check-mobile-env.sh` 仅做 `-fsyntax-only` 且漏传 `-I` 路径未检出；② 手工改动生成文件 `ironside_control_napi_gen.c` 致 `bindgen --check` 失败，且 DevEco SDK `llvm/bin/clang` 为软链被 `find -type f` 漏检；③ Swift 拆分出 7 个新文件后旧脚本与手写 `IronsideAccessibility.swift` 产生 `cgRect` 重声明；④ 物理 iPhone `xcodebuild` Release 链接报 `CIronsideBridge.o` 缺失（SwiftPM 纯头文件 C target 无 `.c` 单元），Debug 模式 `IronsideViewController.swift` 报 `ironside_preview_*` 符号不可见（`IronsideBridge.h` 未按 `DEBUG` 引入 `IronsidePreviewBridge.h`）。
- **怎么修**：修复双前缀并升级 `check-mobile-env.sh` 为离线桩头 + 真实 SDK 双模式 `-std=c11 -Wall -Wextra -Werror` 真编译+链接门禁（含 `clang` 软链探测）；生成胶水变动全部沉淀至 `crates/xtask/src/bindgen/`；新增 `CIronsideBridge/shim.c` 并在 `IronsideBridge.h` 用 `#if defined(IRONSIDE_PREVIEW_CLIENT) || defined(DEBUG)` 引入预览头文件。
- **验证到哪一步**：`xtask bindgen --check` 退出码 0，`check-mobile-env.sh` 离线 `PASS=13 FAIL=0` / 真实 OHOS NDK `PASS=14 FAIL=0`，物理 iPhone 17 Pro Release 与 Debug `xcodebuild` 均 `** BUILD SUCCEEDED **`。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-11

---

<a id="deploy-12"></a>

### DEPLOY-12 · iOS 真机 `PingFang` `hvgl` 字体空白、`CADisplayLink`/`GlyphAtlas` 瓶颈与 HarmonyOS 首跑五连坑

`batch` 2027-01-01 · `severity` 高 · `status` 已修 · `source` `agy/70db2f75-d8bf`（export:15285-15315）· `magent/01a2a7d2-b878`（export:27548-27595）· `magent/01a2bf83-cd0d`（export:22985-23028）· `agy/4ee32d9b-5cb0`（export:14898-14924）· `agy/a39bde59-d7b5`（export:18025-18050）

- **怎么出现**：物理 iPhone 17 Pro（iOS 27）与 HUAWEI nova 16（HarmonyOS API 26）真机首次点亮集中暴露端侧硬件/OS 差异：① iOS `fontdb::load_system_fonts()` 空转、可变 `SFUI.ttf` 变横条、`PingFangUI.ttc` 含 Apple 专有 `hvgl` 轮廓表致 `swash` 解码为空白，设成默认 `sans_serif` 后整屏无字；② `xctrace` 采样暴露 `RichText` 测量漏逐 span 塑形（模态浮层 `compute_overlays` 同漏）、`GlyphAtlas` 逐字形 `write_texture` 触发 `IOGPUResourceCreate`、`CADisplayLink` 与 UIKit 回调同帧双倍提交引发 37–41ms 卡顿；③ HarmonyOS 首跑暴露 `libironside_napi.so` `DT_NEEDED` 固化 macOS 绝对路径、ArkTS 44 处严格类型报错、C/ArkTS 双重触摸与缺 `redraw_tsfn` 唤醒、`@StorageProp` 安全区未透传，以及 `target_env = "ohos"` 回退只读 `.mise-data` 导致 SQLite 打开失败静默黑屏（`draws=1`）。
- **怎么修**：iOS 通过 `swash` 自检过滤 + `db.load_font_file`（mmap）+ `apple_raster.rs` CoreText/CoreGraphics 回退、抽共享 `measure_text_leaf`、`GlyphAtlas` 脏行带批量合并上传、单 VSync `scheduleRender()` 解决；HarmonyOS 修正 CMake 链接、单通道 N-API 触摸与 `redraw_tsfn` 唤醒、沙箱 `/data/storage/el2/base/files/...` 与安全区透传。
- **验证到哪一步**：物理 iPhone 17 Pro `xctrace` 实测首帧 `1.685s → 1.279s`、Hitches `32 → 1`；物理 HUAWEI nova 16 完成 5 页实机点击与截屏复验。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-12

---

<a id="deploy-13"></a>

### DEPLOY-13 · 精简 Ubuntu 镜像缺 `Noto Color Emoji` 致 GPU 表情测试失败与 `Cargo.lock`/WASM/`no_std` 交付边界

`batch` 2027-01-01 · `severity` 中 · `status` 部分修复 · `source` `codex/01a2cd05-37b9`（export:1605-1638）· `codex/01a2c3e5-761c`（export:1276-1325）· `magent/01a2ae79-5ff2`（export:10720-10775）· `magent/01a2bfcf-6475`（export:12610-12635）· `magent/01a2b68d-a056`（export:5109-5125）

- **怎么出现**：多端与跨环境构建暴露 4 类交付边界：① 精简 Ubuntu 容器仅装 DejaVu 缺 `fonts-noto-color-emoji`，致 GPU 彩色表情像素测试失败；② 并发修改 `Cargo.toml` 依赖未同步 `Cargo.lock` 阻断 `--locked`，或 `crates/ui` 默认启用 `ironside-render-software` 在 `wasm32` 下被裁剪触发 `-D unused-dependency`，以及 `pub use` 暴露 `pub(crate)` 模块报 `E0365`；③ 无 NDK 时 `is doctor --target android` 仍报就绪、`bindgen --check` 漂移、ESP32 真实固件特性触发 `compile_error!`；④ `taffy`/`tiny-skia`/`cosmic-text` 无法直入 ESP32 `no_std`。
- **怎么修**：Ubuntu 容器补装 `fonts-noto-color-emoji` 后 4 项 GPU 测试全过；嵌入式彻底独立为零外部依赖 `#![no_std]` `crates/render/embedded`；`Cargo.lock` 与 `wasm32` 特性隔离均已在对应会话修复。未闭合项：Rosetta 转译 Ubuntu 下压测曾偶发 1 次未复现崩溃，Windows 原生 DX12 与 ESP32 真实固件运行仍未完全覆盖。
- 📎 excerpt: [evidence.gz](./evidence.gz) → DEPLOY-13
