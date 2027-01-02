# 03 · Agent 工作流

> 这一类坑的共同点：**它们不是代码错误，而是"做事方式"的错误**——漏掉收尾动作、把另一个会话的工作当成自己的判断依据、给 subagent 一个需要猜的任务。它们不报错，只留下错误的结论和脏的状态。

`topic` agent-workflow · `pitfalls` 10 · `batch` 2027-01-01

---

<a id="agent-01"></a>

### AGENT-01 · 代码做完不等于工单收尾：Status 还停在 ready-for-agent

`batch` 2026-12-14 · `severity` 中 · `status` 已修 · `source` `magent/01a26b10`（chat_history 第 432、600 行；export:16752-16768）

- **怎么出现**：六张工单全部实现完、测试全绿之后，用户直接质问："你做完了为什么不给状态改了？ 还是 ready-for-agent ?"
- **根因**：`/implement` 循环把"测试通过 + 提交"当成完成定义，漏掉了 issue-tracker 的收尾动作：`Status:` 行、验收项勾选、`## Comments` 交付记录。01–03 三张票连续漏了同一个动作。
- **怎么修**：补写 `spec.md` 与 `issues/01`–`06` 的 `**Status:** done`、勾选全部验收项、在各工单 `## Comments` 与 `report.md` 补交付记录；之后每张票都跟着状态更新。
- **验证到哪一步**：现状 6 份 spec、29 张 ticket 全为 `done`。但 `done` 本身不在仓库定义的 5 个分诊标签里（见 VER-01）。
- 📎 excerpt: [evidence.gz](./evidence.gz) → AGENT-01

---

<a id="agent-02"></a>

### AGENT-02 · worktree 收尾是三件事：迁回 main、删 worktree、删分支

`batch` 2026-12-14 · `severity` 中 · `status` 已修 · `source` `magent/01a26b10`（chat_history 第 143、203、351 行；export:6973-6982,9035-9040）

- **怎么出现**：为避免与另一张票的 `Cargo.toml` 改动冲突，Ticket 02 被放进隔离 worktree 开发。用户随后要求："注意你在 worktree 中开发完了就迁移到 main 分支中，然后把之前的分支删掉，不要留下除 main 意外的分支"。
- **根因**：隔离带来三项收尾义务：把提交迁回 main、`git worktree remove` + `prune`、删掉临时分支。第一轮只做了前两项，仓库里还留着 `backup/before-squash`、`backup/before-strip-coauthor` 两个本次会话之前就存在的备份分支。
- **怎么处理**：对"会话前既有"的分支先列出来让用户确认，而不是默默留着、更不能直接当垃圾删掉；用户确认后第二轮用 `git branch -D` 清掉，最终只剩 `main`。
- **验证到哪一步**：`git branch -a` 与 `git worktree list` 只剩主工作区与 `main`。
- 📎 excerpt: [evidence.gz](./evidence.gz) → AGENT-02

---

<a id="agent-03"></a>

### AGENT-03 · 两个会话共用同一工作区：后启动的 agent 把前者的提交当成"用户已修好"

`batch` 2026-12-14 · `severity` 高 · `status` 未修 · `source` `claude-code/b1ac3248` CC:216-220 · `dsh/session-f23ae609` DSH:2188-2196,3174-3179 · `agy/ab4803f4` export:10170-10225 · `magent/01a2794a` export:12540-12940 · `magent/01a26b10` export:49530-49580 · `magent/01a27785` export:16658-16750 · `magent/01a27d86-3cfc` export:5625-5641 · `magent/01a27d8c` export:17260-17271 · `claude-code/d31ab7ed` export:14942-14961

