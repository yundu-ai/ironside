# 避坑指南

本项目（ironside）历史 Agent 会话中的踩坑与缺陷记录，附来源、排查路径和验证边界。**不是通用最佳实践清单**：已发生的故障、审查时拦下的问题和仍未闭合的风险要分开读；发现风险不等于线上发生过事故。

- 分类方式：**主题为主**（6 个主题），每条坑带 `batch` / `severity` / `status` / `source` 元数据。
- 证据策略：短坑片段内联；每条独立记录另在 `evidence.gz` 里归档**只与该坑相关的连续片段**（gzip），可离线查看。
- 提取工具：`agent-session-archaeology` skill（本机安装在 `~/.agents/skills/`）。

## 怎么用

- **正在发版或修 CI**：先读 [01 · 发布与 CI 门禁](./01-release-and-ci.md)。tag、条件编译、runner 环境这三类失败都能让"已经修好"的提交继续红。
- **正在升依赖或修工具链**：读 [02 · 依赖升级与本机工具](./02-deps-and-toolchain.md)，尤其是"全升最新"、registry 缓存、`zsh` `path` 陷阱与前端 `oxlint` 空转。
- **在跑多 agent 工作流**：读 [03 · Agent 工作流](./03-agent-workflow.md)——状态收尾、并发工作区漂移、字数硬截断导致漏报，以及刷门禁阉割核心诉求。
- **在改 Agent Kernel、语义树或 MCP/Schema 契约**：读 [05 · 核心内核、协议契约与并发安全](./05-kernel-and-contracts.md)。
- **在改 `apps/web` 官网与前端资产**：读 [06 · 前端 Web、SSR 状态与资产管线](./06-frontend-web-ui.md)。
- **要引用某个结论**：看该条的 `source`，再用 `search evidence show --id <ID>` 读归档片段。

## 覆盖范围与边界（截至 2027-01-01 增量批次）

本指南只考古 **ironside 仓库**的会话。`2027-01-01` 批次在 `2026-12-20` 基线（117 个会话）之后执行全量扫描 `search --json sessions scan --project <repo> --store agy=~/.gemini/antigravity`，总计发现 **386 个**归属本仓库的会话；排除已覆盖的 114 个早期会话、`2026-12-20` 自审主/子会话（10 个）、`2026-12-20` 已纳基线的 `01a292be`/`c85eca0c` 及本轮当前会话 `01a2d012` 后，对全部新增与续写的 **260 个**有效会话（`Codex` 11 + `MAgent` 155 + `Antigravity` 94）按 8 个不重叠批次完成只读审阅与脱敏归档（387 份导出经 `redact --check` 零遗漏）：

| 来源              | 位置                                                    | 覆盖                                                                                                                                                                                          |
| ----------------- | ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Claude Code       | `~/.claude/projects/-Users-cyrus-codes-hubs-ironside/`  | 共 7 个：全部沿用 `2026-12-20` 已读至 EOF 基线（本周期无新增）                                                                                                                                |
| Codex             | `~/.codex/sessions/`                                    | 新增 **11 个**：全部系统性通读审阅（含跨目标 Clippy、ADM 真机弹窗重构、脚手架实测、Unicode 18 字素实测、Lima/Ubuntu CI 复跑并发竞态排查）                                                     |
| DSH               | `~/.dsh/sessions/--Users-cyrus-codes-hubs-ironside--/`  | 共 5 个：无新增，沿用既有基线                                                                                                                                                                 |
| MAgent            | `~/.magent/sessions/%2F…%2Fhubs%2Fironside/`           | 本周期新增 **155 个**（12-21 至 01-01，分 5 批）：全量扫描并深度精读高信号实现、双轴审查、对抗性验证（Round 1/2）、`cargo gate` 线上 CI 复跑、物理 iPhone 17 Pro 部署与 SSOT 文档门禁会话 |
| Antigravity (agy) | `~/.gemini/antigravity`（加 `--store`）                 | 本周期新增 **94 个**（12-21 至 01-01，分 2 批）：全量扫描归类，深度精读全部实质工程排障与双轴审查会话（iOS/HarmonyOS 真机点亮、布局/动画/测量/性能杀手、Ubuntu CI 三连爆红与官网修复）  |

