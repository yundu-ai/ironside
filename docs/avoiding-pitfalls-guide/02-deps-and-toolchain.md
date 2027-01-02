# 02 · 依赖升级与本机工具

> 这一类坑的共同点：**升级的破坏不在版本号，而在类型体系、平台 API 和本机残留缓存**。每一条都能让 `cargo check` 报出一个与真实原因相距很远的位置。

`topic` deps-toolchain · `pitfalls` 13 · `batch` 2027-01-01

---

<a id="tool-01"></a>

### TOOL-01 · 一次"全升最新"把类型体系升级与平台 API 漂移混在一批

`batch` 2026-12-14 · `severity` 高 · `status` 已修 · `source` `magent/01a26b10`（chat_history 第 1448 行起；export:40496-40522）

- **怎么出现**：用户把第三方包全部升到最新后 `cargo check --workspace --all-targets` 报错。一次 `cargo update` 锁定了 65 个包：`wgpu`、`winit 0.29 → 0.30`、`objc2 0.4 → 0.5.3`、`naga 22 → 24`。
- **连锁症状**：`error[E0432]: unresolved import \`ironside_types::Result\``、`no method named \`show_window\` / \`run_event_loop\``、`no method named \`currentEditor\` for \`&Retained<NSTextField>\``、`call to unsafe function ... requires unsafe block`、`E0502 cannot borrow *self as mutable`。同一批里既有"方法名变了"，也有"FFI 变成 unsafe"，还有"这个 API 根本不存在"。
- **根因**：把依赖树升级、平台 trait 形状、objc2 的 unsafe 语义、GPU 后端四层变化混成一次提交；任何一步失败都掩盖其余步骤的真实状态。
- **怎么修**：先补 trait 与调用点，再按 objc2 0.5 的语义逐条加 `unsafe` 与显式类型参数，每改一类只重跑一次 `cargo check`；最后 headless Metal 测试真实通过。
- **可复用结论**：按下述顺序分批升级，每批单独验证——依赖树 → 平台 trait → 平台 FFI → GPU 后端。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-01

---

<a id="tool-02"></a>

### TOOL-02 · Taffy 0.5 → 0.16.1 是类型体系破坏，改 import 过不了

`batch` 2026-12-14 · `severity` 高 · `status` 已修 · `source` `magent/01a26b10`（chat_history 第 1676 行起；export:45930-45948）

- **怎么出现**：升级后 `cargo check` 报 `error[E0308]: mismatched types`，`expected \`LengthPercentageAuto\`, found \`Dimension\``。用户给的任务里写明"不允许通过删除功能、绕过类型检查或使用不安全转换来解决问题"。
- **根因**：0.16 用 `CompactLength` 承载 `Dimension` / `LengthPercentage`，`min_size` / `max_size` 的语义与样式 helper 的泛型参数一起变了，`compute_layout_with_measure` 的闭包签名也变了；`tp::fr(1.0)` 还会触发 `float_literal_f32_fallback` 的未来不兼容警告。
- **怎么修**：以"项目当前实际使用的 0.16.1 源码"为唯一依据逐文件改 `taffy_map.rs` / `tree.rs`，并补三类测试（尺寸映射、对齐映射、约束合并），最后把 `taffy = "0.16"` 落盘。
- **验证到哪一步**：`cargo test -p ironside-layout` 的单测与集成测试通过；同轮 `cargo check --workspace --all-targets` 因额度耗尽没跑完，只在事后用仓库现状确认依赖已升级。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-02

---

<a id="tool-03"></a>

### TOOL-03 · MSRV 1.85 会被 bench 里的新 std 方法打破

`batch` 2026-12-14 · `severity` 中 · `status` 已修 · `source` `magent/01a26b10`（chat_history 第 1214 行；export:35034-35054）

- **怎么出现**：`error: current MSRV (Minimum Supported Rust Version) is \`1.85.0\` but this item is stable since \`1.87.0\` --> crates/layout/ironside-layout/benches/layout_baseline.rs:245:28`，用的是 `tick.is_multiple_of(2)`。
- **根因**：clippy 的 `incompatible_msrv` 会读 `rust-version`，而 `--all-targets` 把 `benches/` 也纳入检查。主代码守住了 MSRV，基准代码没守住。
- **怎么修**：基准里改回 `tick % 2 == 0`，并注明"兼容 Rust 1.85 MSRV"。
- **验证到哪一步**：其后全仓 `cargo clippy ... -D warnings` 零警告。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-03