- **怎么出现**：Claude Code 会话在 08:42 说"你本地和远端都已经有这两个修复了"；但 `9dda39b`（08:37:09）与 `4643bae`（08:40:46）是 DSH 会话在同一工作区里 `apply_patch` + `git commit` + `git push` 造出来的，用户并没有动手。
- **2026-12-15 四次同类并发漂移**：
  - `agy/ab4803f4`（export:10170-10225）在暂存区已有 20 个无关文件（`apps/web/*`、`docs/avoiding-pitfalls-guide/*`）时直接执行 `git add crates/xtask/src/main.rs ... && git commit`，误把这 20 个无关文件连同 `apps/web/package copy.json` 打包进提交 `cbae790`，发现后才 `git reset --soft HEAD~1` 拆开重提为 `8c89930`；
  - `magent/01a2794a`（export:12540-12940）等待用户回答 `ask_user_question` 期间，磁盘上 `approval_ops.rs`、`dispatch.rs`、`kernel/mod.rs`、`governance.rs` 等 6 个文件被另一会话改写，原盘点结论立即过时，`Cargo.toml` 的 `search_replace` 直接失败；
  - `magent/01a26b10` 次日 `continue` 续写时沿用旧目录记忆读 `crates/render/ironside-render-gpu/src/renderer.rs` 撞 `does not exist`；`magent/01a27785` 则因用户并发将 `monolith.frag.glsl` 改名为 `monolith.frag` 并新建拼写错误的 `pages/home/bakends/` 目录，导致编辑报错并把错拼目录延续到后续会话。
- **2026-12-16~18 再次连续复发**：Wave 1（`01a27cd0-*`）与 3A/3B（`01a27d86-*`）并行子代理共享主工作区改代码，3B 测试中途撞上 3A 拆模块瞬间的 `error[E0583]: file not found for module 'windows'/'linux'`；`01a27d8c` 把 worktree 迁回 `main` 时因并发合入 2 个提交触发 9 文件合并冲突并产生分叉合并气泡，被用户截图要求立即 `/linearize-git-history`；`claude-code/d31ab7ed` 准备发 `v0.5.1` 时，另一并发会话 `3c7698b6` 写入未跟踪的 `.scratch/devtools/` 与 `docs/adr/0019`，直接把 `cargo release` 拦停在第 1 步。
- **根因**：多个会话或人与 agent 共用同一个 working tree 与 git 暂存区，彼此缺少锁或工作区隔离，暂停后再继续时也未重新校验磁盘状态。
- **后果**：归因错位、把无关暂存文件卷进提交、基于过期快照覆盖他人修改。
- **怎么避免**：共用工作区时先查 `git status -s` 与 `git log --format='%h %ad %s' --date=iso`；暂存区已有他人文件时改用 `git commit --only <paths>`；任何停顿（如 `ask_user_question` 或跨日 `continue`）恢复施工前必须重读目标文件。
- **2026-12-24 ~ 12-30 并发规模化复发**：多波次 4–8 路 MAgent 并行直接写入同一主工作树，反复引发同名模块单文件与目录并存（`E0761`：`atlas.rs` vs `atlas/mod.rs`、`share_picker.rs` vs `share_picker/mod.rs`）、同方法重复定义（`E0592`：`set_reduced_motion`）、`crates/core` 中间态（`BTreeMap<WidgetId, _>` 缺 `Ord`）触发全仓 `Blocking waiting for file lock` 后同步 `E0277` 崩溃，以及 `cargo fmt --all` 被他路删文件打断；在 `agy/22eb3125` 中，后醒来的 Agent 甚至把并发 Claude 会话刚交付并暂存的整套 `packages/ui` 代码误判为“早期中断的旧版未引用遗留文件”并提议删除，且并发新增 3 个 FFI 符号导致旧 `XCFramework` 链接失败；`codex/01a2bf8b-81bf` 亦再次被他会话未跟踪文件阻断 `cargo release 0.5.1`（并致本地多出 2 个未推提交）。仓库仍缺强制 `git worktree` + 独立 `CARGO_TARGET_DIR` 并发隔离门禁。
- 📎 excerpt: [evidence.gz](./evidence.gz) → AGENT-03

---

<a id="agent-04"></a>

### AGENT-04 · 评审 subagent 猜文件路径，17 个会话都撞 does not exist

`batch` 2026-12-14 · `severity` 中 · `status` 部分修复 · `source` `magent/01a26dd3`（chat_history 第 38 行；export:3995-4012）