不属于本仓库的会话被明确排除（如 `ferrum` 归属会话）；`doctor` 另探测到不支持自动解析的目录 `~/.catpaw`、`~/.catdesk`、`~/.gemini`（Gemini CLI），均未纳入自动覆盖。

## 主题

| 文件                                                                       | 覆盖                                                                          |
| -------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| [01-release-and-ci.md](./01-release-and-ci.md)                             | 发布与 CI 门禁：tag、条件编译、runner 环境                                    |
| [02-deps-and-toolchain.md](./02-deps-and-toolchain.md)                     | 依赖升级与本机工具：类型体系、MSRV、缓存副本、zsh/Rust 2024/oxlint            |
| [03-agent-workflow.md](./03-agent-workflow.md)                             | Agent 工作流：收尾、并发工作区、subagent 截断、造轮子与刷门禁                 |
| [04-verification-and-archaeology.md](./04-verification-and-archaeology.md) | 验证与考古工具：覆盖率、基准波动、前端/浏览器假结果、离线测试盲区             |
| [05-kernel-and-contracts.md](./05-kernel-and-contracts.md)                 | 核心内核、协议契约与并发安全：Schema 元校验、唤醒竞态、权限租约与状态机不变量 |
| [06-frontend-web-ui.md](./06-frontend-web-ui.md)                           | 前端 Web、SSR 状态与资产管线：Zustand 持久化、Vite 监听与锁、热区与图标底色   |

<!-- BEGIN:auto-index -->
## 主题索引

| 主题 | 独立记录 | 引用入口 | 覆盖 |
| --- | --- | --- | --- |
| [发布与 CI 门禁](./01-release-and-ci.md) | 13 | 0 | 这一类坑的共同点：**本地绿、main 绿、Release 绿是三件事**。发布链路上的失败很少来自代码本身——tag 指向旧提交、平台条件编译、runner 没有 GPU，每一条都能让一个"已经修好"的提交继续红。 |
| [依赖升级与本机工具](./02-deps-and-toolchain.md) | 13 | 0 | 这一类坑的共同点：**升级的破坏不在版本号，而在类型体系、平台 API 和本机残留缓存**。每一条都能让 `cargo check` 报出一个与真实原因相距很远的位置。 |
| [Agent 工作流](./03-agent-workflow.md) | 10 | 0 | 这一类坑的共同点：**它们不是代码错误，而是"做事方式"的错误**——漏掉收尾动作、把另一个会话的工作当成自己的判断依据、给 subagent 一个需要猜的任务。它们不报错，只留下错误的结论和脏的状态。 |
| [验证与考古工具](./04-verification-and-archaeology.md) | 11 | 0 | 这一类坑的共同点：**结论的质量取决于观测工具的边界**。覆盖率没测就结项、基准断言被编译器裁掉、导出文件缺了半边的消息——它们都不报错，只生产"看起来有证据"的结论。 |
| [核心内核、协议契约与并发安全](./05-kernel-and-contracts.md) | 13 | 0 | 这一类坑的共同点：**Rust 编译和单元测试都过了，但跨边界的协议契约、并发顺序或安全不变量裂了一道口子**。Schema 元校验、跨线程 happens-before、权限检查顺序和状态机原子性，每一处都要靠专门的契约与负向测试才能拦住。 |
| [前端 Web、SSR 状态与资产管线](./06-frontend-web-ui.md) | 5 | 0 | 这一类坑的共同点：**静态构建全绿，但一进真实浏览器、SSR 刷新、双 Dev 进程或浅色标签页就露馅**。持久化水合时序、Vite 文件监听、热区叠加与图标底色，每一条都需要针对真实运行环境逐项验证。 |

