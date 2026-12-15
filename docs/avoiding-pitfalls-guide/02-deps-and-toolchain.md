# 02 · 依赖升级与本机工具

> 这一类坑的共同点：**升级的破坏不在版本号，而在类型体系、平台 API 和本机残留缓存**。每一条都能让 `cargo check` 报出一个与真实原因相距很远的位置。

`topic` deps-toolchain · `pitfalls` 8 · `batch` 2026-12-15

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

`batch` 2026-12-14 · `severity` 中 · `status` 已修 · `source` `antigravity/ab4803f4` step 090、109 · `magent/01a278a7`（export:14114-14138,14178-14210,14250-14275；Original line 636–644）

- **怎么出现**：用户贴回来的终端报错是 `error[E0308]: mismatched types --> ~/.cargo/registry/src/-8ebad6d05e147368/ironside-layout-0.3.0/src/taffy_map.rs:35:20`，看起来像工作区源码坏了。但工作区里 `taffy_map.rs` 的对应行并不是这个内容。
- **根因**：`cargo publish --dry-run` 会把待发布 crate 打成包、解压到本地虚拟 registry 的缓存目录再编译。这个 `-8ebad6d05e147368/ironside-layout-0.3.0` 是 14:34 一次 dry-run 留下的旧快照，不是当前代码。
- **怎么定位与修**：先看报错路径是不是在仓库里——不在，就是打包副本；`rm -rf` 这个解压目录后重跑 `cargo release 0.3.0 --dry-run`，`exit 0`。
- **2026-12-15 升级复发（连 `rm -rf target/package` 也清不掉）**：在 `magent/01a278a7` 中，工作区版本号保持 `0.3.1` 不变，先跑过一次 `cargo publish --workspace --dry-run --locked --allow-dirty`；审查修复阶段给 `ironside-core` 新增 `CapabilityPolicy::may_invoke_action` 后再跑同一条命令，`ironside-kernel` 校验直接报 `error[E0599]: no method named \`may_invoke_action\` found for struct \`CapabilityPolicy\``，甚至先 `rm -rf target/package` 再重跑也报同样的错——Cargo 按默认 `<target-dir>/package/tmp-registry` 路径与 `(name, version)` 键控缓存，跳过了重新解包 `ironside-core v0.3.1`。改传 `--target-dir /tmp/ironside-publish-verify` 更换临时注册表路径后，日志重新出现 `Unpacking ironside-core v0.3.1` 并全部 8 个可发布 crate 验证通过。
- **可复用结论**：报错路径落在 `~/.cargo/registry/src/<hash>/` 或同版本号重跑 `publish --dry-run` 报“刚加的方法找不到”时，直接怀疑本地缓存副本；验证打包时使用全新的 `--target-dir`（并在正式发版前递增版本号）。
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

`batch` 2026-12-15 · `severity` 高 · `status` 已修 · `source` `magent/01a27888`（export:9282-9310；Original line 401–402）

- **怎么出现**：接入品牌图标后，agent 在 macOS `/bin/zsh` 下运行 `for path in /favicon.svg /favicon.ico ...; do code=$(curl ...); echo "${path} -> ${code}"; done` 校验 8 个静态资源。循环每轮都输出 `(eval):9: command not found: curl`，所有资源的状态码均为空，命令最终退出码却为 `0`。
- **怎么定位**：`zsh` 里小写 `path` 是与环境变量 `$PATH` 双向绑定的特殊数组变量（tied parameter）。循环把 `path` 依次赋成 `/favicon.svg` 等 URL 路径，直接覆写了可执行文件搜索路径 `$PATH`，导致循环体内找不到 `curl`；同时脚本未设 `set -euo pipefail`，命令替换失败被吞掉。
- **方案与取舍**：在 zsh 脚本里改用 `url_path` 等非保留变量名，或改用脚本语言的原生 HTTP 客户端检查状态码与响应字节数。该会话选择在 Node 验证脚本 `/tmp/ironside-e2e-verify.mjs` 中用 `fetch()` 校验。
- **怎么修与验证到哪一步**：改用 Node `fetch()` 后，8 个静态图标与 `site.webmanifest` 均实测返回 HTTP `200` 且内容非空。
- **预防**：在 macOS `/bin/zsh` 下禁止使用 `path`、`fpath`、`manpath`、`cdpath` 作为循环或局部变量名，校验脚本统一开启 `set -euo pipefail`。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-06

---

<a id="tool-07"></a>

### TOOL-07 · Rust 2024 `impl Trait` 默认捕获输入生命周期，`proptest` 宏把 `{` 与 `{var:?}` 展开成非法格式串