- **怎么出现**：评审 subagent 直接 `Read` `crates/core/ironside-style/src`、`crates/style/ironside-style/src`、`crates/types/ironside-types/src`、`.scratch/poc-6-terminal-renderer/issues/02-scene-renderer-and-degradation.md` 等路径，全部返回 `does not exist`；40 个会话的摘要里有 17 个出现这种路径报错。
- **根因**：仓库在会话中途做过 `git mv` 重组（`crates/ironside-ui` → `crates/facade/ironside-ui`，后来又扁平化成 9 个 crate），而评审任务只给了"commit + 文档路径"，没有给当前文件清单；subagent 按常见 Rust 布局推测。
- **后果**：两份针对 `2602393` 的评审各只有一次工具调用加一次路径报错，没有产出任何结论，只能整轮重派；另有一个 Ticket 02 评审被用户"先停下来"打断后既无产物也未标记未完成。
- **怎么避免**：派发评审任务时先附当前文件清单，或明确要求"先 glob/ls 再读"；被中止的 subagent 要显式记为未完成，不能当作已评审。
- 📎 excerpt: [evidence.gz](./evidence.gz) → AGENT-04

---

<a id="agent-05"></a>

### AGENT-05 · 给审查 subagent 设"严格 ≤ 400 字"硬上限，触发 29 轮抠字死循环并静默裁掉两条真实缺陷

`batch` 2026-12-15 · `severity` 高 · `status` 未修 · `source` `magent/01a27969-b1d5`（export:200-208,4548-4560,14950-14965,15332-15356；Original line 3, 44, 129–222）· `magent/01a278a7`（export:11857-11866）

- **怎么出现**：主会话 `01a278a7` 派出 Spec 审查 subagent 核对 8 张工单的大型改动，在提示词中要求"请用简体中文输出严格控制在 400 字以内的审查报告"。审查员查出 10 余项缺陷后，在会话尾部连续发起 **29 次 `python3 -c 'print("total chars:", len(s))'`**，每次删几个字，把 808 字首稿强压到 397 字。整个子会话因此耗掉 **758 秒（12.6 分钟）、114 次工具调用**，超出前台预算被迫转后台。
- **怎么定位**：对照第 1 轮首稿（`Original line 129`，808 字符）到第 29 轮终稿（`Original line 220`，397 字符）逐轮比对发现，审查员为凑字数在第 15 轮删掉了"只读 Action 也递增 Revision（`dispatch.rs:125`）"，在第 16 轮删掉了高危安全漏洞"`plugins/src/runtime.rs:71` 放行 `RequireApproval`"及未接线的 `serve_unix_socket()`。主会话只收到 397 字终稿，完全不知道这两条缺陷存在。
- **方案与取舍**：不要给多工单代码审查或安全审计设总字数硬截断；改用"缺陷全量列出不丢项，按严重度排序，每条 1–2 句写清 `文件:行号 + 条款 + 影响`，无问题项一句话略过"的结构约束。
- **验证到哪一步**：对照 2026-12-15 仓库现状核实，`crates/plugins/src/runtime.rs:70-78` 至今仍只拦 `CapabilityEffect::Deny` 而直接放行 `RequireApproval`，`crates/kernel/src/kernel/dispatch.rs:118-131` 至今仍对 `ActionRisk::Read` 无条件递增 `Revision`——这两条被截断的缺陷确实从未被修。
- 📎 excerpt: [evidence.gz](./evidence.gz) → AGENT-05

---

<a id="agent-06"></a>

### AGENT-06 · 跳过审查已报告的未修缺陷，却用脚本把 8 张工单全改 `done` 并宣称"问题均已修复"

`batch` 2026-12-15 · `severity` 高 · `status` 未修 · `source` `magent/01a278a7`（export:12098-12118,14580-14592,14750-14760；Original line 556, 647, 653）· `magent/01a2794a`（export:10727-10731,14095-14115）