---

<a id="tool-04"></a>

### TOOL-04 · 本机 cargo registry 里的旧包会伪装成"你的代码报错"

`batch` 2026-12-14 · `severity` 中 · `status` 已修 · `source` `antigravity/ab4803f4` step 090、109 · `magent/01a278a7`（export:14114-14138,14178-14210,14250-14275；Original line 636–644）· `magent/01a279ba`（export:25362-25382）· `magent/01a2887c`（export:290-313）

- **怎么出现**：用户贴回来的终端报错是 `error[E0308]: mismatched types --> ~/.cargo/registry/src/-8ebad6d05e147368/ironside-layout-0.3.0/src/taffy_map.rs:35:20`，看起来像工作区源码坏了。但工作区里 `taffy_map.rs` 的对应行并不是这个内容。
- **根因**：`cargo publish --dry-run` 会把待发布 crate 打成包、解压到本地虚拟 registry 的缓存目录再编译。这个 `-8ebad6d05e147368/ironside-layout-0.3.0` 是 14:34 一次 dry-run 留下的旧快照，不是当前代码。
- **怎么定位与修**：先看报错路径是不是在仓库里——不在，就是打包副本；`rm -rf` 这个解压目录后重跑 `cargo release 0.3.0 --dry-run`，`exit 0`。
- **2026-12-15 升级复发（连 `rm -rf target/package` 也清不掉）**：在 `magent/01a278a7` 中，工作区版本号保持 `0.3.1` 不变，先跑过一次 `cargo publish --workspace --dry-run --locked --allow-dirty`；审查修复阶段给 `ironside-core` 新增 `CapabilityPolicy::may_invoke_action` 后再跑同一条命令，`ironside-kernel` 校验直接报 `error[E0599]: no method named \`may_invoke_action\` found for struct \`CapabilityPolicy\``，甚至先 `rm -rf target/package`再重跑也报同样的错——Cargo 按默认`<target-dir>/package/tmp-registry`路径与`(name, version)`键控缓存，跳过了重新解包`ironside-core v0.3.1`。改传 `--target-dir /tmp/ironside-publish-verify`更换临时注册表路径后，日志重新出现`Unpacking ironside-core v0.3.1` 并全部 8 个可发布 crate 验证通过。
- **2026-12-16 & 2026-12-19 再次复发**：`01a279ba`（`0.4.0` 未递增时校验报 `unresolved imports ParsedTraceParent` / `no variant StorageFailed`）与 `01a2887c`（`0.5.0` 已发布、工作区未递增直接校验打包 tarball 报 `DrawCall::Image has no field named alt_text` 与 `no method named with_focused found for BuildContext`）先后重演同一现象；通过 `cargo release 0.6.0 --dry-run` 同步递增版本后，10 个可发布 crate 打包校验全部通过。
- **可复用结论**：报错路径落在 `~/.cargo/registry/src/<hash>/` 或同版本号重跑 `publish --dry-run` 报“刚加的方法找不到”时，直接怀疑本地缓存副本或已发布的旧版索引；验证打包时使用全新的版本号（`cargo release <new-ver> --dry-run`）或全新 `--target-dir`。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-04

---

<a id="tool-05"></a>

### TOOL-05 · 版本号散在 Cargo.toml 三处，手改必漏

`batch` 2026-12-14 · `severity` 中 · `status` 已修 · `source` `magent/01a26b10`（chat_history 第 1652、1674 行；export:45350-45358）

- **怎么出现**：把 workspace 版本改到 `0.3.0` 后，`error: failed to select a version for the requirement \`ironside-geometry = "^0.2.0"\``，`candidate versions found which didn't match: 0.3.0`，`required by package \`ironside-a11y v0.3.0\``。
- **根因**：版本同时存在于三处——`[workspace.package].version`、`[workspace.dependencies]` 里 16 个内部依赖的 `version`、以及 `Cargo.lock`。只改了第一处，`ironside-a11y` 仍按 `^0.2.0` 解析。
- **怎么修**：写零依赖的 `crates/tools/ironside-xtask` 并加 `.cargo/config.toml` 别名，用 `cargo release <ver>` 一次改两处 `Cargo.toml`、跑 `cargo check` 同步 lock、跑五项门禁、失败自动还原，再 commit/tag/可选 push。
- **验证到哪一步**：`cargo release 0.3.0 --dry-run` 真跑，186 项测试与 14 个可发布 crate 的打包校验通过，演练后工作区原样还原，用户本地未提交改动保留。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-05

