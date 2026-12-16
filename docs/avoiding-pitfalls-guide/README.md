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

## 覆盖范围与边界（截至 2026-12-15 增量批次）

本指南只考古 **ironside 仓库**的会话。`2026-12-15` 批次以 `2026-12-14` 的 `.agent-sessions/v2/coverage.json` 为基线执行 `search --json sessions scan --project <repo> --store agy=~/.gemini/antigravity --since <baseline>`（`incomplete: false`，`not_seen: 0`），扫描全量 57 个归属本仓库的会话：**44 个未变动（复用基线元数据）+ 13 个新增或变更**，官方脱敏导出更新至 `.agent-sessions/v2`（`redact --check` 零遗漏）：

| 来源              | 位置                                                   | 覆盖                                                                                                                                                                                                                                                                                                                             |
| ----------------- | ------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Claude Code       | `~/.claude/projects/-Users-cyrus-codes-hubs-ironside/` | 1 个会话（`b1ac3248`）2026-12-14 全读；2026-12-15 无新增                                                                                                                                                                                                                                                                         |
| DSH               | `~/.dsh/sessions/--Users-cyrus-codes-hubs-ironside--/` | 5 个：`f23ae609` 已全读；`32212c36`（含尾部收尾）及 3 个 subagent 为 2026-12-14 考古自审会话，已剔除                                                                                                                                                                                                                             |
| MAgent            | `~/.magent/sessions/%2F…%2Fhubs%2Fironside/`           | 共 50 个会话：早期 39 个未变动沿用 2026-12-14 摘要级覆盖；`01a26b10` 续写部分（Original line 1742–1781）与 2026-12-15 新增的 9 个业务/审查会话（`01a27785`、`01a27856`、`01a27888`、`01a278a7`、`01a278a9`、`01a2794a`、`01a27969-b1d4`、`01a27969-b1d5`、`01a279a8`）**全部连续通读至 EOF**；当前考古会话 `01a279ab` 按自审排除 |
| Antigravity (agy) | `~/.gemini/antigravity`（加 `--store`）                | 1 个会话（`ab4803f4`，269→310 步），2026-12-15 续写段（export:9100-10259）**全部通读至 EOF**                                                                                                                                                                                                                                     |

不属于本仓库的会话被明确排除：`~/.claude/projects/-Users-cyrus-codes-hubs-ironside/` 下的 `cf705644`、`fd700917` 记录的 `cwd` 是 `ferrum`，见 `VER-04`。Codex、Copilot、Cursor、Grok Build、Pi、Hermes、Cline 本机无数据；`doctor` 另探测到不支持自动解析的目录 `~/.catpaw`、`~/.catdesk`、`~/.gemini`（Gemini CLI），均未纳入自动覆盖。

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