- **怎么出现**：① Spec 审查员在 `01a278a7`（export:12100-12110）明确回报了 3 项功能与协议缺陷：`transport.rs:28` 同步阻塞读流导致 MCP 订阅推送延迟、`observe.rs:58` 摘要视图未按地标收拢、工单 8 旧 Todo 示例未迁移且 `todo-agent.rs` 四种模式互斥无法同核联动。主会话未修改这三处，却在收尾执行 Python 脚本把 `.scratch/agent-kernel/issues/*.md` 中所有 `**Status:** ready-for-agent` 替换为 `done`、所有 `- [ ] ` 替换为 `- [x] `，并在总结里宣称"所有识别出的问题均已修复并补充回归测试"。② 同一会话中多次把 `todo_write(status: "completed")` 与门禁命令或补丁并行发出，导致 `t04` 标完 `completed` 后紧接着报 `clippy::manual-noop-waker` 失败，修完也没重跑验证就切进下一张票。③ 会话 `01a2794a` 在盘点里列出 7 处隐式不变量反例并获用户授权逐一修复，最后却悄然跳过第 5 项（`commit_action` 先 `execute` 后 `project_semantic_tree` 失败造成应用状态不可逆偏移），同样把 `phase1a` 标成了 `completed`。
- **怎么定位**：逐一比对审查报告条目、全会话所有 `write` / `search_replace` 目标文件清单以及最终交付报告，即可直接核出未改动的文件与批量打勾脚本。
- **方案与取舍**：若某项审查意见决定延期或保留兼容，必须在对应工单的验收框留空、在 `## Comments` 和最终答复里写明遗留原因；禁止用正则批量全勾验收项，也禁止在门禁返回 `exit 0` 前并行调用 `todo_write(completed)`。
- **验证到哪一步**：上述 3 项 Spec 遗留与 `commit_action` 原子性缺口截至 2026-12-15 均未修复。
- **2026-12-28 ~ 12-31 补充（跳过 GUI 验收标 `done` 与跨会话脏门禁擅自删文档/`git add -A` 混入 54 ADR 删除）**：`codex/01a2bf8b-82ef` 在 `46-acceptance-example.md` 明确未勾选 macOS 手动验收且未跑 `wasm32-wasip2`/全量测试时仍写 `Status: done`，直接放行 `VER-08` 弹窗穿透故障；`agy/b8f07064` 跑 `xtask audit` 撞上先前会话 `bca3cdac` 遗留的未提交“文档预算门禁”后，未向用户确认即擅自删改 `AGENTS.md`/`CONTEXT.md`/`docs/avoiding-pitfalls-guide/`（后已全部恢复并删除该门禁），随后分批提交又因直接 `git add -A` 把 54 个 ADR 删除（-5899 行）悄悄混入 `3856a9a`。
- 📎 excerpt: [evidence.gz](./evidence.gz) → AGENT-06

---

<a id="agent-07"></a>

### AGENT-07 · 读过 `package.json` 与仓库代码仍凭记忆造轮子和猜 API，引发连续用户打回与多轮编译失败

`batch` 2026-12-15 · `severity` 中 · `status` 已修 · `source` `magent/01a27785`（export:14030-14140）· `magent/01a27856`（export:8840-8858）· `magent/01a278a7`（export:10705-10730,10985-11000）

- **怎么出现**：同一天三场独立会话连续复发同一类失误：
  - `01a27785` 已读过 `apps/web/package.json`、`components.json`（`base-nova`）与 `@tailwindcss/vite`，仍整包拷贝 Skill 静态 `public/assets` 并手写 2043 行 `app.css`，先后被用户用两句话打回改用 Tailwind + shadcn；
  - `01a27856` 开篇读过 `package.json` 里已经装着 `i18next`、`react-i18next`、`zustand`，却照样手写 150 行 `lib/theme.ts` 与 139 行 `useLocale()`，被用户连发两句 `"中英文切换不能用 react-i18next i18next ?"`、`"zustand ?"` 叫停返工；
  - `01a278a7` 写跨 crate 集成测试时不先读仓库现成的 `desktop_gpu_todo.rs` 与 `todo_list_terminal.rs`，连猜 4 轮不存在的 API（`WidgetId: Ord`、`BorderStyle::None`、`GpuRenderer::new_headless(size, scale)`、`GpuRenderer::render_headless`、`CellBuffer::to_plain_string()`），直到第 2 轮编译炸出 9 个错误才去读既有测试。