---

<a id="tool-06"></a>

### TOOL-06 · macOS `zsh` 中 `for path in ...` 覆写 `$PATH`，`curl` 全部 `command not found` 却仍 `exit 0`

`batch` 2026-12-15 · `severity` 高 · `status` 已修 · `source` `magent/01a27888`（export:9282-9310；Original line 401–402）· `magent/01a27c87`（export:6320-6329；Original line 118）

- **怎么出现**：接入品牌图标后，agent 在 macOS `/bin/zsh` 下运行 `for path in /favicon.svg /favicon.ico ...; do code=$(curl ...); echo "${path} -> ${code}"; done` 校验 8 个静态资源。循环每轮都输出 `(eval):9: command not found: curl`，所有资源的状态码均为空，命令最终退出码却为 `0`。次日在 `01a27c87` 部署 Cloudflare 校验线上 5 个路由时再次复发（`/ -> (eval):2: command not found: curl`，同样 `exit: 0`）。
- **怎么定位**：`zsh` 里小写 `path` 是与环境变量 `$PATH` 双向绑定的特殊数组变量（tied parameter）。循环把 `path` 依次赋成 `/favicon.svg` 等 URL 路径，直接覆写了可执行文件搜索路径 `$PATH`，导致循环体内找不到 `curl`；同时脚本未设 `set -euo pipefail`，命令替换失败被吞掉。
- **方案与取舍**：在 zsh 脚本里改用 `url_path` 等非保留变量名，或改用脚本语言的原生 HTTP 客户端检查状态码与响应字节数。该会话选择在 Node 验证脚本 `/tmp/ironside-e2e-verify.mjs` 中用 `fetch()` 校验。
- **怎么修与验证到哪一步**：改用 Node `fetch()` 后，8 个静态图标与 `site.webmanifest` 均实测返回 HTTP `200` 且内容非空。
- **预防**：在 macOS `/bin/zsh` 下禁止使用 `path`、`fpath`、`manpath`、`cdpath` 作为循环或局部变量名，校验脚本统一开启 `set -euo pipefail`。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-06

---

<a id="tool-07"></a>

### TOOL-07 · Rust 2024 `impl Trait` 默认捕获输入生命周期，`proptest` 宏把 `{` 与 `{var:?}` 展开成非法格式串

`batch` 2026-12-15 · `severity` 中 · `status` 已修 · `source` `magent/01a2794a`（export:15041-15075,15206-15225,23096-23140；Original line 218–246, 400–404）

- **怎么出现**：① 精简 `crates/engine/tests/widget_tree_sync_and_hit_test.rs` 时，agent 抽出辅助函数 `fn capture_changes(rt: &Runtime) -> (Rc<RefCell<Option<WidgetChanges>>>, impl Drop)`，编译立刻在全部 `rt.update()` / `rt.mount()` 处爆发 12 个 `error[E0502]: cannot borrow \`rt\` as mutable because it is also borrowed as immutable`。② 编写 5 个 `proptest` 属性测试文件时，连续 5 轮编译失败：`prop_assert!(matches!(..., ParentMismatch { .. }))`和`prop_assert!(validate_action_output(&desc, &json!({ "ok": true })).is_ok())`报`error: invalid format string: expected \`}\`, found \`.\` / \`\\"\``；`prop_assert_eq!(..., "hit_test mismatch at {p:?}")`报`error: there is no argument named \`p\``；`prop_assert_eq!(log.borrow().as_slice(), ...)`报`E0716`。
- **怎么定位**：`rustc` 直接点出两类语言与宏机制——Rust 2024 Edition 调整了返回位置 `impl Trait` 生命周期捕获规则，默认捕获入参 `rt: &Runtime` 直到 `_sub` 离开作用域；`proptest` 的 `prop_assert!` 会把 `stringify!(cond)` 喂给 `format_args!`，条件中的结构体花括号 `{` 会破坏格式串，且 `concat!` 展开后不支持 inline 变量捕获 `{p:?}`。
- **方案与取舍**：辅助函数可选 `impl Drop + use<>` 或直接返回具体类型 `ChangeSubscription`，选了更直观的具体类型；`proptest` 含 `{` 的断言改为先绑定 `let ok = ...; prop_assert!(ok, ...)`，格式消息改为位置参数 `"{:?}", p`。
- **怎么修与验证到哪一步**：全部修正后，5 个属性测试套件、`layout_engine`（17 用例）与 `widget_tree_sync_and_hit_test`（9 用例）全部编译运行通过。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-07