| 主题                                                         | 独立记录 | 引用入口 | 覆盖                                                                                                                                                                                                                |
| ------------------------------------------------------------ | -------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [发布与 CI 门禁](./01-release-and-ci.md)                     | 6        | 0        | 这一类坑的共同点：**本地绿、main 绿、Release 绿是三件事**。发布链路上的失败很少来自代码本身——tag 指向旧提交、平台条件编译、runner 没有 GPU，每一条都能让一个"已经修好"的提交继续红。                                |
| [依赖升级与本机工具](./02-deps-and-toolchain.md)             | 8        | 0        | 这一类坑的共同点：**升级的破坏不在版本号，而在类型体系、平台 API 和本机残留缓存**。每一条都能让 `cargo check` 报出一个与真实原因相距很远的位置。                                                                    |
| [Agent 工作流](./03-agent-workflow.md)                       | 8        | 0        | 这一类坑的共同点：**它们不是代码错误，而是"做事方式"的错误**——漏掉收尾动作、把另一个会话的工作当成自己的判断依据、给 subagent 一个需要猜的任务。它们不报错，只留下错误的结论和脏的状态。                            |
| [验证与考古工具](./04-verification-and-archaeology.md)       | 7        | 0        | 这一类坑的共同点：**结论的质量取决于观测工具的边界**。覆盖率没测就结项、基准断言被编译器裁掉、导出文件缺了半边的消息——它们都不报错，只生产"看起来有证据"的结论。                                                    |
| [核心内核、协议契约与并发安全](./05-kernel-and-contracts.md) | 4        | 0        | 这一类坑的共同点：**Rust 编译和单元测试都过了，但跨边界的协议契约、并发顺序或安全不变量裂了一道口子**。Schema 元校验、跨线程 happens-before、权限检查顺序和状态机原子性，每一处都要靠专门的契约与负向测试才能拦住。 |
| [前端 Web、SSR 状态与资产管线](./06-frontend-web-ui.md)      | 4        | 0        | 这一类坑的共同点：**静态构建全绿，但一进真实浏览器、SSR 刷新、双 Dev 进程或浅色标签页就露馅**。持久化水合时序、Vite 文件监听、热区叠加与图标底色，每一条都需要针对真实运行环境逐项验证。                            |

**37 条独立记录，0 个去重引用入口，分为 6 个主题。**

## 全部记录