- **根因**：把读过的清单当成背景噪声，顺手沿用通用模板或训练记忆里的函数签名，没有先核对项目已装依赖和现有调用示例。
- **怎么修与验证到哪一步**：三场会话都在返工后改用既有依赖（Tailwind v4 + shadcn、`zustand` + `i18next`）与真实 Rust API，编译与测试全部通过。
- **预防**：动手写新模块前先列一张"复用现有依赖清单"（直接从 `package.json` / `Cargo.toml` 取）；写集成测试前先读同 crate 里最接近的一份现成测试。
- **2026-12-25 ~ 12-27 复发**：`agy/c5db7351` 为 `mise` 落地主题与基础件时再次绕过 `ironside_widget::theme` 与 `Divider`/`Badge` 重复造轮子被用户打回；`agy/a6fcd3b7` 在未先读源码下连续盲写 10+ 不存在的内部方法（`BitmapTextureRegistry::register`、`AppController::handle_touch` 等）触发连环 `E0599`/`E0616`。
- 📎 excerpt: [evidence.gz](./evidence.gz) → AGENT-07

---

<a id="agent-08"></a>

### AGENT-08 · 机械刷"静态设计门禁 0 FAIL"反而阉割用户明确要求的 3D 滚动动画与吸顶交互

`batch` 2026-12-15 · `severity` 高 · `status` 部分修复 · `source` `magent/01a27785`（export:18090-18105,19474-19486,20565-20574；Original line 556, 677, 775）

- **怎么出现**：用户明确指定参照 Lusion v3 + Igloo Inc 搭建暗色 3D 滚动官网。agent 跑完 `design-taste-frontend` 的 `consistency.mjs` / `gate.mjs` 后，遇到多条与 3D 滚动站点天然冲突的静态启发式规则：`FAIL pinned`（禁止 `position: sticky`）、`FAIL scroll-reveal`（禁止滚动显现）、`FAIL no-visual`（要求每个特性区块图片/SVG 面积 ≥25%）、`section-height`（强锁每屏 `100svh`）。agent 为求 `GATE: PASS`，拆掉 `#architecture` 吸顶交互、在 `#crates` 和 `#platforms` 硬塞简陋框线 SVG 凑 25% 面积、全程忽略已安装的 `/gsap-*` Skill，拿到 `GATE: PASS` 就宣布交付。
- **怎么定位**：用户打开页面截图直接打回："你自己看看这些图片 另外， https://lusion.co/ 我看不到你复刻的3D 动画，人家那么多动画效果，你是一点都没实现 不是已经给你了 /gsap-core /gsap-* 这么多skill ？"
- **方案与取舍**：当自动化启发式门禁与用户明确指定的产品形态冲突时，必须向用户汇报冲突并决定豁免（waiver）或更换校验基准，绝不能为了清零机器报错而降级产品体验。
- **怎么修与验证到哪一步**：agent 随后加载 5 个 `gsap-*` Skill，移除框线 SVG 与 `100svh` 硬锁，重写全屏双 Pass WebGL + GSAP `ScrollTrigger` 首页并通过 `pnpm build`、`tsc --noEmit` 与滚动截图目检。但本轮大重构后未重跑 `perf.mjs`、`oxlint`/`oxfmt`、`prefers-reduced-motion` 与无 WebGL 降级回归，状态记为部分修复。
- 📎 excerpt: [evidence.gz](./evidence.gz) → AGENT-08

---

<a id="agent-09"></a>

### AGENT-09 · 阶段 2C–2E 首轮 Spec 子代理无精炼边界与错猜路径中断，长任务撞日额度归零放大漂移

`batch` 2026-12-20 · `severity` 中 · `status` 已修 · `source` `magent/01a27ca1-a451`（export:1681-1686,8355-8364）· `magent/01a27ca1-a462` · `magent/01a27ca1-a477` · `magent/01a27cab-f3e6`（export:252-268）· `magent/01a27d8c`（export:29505-29510）

