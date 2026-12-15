# 03 · Agent 工作流

> 这一类坑的共同点：**它们不是代码错误，而是"做事方式"的错误**——漏掉收尾动作、把另一个会话的工作当成自己的判断依据、给 subagent 一个需要猜的任务。它们不报错，只留下错误的结论和脏的状态。

`topic` agent-workflow · `pitfalls` 8 · `batch` 2026-12-15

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

`batch` 2026-12-14 · `severity` 高 · `status` 未修 · `source` `claude-code/b1ac3248` CC:216-220 · `dsh/session-f23ae609` DSH:2188-2196,3174-3179 · `agy/ab4803f4` export:10170-10225 · `magent/01a2794a` export:12540-12940 · `magent/01a26b10` export:49530-49580 · `magent/01a27785` export:16658-16750

- **怎么出现**：Claude Code 会话在 08:42 说"你本地和远端都已经有这两个修复了"；但 `9dda39b`（08:37:09）与 `4643bae`（08:40:46）是 DSH 会话在同一工作区里 `apply_patch` + `git commit` + `git push` 造出来的，用户并没有动手。
- **2026-12-15 四次同类并发漂移**：
  - `agy/ab4803f4`（export:10170-10225）在暂存区已有 20 个无关文件（`apps/web/*`、`docs/avoiding-pitfalls-guide/*`）时直接执行 `git add crates/xtask/src/main.rs ... && git commit`，误把这 20 个无关文件连同 `apps/web/package copy.json` 打包进提交 `cbae790`，发现后才 `git reset --soft HEAD~1` 拆开重提为 `8c89930`；
  - `magent/01a2794a`（export:12540-12940）等待用户回答 `ask_user_question` 期间，磁盘上 `approval_ops.rs`、`dispatch.rs`、`kernel/mod.rs`、`governance.rs` 等 6 个文件被另一会话改写，原盘点结论立即过时，`Cargo.toml` 的 `search_replace` 直接失败；
  - `magent/01a26b10` 次日 `continue` 续写时沿用旧目录记忆读 `crates/render/ironside-render-gpu/src/renderer.rs` 撞 `does not exist`；`magent/01a27785` 则因用户并发将 `monolith.frag.glsl` 改名为 `monolith.frag` 并新建拼写错误的 `pages/home/bakends/` 目录，导致编辑报错并把错拼目录延续到后续会话。
- **根因**：多个会话或人与 agent 共用同一个 working tree 与 git 暂存区，彼此缺少锁或工作区隔离，暂停后再继续时也未重新校验磁盘状态。
- **后果**：归因错位、把无关暂存文件卷进提交、基于过期快照覆盖他人修改。
- **怎么避免**：共用工作区时先查 `git status -s` 与 `git log --format='%h %ad %s' --date=iso`；暂存区已有他人文件时改用 `git commit --only <paths>`；任何停顿（如 `ask_user_question` 或跨日 `continue`）恢复施工前必须重读目标文件。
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