---

<a id="tool-08"></a>

### TOOL-08 · `apps/web` 的 `oxlint` 门禁实为空转：`package.json` 漏装依赖，且 `.oxlintrc.json` 引用不存在的本地 JS 插件

`batch` 2026-12-15 · `severity` 高 · `status` 已修 · `source` `magent/01a27785`（Original line 212, 486）· `magent/01a27856`（export:8038-8052,10918-10925）· `magent/01a27888`（export:8783-8808；Original line 382–387）· `magent/01a27ca0`（export:15236-15241）

- **怎么出现**：`apps/web` 根目录同时放着 `.oxlintrc.json`、`.oxfmtrc.json` 和 `.agents/rules/web-architecture.md` 门禁规范，但在三场前端会话里 `oxlint` 一次都没有跑通。在 `01a27856` 中执行检查报 `oxlint not found` / `oxfmt not found`；在 `01a27888` 中运行 `pnpm exec oxlint` 直接 `exit 1`，报错 `Failed to load JS plugin: ./scripts/oxlint-plugin-arrow-to-function.mjs`。
- **怎么定位**：回溯两处配置发现双重断层：① `01a27785` 搭建脚手架时把 `oxlint` / `oxfmt` 留在 `pnpm-workspace.yaml` 的 `catalog:` 里，却漏写进 `apps/web/package.json` 的 `devDependencies` 与 `scripts`；② `.oxlintrc.json` 第 17 行硬编码 `"jsPlugins": ["./scripts/oxlint-plugin-arrow-to-function.mjs"]`，该脚本文件是从其他项目复制来的残留，在 `ironside` 仓库根本不存在（同期 `.agents/rules/web-architecture.md` 也残留了外部仓库的 `make gate-fe`、`apps/agents`、`@yundu/ui/base/select` 路径，`.claude/rules/` 下也缺 `web-architecture.md` 软链）。
- **方案与取舍**：补齐 `apps/web/package.json` 中的 `oxlint`/`oxfmt` 依赖与脚本，移除 `.oxlintrc.json` 中不存在的本地 JS 插件，并同步清理规则文件里的跨仓残留与补齐 `.claude/rules/web-architecture.md` 软链。
- **怎么修与验证到哪一步**：后续提交 `c926164` 与 `37e411c` 已补齐 `apps/web/package.json` 的 `"oxlint": "catalog:"`、移除缺失本地 JS 插件并校准规则软链与 CI 前端门禁；`01a27ca0` 与后续多场前端会话实测 `pnpm exec oxlint` 恢复真实执行并稳定通过（0 error）。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-08

---

<a id="tool-09"></a>

### TOOL-09 · `clippy.toml` 禁 `Instant::now` 拦住原生 `benches/`，裸跑 `rustfmt` 不识别 Rust 2024 `let-chains`

`batch` 2026-12-20 · `severity` 中 · `status` 已修 · `source` `magent/01a27d8c`（export:28118-28139；Original line 1248–1250）· `magent/01a281b6`（export:12400-12430；Original line 179–180）