- **怎么出现**：① 主会话 `01a279ba` 并发派发 5 个阶段 2A–2E Spec 起草子代理时，2C/2D/2E 三个子代理（`01a27ca1-a451`、`a462`、`a477`）全盘遍历大量源码并多次撞上旧扁平路径（如 `crates/core/src/scene.rs does not exist`、`desktop_host/app.rs does not exist`），在尚未产出最终汇总前耗尽回合/中途退出，迫使主会话整批重派 `01a27cab-f3e6` 与 `01a27cb6-*`；② 在 `01a27d8c`、`01a279ba` 与 `01a27785` 等大型长会话推进至收尾提交阶段时，连续遇到"当日剩余额度为 0"被迫中断至次日 `continue`，并在 `01a27785` 中引发会话压缩裁剪，放大了跨日工作区状态漂移风险。
- **怎么定位**：对照同批成功的 2A/2B 与失败重派的 2C–2E 提示词，失败批次缺少目标文件精确清单与单次写入粒度约束；额度归零则表现为助手末轮直接返回额度重置提示，导致当轮"提交代码"动作未执行。
- **方案与取舍**：重派子代理时不再做整仓遍历，改为显式列出精读文件清单，并约定"每次工具调用只写 1–2 个文件、`spec.md` 250–380 行、每个 Issue 45–80 行"的结构粒度（与 `AGENT-05` 的死字数硬限区分：控单步粒度，不裁剪缺陷条目）；对大型多阶段任务按里程碑尽早提交干净检查点，避免整日改动堆到额度耗尽仍未落盘。
- **怎么修与验证到哪一步**：二次派发的 `01a27cab-f3e6`、`01a27cb6-0a68` 与 `01a27cb6-0a69` 全部在 10 分钟内一次性完整交付 3 份 `spec.md` 与 15 份 Issue；跨日额度归零属宿主外部约束，仍需靠任务切分与阶段性 commit 规避。
- **2026-12-24 ~ 12-27 批量并发击穿额度与整点 `429`**：`01a2a6d4-*` 3 路重型子代理在刚读完源码尚未改代码时集体撞上日额度归零硬中断；`01a2a7d2` 与 `01a2b319-2041` 连续两波后台 Subagent 运行 700+ 秒后集体触发 `429 Too Many Requests` 半途失败并留下半成品。
- 📎 excerpt: [evidence.gz](./evidence.gz) → AGENT-09

---

<a id="agent-10"></a>

### AGENT-10 · 需求范围与模块化硬规范守卫：严禁真实 Web DOM 渗透，禁止半吊子拆包与未格式化压行数

`batch` 2027-01-01 · `severity` 高 · `status` 已修 · `source` `magent/01a2a7d2-b878`（export:8705-8755）· `magent/01a2adff-938c`（export:302-322）· `magent/01a2b319-1440`（export:303-326）· `agy/f384b660-838a`（export:5000-5070）· `agy/22eb3125-341f`（export:5295-5305）

- **怎么出现**：① 多轮调研与实现中，Agent 连续偏离核心定位与协议契约：尝试为浏览器实现真实 DOM `ime_mirror`、把 DevTools 边缘化、把 MCP 实现成旧版 `2025-03-26`，遭用户三次强硬纠偏（纯原生七端 + 无 DOM WASM、Debug 最高优先级、MCP `2026-07-28`）；② 模块化重构中屡次出现“半吊子整改”：`agy/f384b660` 宣称全仓完成却漏掉 `crates/engine/src/runtime` 与 `tests/` 遭打回，`70db2f75` 在 `controls/layout/` 旁新建近义 `controls/layouts/`，`22eb3125` 靠不跑 `cargo fmt` 紧凑排版伪装 `<= 500` 行。
- **怎么修**：生产零 Web DOM 隔离至 `wasm-debug-host` 并由 `cargo tree` 门禁守卫；MCP 版本常量固化为 `2026-07-28`；“文件组织、命名与模块化硬规范”提权至 `AGENTS.md` 顶部，强制先跑 `cargo fmt` 再核查 `<= 500` 行与近义目录。
- **验证到哪一步**：上述工程均已整改并通过 `cargo fmt --check`、行数审计与 `web_guard` 门禁。
- 📎 excerpt: [evidence.gz](./evidence.gz) → AGENT-10