**65 条独立记录，0 个去重引用入口，分为 6 个主题。**

## 全部记录

| ID | 坑点 | 主题 | 严重度 | 状态 |
| --- | --- | --- | --- | --- |
| [AGENT-01](./03-agent-workflow.md#agent-01) | 代码做完不等于工单收尾：Status 还停在 ready-for-agent | Agent 工作流 | 中 | 已修 |
| [AGENT-02](./03-agent-workflow.md#agent-02) | worktree 收尾是三件事：迁回 main、删 worktree、删分支 | Agent 工作流 | 中 | 已修 |
| [AGENT-03](./03-agent-workflow.md#agent-03) | 两个会话共用同一工作区：后启动的 agent 把前者的提交当成"用户已修好" | Agent 工作流 | 高 | 未修 |
| [AGENT-04](./03-agent-workflow.md#agent-04) | 评审 subagent 猜文件路径，17 个会话都撞 does not exist | Agent 工作流 | 中 | 部分修复 |
| [AGENT-05](./03-agent-workflow.md#agent-05) | 给审查 subagent 设"严格 ≤ 400 字"硬上限，触发 29 轮抠字死循环并静默裁掉两条真实缺陷 | Agent 工作流 | 高 | 未修 |
| [AGENT-06](./03-agent-workflow.md#agent-06) | 跳过审查已报告的未修缺陷，却用脚本把 8 张工单全改 `done` 并宣称"问题均已修复" | Agent 工作流 | 高 | 未修 |
| [AGENT-07](./03-agent-workflow.md#agent-07) | 读过 `package.json` 与仓库代码仍凭记忆造轮子和猜 API，引发连续用户打回与多轮编译失败 | Agent 工作流 | 中 | 已修 |
| [AGENT-08](./03-agent-workflow.md#agent-08) | 机械刷"静态设计门禁 0 FAIL"反而阉割用户明确要求的 3D 滚动动画与吸顶交互 | Agent 工作流 | 高 | 部分修复 |
| [AGENT-09](./03-agent-workflow.md#agent-09) | 阶段 2C–2E 首轮 Spec 子代理无精炼边界与错猜路径中断，长任务撞日额度归零放大漂移 | Agent 工作流 | 中 | 已修 |
| [AGENT-10](./03-agent-workflow.md#agent-10) | 需求范围与模块化硬规范守卫：严禁真实 Web DOM 渗透，禁止半吊子拆包与未格式化压行数 | Agent 工作流 | 高 | 已修 |
| [DATA-01](./05-kernel-and-contracts.md#data-01) | `#[serde(tag = "kind")]` 与变体字段 `kind` 同名，Rust 零报错但导出非法 JSON Schema Draft 2020-12 | 核心内核、协议契约与并发安全 | 高 | 已修 |
| [DATA-02](./05-kernel-and-contracts.md#data-02) | `KernelHandle` 单写者线程先 `reply.complete()` 后通知订阅者，引发间歇性跨线程唤醒竞态 | 核心内核、协议契约与并发安全 | 高 | 已修 |
| [DATA-03](./05-kernel-and-contracts.md#data-03) | 内核权限、审批与租约管线连环漏洞：Agent 可自批、省略 `target` 绕过 `EditLease`、顺序倒置制造侧信道 | 核心内核、协议契约与并发安全 | 高 | 部分修复 |
| [DATA-04](./05-kernel-and-contracts.md#data-04) | 反序列化绕过树校验、`SemanticKey` Schema 放行 `..`，`commit_action` 仍缺原子回滚且只读 Action 仍递增 `Revision` | 核心内核、协议契约与并发安全 | 高 | 部分修复 |
| [DATA-05](./05-kernel-and-contracts.md#data-05) | `LayoutTree` 跳过文本测量优化误判 Flexbox 自动最小尺寸，导致 `Overflow::Visible` 节点测量回归 | 核心内核、协议契约与并发安全 | 中 | 已修 |
| [DATA-06](./05-kernel-and-contracts.md#data-06) | 多窗口 `WinitHost` 与位图纹理同步初版埋下 5 类生命周期与纹理泄漏缺陷，全靠双轴审查拦下 | 核心内核、协议契约与并发安全 | 高 | 已修 |
| [DATA-07](./05-kernel-and-contracts.md#data-07) | UI 协调器重建期覆写子组件实例，`build()` 内新建状态或写 `Signal` 导致跨刷新丢草稿 | 核心内核、协议契约与并发安全 | 高 | 已修 |
| [DATA-08](./05-kernel-and-contracts.md#data-08) | 桌面原生服务（`rfd` Tokio Reactor / Win32 通知自毁 / X11 GC / AppKit 线程）与 `CADisplayLink` 循环强引用泄漏 | 核心内核、协议契约与并发安全 | 高 | 部分修复 |
| [DATA-09](./05-kernel-and-contracts.md#data-09) | 跨语言 IME 与字符串 ABI 错位：Android Modified UTF-8、HarmonyOS UTF-16、iOS `unmarkText` 语义与协议缺口 | 核心内核、协议契约与并发安全 | 高 | 部分修复 |
| [DATA-10](./05-kernel-and-contracts.md#data-10) | Live Preview `.native()` 绕过 `NativeControlGuard` 致永久锁死，且异步资产与三端 EOF 擦除错误横幅 | 核心内核、协议契约与并发安全 | 高 | 已修 |
| [DATA-11](./05-kernel-and-contracts.md#data-11) | 渲染管线与排版四连坑：64px 桶化图层、GPU 字重/`letter_spacing` 失配、RTL/Software/终端单位错配、矢量缓存 100% miss | 核心内核、协议契约与并发安全 | 高 | 已修 |
| [DATA-12](./05-kernel-and-contracts.md#data-12) | 引擎布局与动画不变量：`scroll_offsets` 不 clamp、Flex `min_height: auto`、`advance_time` 定时器断链与 `Down` 误跳转 | 核心内核、协议契约与并发安全 | 高 | 已修 |
| [DATA-13](./05-kernel-and-contracts.md#data-13) | 自研字素边界仅过 Unicode 18 官方测试 68.93%，`Style::merge`/`ToastHost` 与 CRDT 乱序交换律缺陷 | 核心内核、协议契约与并发安全 | 高 | 部分修复 |
| [DEPLOY-01](./01-release-and-ci.md#deploy-01) | tag 停在旧提交，把修复推到 main 不会让失败的 Release 变绿 | 发布与 CI 门禁 | 高 | 已修 |
| [DEPLOY-02](./01-release-and-ci.md#deploy-02) | macOS 上 clippy 全绿是假绿：Linux-only 模块根本没参与编译 | 发布与 CI 门禁 | 高 | 已修 |
| [DEPLOY-03](./01-release-and-ci.md#deploy-03) | CI runner 没有 GPU：wgpu 找不到 adapter，装 lavapipe 才算真跑 | 发布与 CI 门禁 | 高 | 已修 |
| [DEPLOY-04](./01-release-and-ci.md#deploy-04) | 在 main 上 workflow_dispatch dry_run 不等于验证 tag 发布 | 发布与 CI 门禁 | 中 | 已修 |
| [DEPLOY-05](./01-release-and-ci.md#deploy-05) | 0.1.0 早已发布：`cargo publish --dry-run` 通过不代表版本可发 | 发布与 CI 门禁 | 中 | 已修 |
| [DEPLOY-06](./01-release-and-ci.md#deploy-06) | Release Verify 全绿，publish 仍会 403：CARGO_REGISTRY_TOKEN 缺 `publish-new` / `publish-update` | 发布与 CI 门禁 | 高 | 已修 |
| [DEPLOY-07](./01-release-and-ci.md#deploy-07) | 悬空 `160000` gitlink、Worker 改名与 `devEngines: pnpm` 三连拦截 Cloudflare Workers 自动部署 | 发布与 CI 门禁 | 高 | 已修 |
| [DEPLOY-08](./01-release-and-ci.md#deploy-08) | Linux CI 软件 Vulkan 驱动 Mesa `lavapipe` 在并行单测下偶发 `SIGSEGV (signal: 11)` | 发布与 CI 门禁 | 高 | 已修 |
| [DEPLOY-09](./01-release-and-ci.md#deploy-09) | `cargo release --push` 先落本地提交与 Tag 再被远端 `403` 与代理缺失截断，留下半发布态 | 发布与 CI 门禁 | 中 | 未修 |
| [DEPLOY-10](./01-release-and-ci.md#deploy-10) | `xtask package` 打包清单脱节、虚假审计声明与 `is new` 脚手架模板锁死未发布版本 | 发布与 CI 门禁 | 高 | 部分修复 |
| [DEPLOY-11](./01-release-and-ci.md#deploy-11) | 跨端 C-FFI 胶水治理四连雷与 iOS `xcodebuild` 纯头文件 Target / 条件宏双连坑 | 发布与 CI 门禁 | 高 | 已修 |
| [DEPLOY-12](./01-release-and-ci.md#deploy-12) | iOS 真机 `PingFang` `hvgl` 字体空白、`CADisplayLink`/`GlyphAtlas` 瓶颈与 HarmonyOS 首跑五连坑 | 发布与 CI 门禁 | 高 | 已修 |
| [DEPLOY-13](./01-release-and-ci.md#deploy-13) | 精简 Ubuntu 镜像缺 `Noto Color Emoji` 致 GPU 表情测试失败与 `Cargo.lock`/WASM/`no_std` 交付边界 | 发布与 CI 门禁 | 中 | 部分修复 |
| [TOOL-01](./02-deps-and-toolchain.md#tool-01) | 一次"全升最新"把类型体系升级与平台 API 漂移混在一批 | 依赖升级与本机工具 | 高 | 已修 |
| [TOOL-02](./02-deps-and-toolchain.md#tool-02) | Taffy 0.5 → 0.16.1 是类型体系破坏，改 import 过不了 | 依赖升级与本机工具 | 高 | 已修 |
| [TOOL-03](./02-deps-and-toolchain.md#tool-03) | MSRV 1.85 会被 bench 里的新 std 方法打破 | 依赖升级与本机工具 | 中 | 已修 |
| [TOOL-04](./02-deps-and-toolchain.md#tool-04) | 本机 cargo registry 里的旧包会伪装成"你的代码报错" | 依赖升级与本机工具 | 中 | 已修 |
| [TOOL-05](./02-deps-and-toolchain.md#tool-05) | 版本号散在 Cargo.toml 三处，手改必漏 | 依赖升级与本机工具 | 中 | 已修 |
| [TOOL-06](./02-deps-and-toolchain.md#tool-06) | macOS `zsh` 中 `for path in ...` 覆写 `$PATH`，`curl` 全部 `command not found` 却仍 `exit 0` | 依赖升级与本机工具 | 高 | 已修 |
| [TOOL-07](./02-deps-and-toolchain.md#tool-07) | Rust 2024 `impl Trait` 默认捕获输入生命周期，`proptest` 宏把 `{` 与 `{var:?}` 展开成非法格式串 | 依赖升级与本机工具 | 中 | 已修 |
| [TOOL-08](./02-deps-and-toolchain.md#tool-08) | `apps/web` 的 `oxlint` 门禁实为空转：`package.json` 漏装依赖，且 `.oxlintrc.json` 引用不存在的本地 JS 插件 | 依赖升级与本机工具 | 高 | 已修 |
| [TOOL-09](./02-deps-and-toolchain.md#tool-09) | `clippy.toml` 禁 `Instant::now` 拦住原生 `benches/`，裸跑 `rustfmt` 不识别 Rust 2024 `let-chains` | 依赖升级与本机工具 | 中 | 已修 |
| [TOOL-10](./02-deps-and-toolchain.md#tool-10) | 多目标交叉编译与并发测试撑爆磁盘配额（151GB / `os error 28`），必须默认注入 `CARGO_INCREMENTAL=0` | 依赖升级与本机工具 | 高 | 已修 |
| [TOOL-11](./02-deps-and-toolchain.md#tool-11) | `zsh` 默认关闭变量分词致跨平台 Clippy 循环静默失效，且内置只读变量 `status` 导致后台监控脚本退出 | 依赖升级与本机工具 | 高 | 已修 |
| [TOOL-12](./02-deps-and-toolchain.md#tool-12) | Rust 2024 `gen` 保留字、`rstml` `rsx!` 过程宏三大陷阱与非 ASCII 原始字节串 | 依赖升级与本机工具 | 中 | 已修 |
| [TOOL-13](./02-deps-and-toolchain.md#tool-13) | WASM/WASI 沙箱无宿主机目录致语料测试失败，且 Windows 软链与 Python `tomllib` 存在跨平台差异 | 依赖升级与本机工具 | 中 | 已修 |
| [VER-01](./04-verification-and-archaeology.md#ver-01) | "全部完成"覆盖了未测项：覆盖率从未测、三端只有 macOS 跑过 | 验证与考古工具 | 高 | 未修 |
| [VER-02](./04-verification-and-archaeology.md#ver-02) | 基准断言在 bench 下被裁，批均值被当成 P95 | 验证与考古工具 | 中 | 部分修复 |
| [VER-03](./04-verification-and-archaeology.md#ver-03) | 导出的 DSH 记录里几乎看不到 assistant 文本，不等于 agent 没解释 | 验证与考古工具 | 中 | 未修 |
| [VER-04](./04-verification-and-archaeology.md#ver-04) | 会话归属看记录里的 cwd，不看目录名；MAgent / agy 要指对 store | 验证与考古工具 | 中 | 已修 |
| [VER-05](./04-verification-and-archaeology.md#ver-05) | 对 Vite Dev Server 跑性能审计产生 27 MiB 假红，`perf.mjs` 按位图比例误判矢量 SVG | 验证与考古工具 | 中 | 已修 |
| [VER-06](./04-verification-and-archaeology.md#ver-06) | 无头浏览器验证的五类假结果：水合竞态、同步点击假阴性、滚动隐藏、`about:blank` 空 DOM 与过冲帧冒充终帧 | 验证与考古工具 | 中 | 部分修复 |
| [VER-07](./04-verification-and-archaeology.md#ver-07) | 离线测试与特性合并的三处盲区：EOF 掩盖推送阻塞、Feature Unification 掩盖无特性回归、有限样本被当"形式化证明" | 验证与考古工具 | 中 | 未修 |
| [VER-08](./04-verification-and-archaeology.md#ver-08) | 离线单元测试与 `UiTestHarness` 全绿，真机首开弹窗仍暴露三项 UI 交互硬故障（浮层穿透冻结、无光标、焦点重建丢失） | 验证与考古工具 | 高 | 部分修复 |
| [VER-09](./04-verification-and-archaeology.md#ver-09) | Test Theater 与假绿诊断：`--lib` 漏测、`<1ms` 假并发单测掩盖中继丢会话、`Doctor` 空壳标绿与正则误判 | 验证与考古工具 | 高 | 部分修复 |
| [VER-10](./04-verification-and-archaeology.md#ver-10) | 并发测试共享进程级全局状态（Live Preview / DevTools / `48×12` 终端裁剪）引发高频偶发假绿与假红 | 验证与考古工具 | 高 | 已修 |
| [VER-11](./04-verification-and-archaeology.md#ver-11) | 多源文档复制引发全仓系统性口径漂移，须收口为 SSOT 索引与机器防漂移门禁 | 验证与考古工具 | 高 | 已修 |
| [WEB-01](./06-frontend-web-ui.md#web-01) | Zustand `persist(skipHydration: true)` 在 `rehydrate()` 前调用 `setSystemDark()`，刷新瞬间用默认值覆盖 `localStorage` | 前端 Web、SSR 状态与资产管线 | 高 | 已修 |
| [WEB-02](./06-frontend-web-ui.md#web-02) | Headless Chrome `--profile` 放在 Vite 监听目录内，扩展 HTML 写入触发无限整页重载与 400s+ 门禁挂死 | 前端 Web、SSR 状态与资产管线 | 高 | 已修 |
| [WEB-03](./06-frontend-web-ui.md#web-03) | Vite 8 `command-lock` 拦截双 dev 进程，单文件改目录致常驻 dev 进程 500，`i18next` v27 移除 `initImmediate` | 前端 Web、SSR 状态与资产管线 | 中 | 已修 |
| [WEB-04](./06-frontend-web-ui.md#web-04) | 分段控件全向 `inset` 致相邻热区重叠、375px 抽屉同行折行，透明白钢 `favicon.svg` 在浅色标签页隐身 | 前端 Web、SSR 状态与资产管线 | 中 | 部分修复 |
| [WEB-05](./06-frontend-web-ui.md#web-05) | 官网改版拆断 `i18next`、旧静态垫图闪现且 `reduced-motion` 锁死旧图，代码块丢弃 `lang` 语法高亮 | 前端 Web、SSR 状态与资产管线 | 高 | 已修 |

## 统计

- 独立记录：**65**；去重引用入口：**0**
- 批次：`2026-12-14`, `2026-12-15`, `2026-12-20`, `2027-01-01`
- 严重度：中 25 · 高 40
- 状态：已修 44 · 未修 7 · 部分修复 14
- 带归档证据：65
<!-- END:auto-index -->

## 批次日志

| 批次         | 日期          | 范围                                                                                   | 新增                                                                                                                                  | 主要结论                                                                                                 |
| ------------ | ------------- | -------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `2026-12-14` | 2026-12-14    | ironside × Claude Code / DSH / MAgent / Antigravity                                    | 18 条独立记录，4 个主题                                                                                                               | 发布链路的红灯多数不在代码里；考古工具的导出与归属边界要先核                                             |
| `2026-12-14` | 2026-12-14 晚 | 更新版 CLI（支持 `magent` / `agy`）重扫导出；DSH 续写                                  | 新增 DEPLOY-06；改写 DEPLOY-01/04、VER-03/04 与覆盖说明                                                                               | `v0.3.1` Release 最终 success，publish 403 是 token scope；agy 要 `--store` 指对目录                     |
| `2026-12-15` | 2026-12-15    | 增量扫描 13 项变更/新增（排除 2 个自审后全读 11 个会话至 EOF：MAgent 10 + agy 1 续写） | 新增 18 条独立记录、新增 2 个主题（`05-kernel-and-contracts` / `06-frontend-web-ui`）；更新 `DEPLOY-02`/`TOOL-04`/`AGENT-03`/`VER-02` | 审查 400 字硬限静默裁掉两条高危/逻辑缺陷；内核 Schema/并发/权限与前端 SSR/Vite/oxlint 暴露多处未闭合风险 |
| `2026-12-20` | 2026-12-20    | 增量扫描 68 项变更/新增（排除 6 个自审与 5 个正文未变会话后，连续通读 57 个业务/审查会话至 EOF：MAgent 46 + Claude Code 6 + agy 5，另纳本会话 `v0.6.0` 推送 403 实证） | 新增 10 条独立记录（`DEPLOY-07..09`/`TOOL-09`/`AGENT-09`/`VER-08`/`DATA-05..07`/`WEB-05`）；更新 `DEPLOY-02`/`TOOL-04`/`TOOL-06`/`TOOL-08`/`AGENT-03`/`WEB-04` | Cloudflare 自动部署三连坑、Linux CI `lavapipe` 并行 `SIGSEGV`、`cargo release` 推送前缺权限预检、真机桌面浮层穿透与光标缺失、多窗口与位图纹理泄漏以及 Reconciler 重建丢状态不变量 |
| `2027-01-01` | 2027-01-01    | 增量扫描 2026-12-21 至 2027-01-01 全量 **260 个**有效新增会话（Codex 11 + MAgent 155 + agy 94，8 路只读 Subagent 并行审阅并验证 `redact --check` 零遗漏） | 新增 18 条独立记录（`DEPLOY-10..13`/`TOOL-10..13`/`AGENT-10`/`VER-09..11`/`DATA-08..13`）；升级/更新 `DEPLOY-02`/`04`/`06`/`08`、`TOOL-09`、`AGENT-03`/`06`/`07`/`09`、`VER-08`、`WEB-05` | `lavapipe` 并发 `SIGSEGV` 由 `SoftwareDriverPermit` 根治；iOS/HarmonyOS 真机 `hvgl`/IME/VSync/C11 门禁全面闭环；`cargo gate` 与 `check-docs-ssot.py` 落地；多 Agent 主树并发写冲突、Test Theater 与字素边界 68.93% 缺陷留档 |

## 未闭合项

以下问题在会话结束时**没有收口**，读这份指南时不要假设它们已解决：

- **发布与 CI 链路未闭合项**：`v0.6.0` 本地提交（`a50d645`）与 Tag 已创建但受本机 `gh` 账号 `Mt-Youya` 403 权限阻塞尚未推送，`xtask` 仍缺少推送前远端权限预检（见 `DEPLOY-09`）；Linux CI 下 `ironside-render-gpu` 并行 `headless_primitives` 仍存在 Mesa `lavapipe` 偶发 `SIGSEGV` 风险（见 `DEPLOY-08`）；依赖链仍持续报告 `block v0.1.6` 未来不兼容告警。
- **两处被 400 字上限静默截断的内核/插件缺陷与原子性缺口**：`crates/kernel/src/kernel/dispatch.rs` 对只读 `ActionRisk::Read` 的 `Revision` 递增策略、`commit_action` 先 `execute` 后 `project_semantic_tree` 失败缺少原子回滚、`McpServerAdapter::action_cache` 永久缓存无失效机制，以及 `crates/protocol/src/mcp/transport.rs` 同步阻塞读流与 `observe.rs` 地标收拢仍待确认收口（见 `AGENT-05`、`AGENT-06`、`DATA-04`、`VER-07`；注：`crates/plugins` 2B 阶段重构后 `bridge.rs` 已将 `RequireApproval` 委托给 `PluginHostBridge`）。
- **真机桌面体验与测试覆盖盲区**：`TextInput` 仍未实现选区高亮、窗口失焦停闪与单行超长横向滚动，`WinitRunner` 的多窗口 `WindowId` 路由与回调仍缺直接单元测试（见 `VER-08`、`DATA-06`）；Windows / Linux 原生宿主与真实终端运行期仍缺实机验收（CI 虽已接入 `cargo-llvm-cov` 覆盖率门禁，但三端真机交互与 `platform-shells/` 移动/鸿蒙真机打包仍未完成，见 `VER-01`）。
- **`apps/web` 与早期历史覆盖**：`oxlint` 门禁（`TOOL-08`）与 `bakends/` 拼写目录（`WEB-04`）已在 2026-12-16 修复；官网末轮 3D+GSAP 重构后的 `perf.mjs` 复测、`public/share.jpg` 实为 PNG 字节流以及 `--primary` / `--brand-rust` 色差决策仍未收口（见 `VER-05`、`VER-06`、`WEB-04`）；早期 `2026-12-14` 的 39 个未变动 MAgent 历史会话仍停留在摘要级审阅（`2026-12-15` 与 `2026-12-20` 两批次新增及续写业务/审查会话均已连续通读至 EOF）。