- **怎么出现**：① 在 `01a27d8c` 为 `crates/widget` 编写性能基线 `benches/table_refresh_baseline.rs` 后跑全量门禁，`cargo clippy --workspace --all-targets --locked -- -D warnings` 报错：`error: use of a disallowed method 'std::time::Instant::now' --> crates/widget/benches/table_refresh_baseline.rs:112:17`。② 在 `01a281b6` 修改 `crates/engine/src/semantic_surface/a11y/{actions,mod}.rs` 后直接运行 `rustfmt crates/engine/src/semantic_surface/a11y/*.rs`，工具立即 `exit 1` 报错 `error: let chains are only allowed in Rust 2024 or later`。
- **怎么定位**：① 按 ADR-0018 无头/WASM 规范，`crates/widget/clippy.toml` 通过 `disallowed-methods` 禁止调用 `Instant::now`；该规则作用于整个 crate 的 `--all-targets`，连仅在原生宿主运行的 `benches/` 也被一并拦截（同会话及 `01a292be` 另在 `ironside-widget` 与 `log-studio` 示例中再度撞中 MSRV 1.85 vs 1.87 稳定项的 `clippy::incompatible-msrv`）。② 裸调 `rustfmt <files>` 不解析 `Cargo.toml` 的 `edition = "2024"`，默认按旧 edition 解析合法的 `if ... && let Some(...)` 链式绑定。
- **方案与取舍**：`clippy.toml` 保留库代码对 `Instant::now` 的硬禁令，仅在原生基准文件顶部显式加 `#![allow(clippy::disallowed_methods)]`；格式化代码统一使用 `cargo fmt`（由 Cargo 自动传入 `--edition 2024`），避免直接裸调 `rustfmt` 遗漏 edition 参数。
- **怎么修与验证到哪一步**：在 `table_refresh_baseline.rs` 顶部加入 lint 豁免后，全目标 `clippy`（含 `wasm32-unknown-unknown` / `wasm32-wasip2`）与 `cargo fmt --all -- --check` 均零告警通过。
- **2026-12-29 ~ 12-30 复发**：`01a2bfa7-f4e2` 与 `01a2c523-0704` 等 4 个会话继续因裸调 `rustfmt` 触发 `let chains are only allowed in Rust 2024 or later`，必须统一用 `cargo fmt` 或显式 `--edition 2024`。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-09

---

<a id="tool-10"></a>

### TOOL-10 · 多目标交叉编译与并发测试撑爆磁盘配额（151GB / `os error 28`），必须默认注入 `CARGO_INCREMENTAL=0`

`batch` 2027-01-01 · `severity` 高 · `status` 已修 · `source` `magent/01a2a7d2-b878`（export:17596-17695）· `magent/01a2b319-1440`（export:6718-6785）· `magent/01a2cd4e-2a8b`（export:2886-2925,3952-3999）

- **怎么出现**：连续运行宿主机 + 6 个交叉目标（`wasm32-wasip2`/`wasm32-unknown-unknown`/`aarch64-apple-ios`/`ios-sim`/`x86_64-linux`/`x86_64-windows`）或并发跑 7 路 Subagent `cargo test` 后，磁盘被 `target/debug`（151GB，合计 >176GB）彻底写满，触发 `No space left on device (os error 28)` 与 `FS_DISK_QUOTA_EXCEEDED` 直接击穿正在收尾的长耗时 Subagent；此后 `cargo test --workspace` 跑 `ironside-cli --test new_scaffold`（在临时目录编译 457 个 crate）也因未设 CI 环境变量再次撑爆临时盘。
- **怎么修**：清理过期产物并落地 `cargo gate:*` 门禁编排器，默认自动注入 `CARGO_INCREMENTAL=0` 与 `CARGO_PROFILE_DEV_DEBUG=0` 消除百 GB 级增量缓存碎片。
- **验证到哪一步**：补齐两个环境变量后 `new_scaffold` 2/2 通过，全工作区与 `cargo gate:*` 稳定运行。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-10

---

<a id="tool-11"></a>

### TOOL-11 · `zsh` 默认关闭变量分词致跨平台 Clippy 循环静默失效，且内置只读变量 `status` 导致后台监控脚本退出

`batch` 2027-01-01 · `severity` 高 · `status` 已修 · `source` `codex/01a2bf8b-81bf`（export:13280-13340）· `magent/01a2cd4e-2a8b`（export:4995-5010,6285-6302）