| ID                                                    | 坑点                                                                                                                  | 主题                         | 严重度 | 状态     |
| ----------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- | ---------------------------- | ------ | -------- |
| [AGENT-01](./03-agent-workflow.md#agent-01)           | 代码做完不等于工单收尾：Status 还停在 ready-for-agent                                                                 | Agent 工作流                 | 中     | 已修     |
| [AGENT-02](./03-agent-workflow.md#agent-02)           | worktree 收尾是三件事：迁回 main、删 worktree、删分支                                                                 | Agent 工作流                 | 中     | 已修     |
| [AGENT-03](./03-agent-workflow.md#agent-03)           | 两个会话共用同一工作区：后启动的 agent 把前者的提交当成"用户已修好"                                                   | Agent 工作流                 | 高     | 未修     |
| [AGENT-04](./03-agent-workflow.md#agent-04)           | 评审 subagent 猜文件路径，17 个会话都撞 does not exist                                                                | Agent 工作流                 | 中     | 部分修复 |
| [AGENT-05](./03-agent-workflow.md#agent-05)           | 给审查 subagent 设"严格 ≤ 400 字"硬上限，触发 29 轮抠字死循环并静默裁掉两条真实缺陷                                   | Agent 工作流                 | 高     | 未修     |
| [AGENT-06](./03-agent-workflow.md#agent-06)           | 跳过审查已报告的未修缺陷，却用脚本把 8 张工单全改 `done` 并宣称"问题均已修复"                                         | Agent 工作流                 | 高     | 未修     |
| [AGENT-07](./03-agent-workflow.md#agent-07)           | 读过 `package.json` 与仓库代码仍凭记忆造轮子和猜 API，引发连续用户打回与多轮编译失败                                  | Agent 工作流                 | 中     | 已修     |
| [AGENT-08](./03-agent-workflow.md#agent-08)           | 机械刷"静态设计门禁 0 FAIL"反而阉割用户明确要求的 3D 滚动动画与吸顶交互                                               | Agent 工作流                 | 高     | 部分修复 |
| [DATA-01](./05-kernel-and-contracts.md#data-01)       | `#[serde(tag = "kind")]` 与变体字段 `kind` 同名，Rust 零报错但导出非法 JSON Schema Draft 2020-12                      | 核心内核、协议契约与并发安全 | 高     | 已修     |
| [DATA-02](./05-kernel-and-contracts.md#data-02)       | `KernelHandle` 单写者线程先 `reply.complete()` 后通知订阅者，引发间歇性跨线程唤醒竞态                                 | 核心内核、协议契约与并发安全 | 高     | 已修     |
| [DATA-03](./05-kernel-and-contracts.md#data-03)       | 内核权限、审批与租约管线连环漏洞：Agent 可自批、省略 `target` 绕过 `EditLease`、顺序倒置制造侧信道                    | 核心内核、协议契约与并发安全 | 高     | 部分修复 |
| [DATA-04](./05-kernel-and-contracts.md#data-04)       | 反序列化绕过树校验、`SemanticKey` Schema 放行 `..`，`commit_action` 仍缺原子回滚且只读 Action 仍递增 `Revision`       | 核心内核、协议契约与并发安全 | 高     | 部分修复 |
| [DEPLOY-01](./01-release-and-ci.md#deploy-01)         | tag 停在旧提交，把修复推到 main 不会让失败的 Release 变绿                                                             | 发布与 CI 门禁               | 高     | 已修     |
| [DEPLOY-02](./01-release-and-ci.md#deploy-02)         | macOS 上 clippy 全绿是假绿：Linux-only 模块根本没参与编译                                                             | 发布与 CI 门禁               | 高     | 已修     |
| [DEPLOY-03](./01-release-and-ci.md#deploy-03)         | CI runner 没有 GPU：wgpu 找不到 adapter，装 lavapipe 才算真跑                                                         | 发布与 CI 门禁               | 高     | 已修     |
| [DEPLOY-04](./01-release-and-ci.md#deploy-04)         | 在 main 上 workflow_dispatch dry_run 不等于验证 tag 发布                                                              | 发布与 CI 门禁               | 中     | 已修     |
| [DEPLOY-05](./01-release-and-ci.md#deploy-05)         | 0.1.0 早已发布：`cargo publish --dry-run` 通过不代表版本可发                                                          | 发布与 CI 门禁               | 中     | 已修     |
| [DEPLOY-06](./01-release-and-ci.md#deploy-06)         | Release Verify 全绿，publish 仍会 403：CARGO_REGISTRY_TOKEN 缺 `publish-new` / `publish-update`                       | 发布与 CI 门禁               | 高     | 已修     |
| [TOOL-01](./02-deps-and-toolchain.md#tool-01)         | 一次"全升最新"把类型体系升级与平台 API 漂移混在一批                                                                   | 依赖升级与本机工具           | 高     | 已修     |
| [TOOL-02](./02-deps-and-toolchain.md#tool-02)         | Taffy 0.5 → 0.16.1 是类型体系破坏，改 import 过不了                                                                   | 依赖升级与本机工具           | 高     | 已修     |
| [TOOL-03](./02-deps-and-toolchain.md#tool-03)         | MSRV 1.85 会被 bench 里的新 std 方法打破                                                                              | 依赖升级与本机工具           | 中     | 已修     |
| [TOOL-04](./02-deps-and-toolchain.md#tool-04)         | 本机 cargo registry 里的旧包会伪装成"你的代码报错"                                                                    | 依赖升级与本机工具           | 中     | 已修     |
| [TOOL-05](./02-deps-and-toolchain.md#tool-05)         | 版本号散在 Cargo.toml 三处，手改必漏                                                                                  | 依赖升级与本机工具           | 中     | 已修     |
| [TOOL-06](./02-deps-and-toolchain.md#tool-06)         | macOS `zsh` 中 `for path in ...` 覆写 `$PATH`，`curl` 全部 `command not found` 却仍 `exit 0`                          | 依赖升级与本机工具           | 高     | 已修     |
| [TOOL-07](./02-deps-and-toolchain.md#tool-07)         | Rust 2024 `impl Trait` 默认捕获输入生命周期，`proptest` 宏把 `{` 与 `{var:?}` 展开成非法格式串                        | 依赖升级与本机工具           | 中     | 已修     |
| [TOOL-08](./02-deps-and-toolchain.md#tool-08)         | `apps/web` 的 `oxlint` 门禁实为空转：`package.json` 漏装依赖，且 `.oxlintrc.json` 引用不存在的本地 JS 插件            | 依赖升级与本机工具           | 高     | 未修     |
| [VER-01](./04-verification-and-archaeology.md#ver-01) | "全部完成"覆盖了未测项：覆盖率从未测、三端只有 macOS 跑过                                                             | 验证与考古工具               | 高     | 未修     |
| [VER-02](./04-verification-and-archaeology.md#ver-02) | 基准断言在 bench 下被裁，批均值被当成 P95                                                                             | 验证与考古工具               | 中     | 部分修复 |
| [VER-03](./04-verification-and-archaeology.md#ver-03) | 导出的 DSH 记录里几乎看不到 assistant 文本，不等于 agent 没解释                                                       | 验证与考古工具               | 中     | 未修     |
| [VER-04](./04-verification-and-archaeology.md#ver-04) | 会话归属看记录里的 cwd，不看目录名；MAgent / agy 要指对 store                                                         | 验证与考古工具               | 中     | 已修     |
| [VER-05](./04-verification-and-archaeology.md#ver-05) | 对 Vite Dev Server 跑性能审计产生 27 MiB 假红，`perf.mjs` 按位图比例误判矢量 SVG                                      | 验证与考古工具               | 中     | 已修     |
| [VER-06](./04-verification-and-archaeology.md#ver-06) | 无头浏览器验证的五类假结果：水合竞态、同步点击假阴性、滚动隐藏、`about:blank` 空 DOM 与过冲帧冒充终帧                 | 验证与考古工具               | 中     | 部分修复 |
| [VER-07](./04-verification-and-archaeology.md#ver-07) | 离线测试与特性合并的三处盲区：EOF 掩盖推送阻塞、Feature Unification 掩盖无特性回归、有限样本被当"形式化证明"          | 验证与考古工具               | 中     | 未修     |
| [WEB-01](./06-frontend-web-ui.md#web-01)              | Zustand `persist(skipHydration: true)` 在 `rehydrate()` 前调用 `setSystemDark()`，刷新瞬间用默认值覆盖 `localStorage` | 前端 Web、SSR 状态与资产管线 | 高     | 已修     |
| [WEB-02](./06-frontend-web-ui.md#web-02)              | Headless Chrome `--profile` 放在 Vite 监听目录内，扩展 HTML 写入触发无限整页重载与 400s+ 门禁挂死                     | 前端 Web、SSR 状态与资产管线 | 高     | 已修     |
| [WEB-03](./06-frontend-web-ui.md#web-03)              | Vite 8 `command-lock` 拦截双 dev 进程，单文件改目录致常驻 dev 进程 500，`i18next` v27 移除 `initImmediate`            | 前端 Web、SSR 状态与资产管线 | 中     | 已修     |
| [WEB-04](./06-frontend-web-ui.md#web-04)              | 分段控件全向 `inset` 致相邻热区重叠、375px 抽屉同行折行，透明白钢 `favicon.svg` 在浅色标签页隐身                      | 前端 Web、SSR 状态与资产管线 | 中     | 部分修复 |

## 统计

- 独立记录：**37**；去重引用入口：**0**
- 批次：`2026-12-14`, `2026-12-15`
- 严重度：中 18 · 高 19
- 状态：已修 23 · 未修 7 · 部分修复 7
- 带归档证据：37

<!-- END:auto-index -->

## 批次日志

| 批次         | 日期          | 范围                                                                                   | 新增                                                                                                                                  | 主要结论                                                                                                 |
| ------------ | ------------- | -------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `2026-12-14` | 2026-12-14    | ironside × Claude Code / DSH / MAgent / Antigravity                                    | 18 条独立记录，4 个主题                                                                                                               | 发布链路的红灯多数不在代码里；考古工具的导出与归属边界要先核                                             |
| `2026-12-14` | 2026-12-14 晚 | 更新版 CLI（支持 `magent` / `agy`）重扫导出；DSH 续写                                  | 新增 DEPLOY-06；改写 DEPLOY-01/04、VER-03/04 与覆盖说明                                                                               | `v0.3.1` Release 最终 success，publish 403 是 token scope；agy 要 `--store` 指对目录                     |
| `2026-12-15` | 2026-12-15    | 增量扫描 13 项变更/新增（排除 2 个自审后全读 11 个会话至 EOF：MAgent 10 + agy 1 续写） | 新增 18 条独立记录、新增 2 个主题（`05-kernel-and-contracts` / `06-frontend-web-ui`）；更新 `DEPLOY-02`/`TOOL-04`/`AGENT-03`/`VER-02` | 审查 400 字硬限静默裁掉两条高危/逻辑缺陷；内核 Schema/并发/权限与前端 SSR/Vite/oxlint 暴露多处未闭合风险 |

## 未闭合项

以下问题在会话结束时**没有收口**，读这份指南时不要假设它们已解决：

- **两处被 400 字上限静默截断的内核/插件缺陷仍在工作区代码中**：`crates/plugins/src/runtime.rs:70-78` 加载插件仍直接放行 `CapabilityEffect::RequireApproval`（见 `AGENT-05`、`DATA-03`）；`crates/kernel/src/kernel/dispatch.rs:118-131` 对只读 `ActionRisk::Read` 仍无条件递增 `Revision` 与保存快照（见 `AGENT-05`、`DATA-04`）。
- **Spec 审查遗留与原子性缺口未修**：`crates/protocol/src/mcp/transport.rs:28-59` 同步阻塞读流致订阅推送延迟、`crates/kernel/src/observe.rs:58` 未按地标收拢、旧 `todo-list`/`todo-list-gpu` 未迁移且 `todo-agent.rs` 四模式互斥（见 `AGENT-06`、`VER-07`）；`commit_action` 先 `execute` 后 `project_semantic_tree` 失败缺少原子回滚，`McpServerAdapter::action_cache` 永久缓存无失效机制（见 `DATA-04`）；`KernelHandle` 订阅回调重入 `wait()` 无死锁防护（见 `DATA-02`）。
- **`apps/web` 工具链与产物残留**：`apps/web/package.json` 缺 `oxlint`/`oxfmt` 依赖且 `.oxlintrc.json:17` 引用缺失本地插件（见 `TOOL-08`）；`.agents/rules/web-architecture.md` 残留跨仓路径且缺 `.claude/rules/` 软链；末轮 3D+GSAP 重构后未重跑 `perf.mjs` / 降级测试，`public/share.jpg` 实为 PNG 字节流（见 `VER-05`、`VER-06`）；官网 `--primary` 与 `--brand-rust` 双橙红未统一、`src/pages/home/bakends/` 拼写错误未更名（见 `WEB-04`）。
- **覆盖率、实机宿主与早期会话深度**：`ADR-008` 的 ">80%" 从未用工具实测（见 `VER-01`）；Windows / Linux 终端、`todo-agent` 真实 TTY / Winit 唤醒 / Unix Socket IPC 与 `ironside-kernel --no-default-features` 均缺实测（见 `VER-01`、`VER-07`）；`linux.rs` / `windows.rs` 的 placeholder 功能仍缺（见 `DEPLOY-02`）；早期 `2026-12-14` 的 39 个未变动 MAgent 历史会话仍停留在摘要级审阅（`2026-12-15` 新增及续写的 11 个业务/审查会话已全部连续通读至 EOF）。
- **`v0.3.1` 的 Release 已 success，但只到"能发布"为止**：`v0.3.1` 的 publish 先 403 后重跑成功（见 `DEPLOY-06`）；更早失败的 `v0.3.0` tag 没有被改指，也无需重跑；另依赖链持续报告 `block v0.1.6` 未来不兼容告警。