`batch` 2026-12-15 · `severity` 中 · `status` 已修 · `source` `magent/01a2794a`（export:15041-15075,15206-15225,23096-23140；Original line 218–246, 400–404）

- **怎么出现**：① 精简 `crates/engine/tests/widget_tree_sync_and_hit_test.rs` 时，agent 抽出辅助函数 `fn capture_changes(rt: &Runtime) -> (Rc<RefCell<Option<WidgetChanges>>>, impl Drop)`，编译立刻在全部 `rt.update()` / `rt.mount()` 处爆发 12 个 `error[E0502]: cannot borrow \`rt\` as mutable because it is also borrowed as immutable`。② 编写 5 个 `proptest` 属性测试文件时，连续 5 轮编译失败：`prop_assert!(matches!(..., ParentMismatch { .. }))` 和 `prop_assert!(validate_action_output(&desc, &json!({ "ok": true })).is_ok())` 报 `error: invalid format string: expected \`}\`, found \`.\` / \`\\"\``；`prop_assert_eq!(..., "hit_test mismatch at {p:?}")` 报 `error: there is no argument named \`p\``；`prop_assert_eq!(log.borrow().as_slice(), ...)` 报 `E0716`。
- **怎么定位**：`rustc` 直接点出两类语言与宏机制——Rust 2024 Edition 调整了返回位置 `impl Trait` 生命周期捕获规则，默认捕获入参 `rt: &Runtime` 直到 `_sub` 离开作用域；`proptest` 的 `prop_assert!` 会把 `stringify!(cond)` 喂给 `format_args!`，条件中的结构体花括号 `{` 会破坏格式串，且 `concat!` 展开后不支持 inline 变量捕获 `{p:?}`。
- **方案与取舍**：辅助函数可选 `impl Drop + use<>` 或直接返回具体类型 `ChangeSubscription`，选了更直观的具体类型；`proptest` 含 `{` 的断言改为先绑定 `let ok = ...; prop_assert!(ok, ...)`，格式消息改为位置参数 `"{:?}", p`。
- **怎么修与验证到哪一步**：全部修正后，5 个属性测试套件、`layout_engine`（17 用例）与 `widget_tree_sync_and_hit_test`（9 用例）全部编译运行通过。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-07

---

<a id="tool-08"></a>

### TOOL-08 · `apps/web` 的 `oxlint` 门禁实为空转：`package.json` 漏装依赖，且 `.oxlintrc.json` 引用不存在的本地 JS 插件

`batch` 2026-12-15 · `severity` 高 · `status` 未修 · `source` `magent/01a27785`（Original line 212, 486）· `magent/01a27856`（export:8038-8052,10918-10925）· `magent/01a27888`（export:8783-8808；Original line 382–387）

- **怎么出现**：`apps/web` 根目录同时放着 `.oxlintrc.json`、`.oxfmtrc.json` 和 `.agents/rules/web-architecture.md` 门禁规范，但在三场前端会话里 `oxlint` 一次都没有跑通。在 `01a27856` 中执行检查报 `oxlint not found` / `oxfmt not found`；在 `01a27888` 中运行 `pnpm exec oxlint` 直接 `exit 1`，报错 `Failed to load JS plugin: ./scripts/oxlint-plugin-arrow-to-function.mjs`。
- **怎么定位**：回溯两处配置发现双重断层：① `01a27785` 搭建脚手架时把 `oxlint` / `oxfmt` 留在 `pnpm-workspace.yaml` 的 `catalog:` 里，却漏写进 `apps/web/package.json` 的 `devDependencies` 与 `scripts`；② `.oxlintrc.json` 第 17 行硬编码 `"jsPlugins": ["./scripts/oxlint-plugin-arrow-to-function.mjs"]`，该脚本文件是从其他项目复制来的残留，在 `ironside` 仓库根本不存在（同期 `.agents/rules/web-architecture.md` 也残留了外部仓库的 `make gate-fe`、`apps/agents`、`@yundu/ui/base/select` 路径，`.claude/rules/` 下也缺 `web-architecture.md` 软链）。
- **方案与取舍**：应补齐 `apps/web/package.json` 中的 `oxlint`/`oxfmt` 依赖与脚本，移除或补齐 `.oxlintrc.json` 的本地 JS 插件，并清理规则文件里的跨仓残留；三场会话因不想擅改未提交的配置文件而全部跳过了 `oxlint`。
- **怎么修与验证到哪一步**：截至 2026-12-15 仍**未修复**；核查当前工作区 `apps/web/.oxlintrc.json:17` 依然写着缺失插件路径，所有 `apps/web` 变更均处于零 lint 门禁状态。
- 📎 excerpt: [evidence.gz](./evidence.gz) → TOOL-08