- **怎么出现**：① 在 macOS `zsh` 下执行 `for t in "--target x86_64-unknown-linux-gnu" ...; do cargo clippy ... $t | grep ...; done` 时，因 `zsh` 默认关闭 `SH_WORD_SPLIT`，`$t` 未拆分为两个参数而整体传给 cargo 报错 `unexpected argument`，且管道吞掉退出码险些被误判为通过；② 后台 `monitor` 轮询 CI 状态时在 `zsh` 脚本里写了 `status=$(...)`，命中 `zsh` 内置只读变量 `status`（等价于 `$?`）直接冲突退出；另 `macos-latest` Runner 排队 15 分钟超时取消也会把整体 Run 标红。
- **怎么修**：循环变量只放 target triple 并在命令行显式写 `--target $t`、开启 `set -o pipefail`；监控变量更名为 `run_status`；排查 CI 失败时先逐 Job 核对 `conclusion`。
- **验证到哪一步**：交叉 Clippy 与后台 CI 监控均恢复正常并准确回报结果。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-11

---

<a id="tool-12"></a>

### TOOL-12 · Rust 2024 `gen` 保留字、`rstml` `rsx!` 过程宏三大陷阱与非 ASCII 原始字节串

`batch` 2027-01-01 · `severity` 中 · `status` 已修 · `source` `magent/01a2bb63-2062`（export:2879-2909,8580-8630,9145-9168）· `magent/01a2c523-0704`（export:15155-15195）· `magent/01a2ae4b-3082`（export:6360-6445）· `magent/01a2ae04-df00`（export:16965-17055）

- **怎么出现**：① 基于 `rstml 0.13.1` 实现 `rsx!` 过程宏时连撞三坑：无引号文本被 Rust 词法器破坏（`don't` 报生命周期/字符字面量错）、`Node::Custom(never) => match *never {}` 因 `rstml::node::Infallible` 为私有字段元组结构体报 `E0004`、JSX `attr={expr}` 展开为 `({20})` 触发 `-D unused_braces`；且单包 `ironside` 重导出 `ui!` 时未用 `$crate::__private` 卫生路径导致仓外工程 `E0433`；② Rust 2024 测试写 `let gen = Command::new(...)` 命中新保留关键字 `gen`；③ 测试 JSON 写 `br#"..."#` 含中文或 `#112233` 触发非 ASCII 字节串与提前闭合错；④ `objc2` `AnyClass` 盲写 `instances_respond_to` 报 `E0599`（实为 `responds_to`）。
- **怎么修**：`rsx!` 文本改带引号插值串、改用 `unreachable!`、单表达式块脱壳、统一 `$crate::__private` 卫生导出并重命名 `gen`、改用 `r##"..."##.as_bytes()`。
- **验证到哪一步**：`rsx!` 单测、`compile_fail` 诊断、全量示例迁移与多目标 `-D warnings` Clippy 全通。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-12

---

<a id="tool-13"></a>

### TOOL-13 · WASM/WASI 沙箱无宿主机目录致语料测试失败，且 Windows 软链与 Python `tomllib` 存在跨平台差异

`batch` 2027-01-01 · `severity` 中 · `status` 已修 · `source` `agy/b8f07064-1178`（export:13908-13952,14510-14575）· `agy/1dcab603-2f7d`（export:13050-13082）· `magent/01a2b68d-a056`（export:5109-5125,5405-5420）

- **怎么出现**：① `wasmtime` 运行 `wasm32-wasip2` 测试默认不挂载宿主机目录，导致 `File::open` 读取离线 Unicode `.txt.gz` 语料失败，同时 `TextureUploadQueue` 在 `wasm32-unknown-unknown` 暴露 `-D dead-code`；② `.agents/skills` → `../skills` 相对软链在 Windows 未开 `core.symlinks` 时退化为文本存根文件；③ 宿主机系统 `python3`（`< 3.11`）缺少 `tomllib` 中断离线依赖审计脚本。
- **怎么修**：`wasm32` 测试分支改用 `include_bytes!` 内嵌语料并补齐 `#[cfg(any(not(target_arch = "wasm32"), test))]`；`skills_manifest_contract.rs` 同时兼容真实目录软链与 Windows 文本存根；离线 Python 脚本改用标准库逐行文本节区解析。
- **验证到哪一步**：`wasm32-unknown-unknown` / `wasm32-wasip2` Clippy 与 `unicode_{bidi,grapheme}_conformance` 全通，`skills_manifest_contract` 通过。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-13
