# 04 · 验证与考古工具

> 这一类坑的共同点：**结论的质量取决于观测工具的边界**。覆盖率没测就结项、基准断言被编译器裁掉、导出文件缺了半边的消息——它们都不报错，只生产"看起来有证据"的结论。

`topic` verification-archaeology · `pitfalls` 7 · `batch` 2026-12-15

---

<a id="ver-01"></a>

### VER-01 · "全部完成"覆盖了未测项：覆盖率从未测、三端只有 macOS 跑过

`batch` 2026-12-14 · `severity` 高 · `status` 未修 · `source` `magent/01a26b7d-c4b4`（chat_history 第 53 行；export:4328-4336）· `magent/01a26b10`（第 1427 行；export:40212-40218）

- **怎么出现**：评审指出，`report.md` 第 50 行承认覆盖率未实测，却把 `spec.md` 标成 `done`；而 `ADR-008` 把"单元测试覆盖率 > 80%"写成 POC-1 的通过标准。
- **第二个样本**：POC-6 结项时说"你现在已经可以在 macOS / Linux / Win11 终端里直接跑起交互式 Todo List 了"，但只给了 macOS 的命令；终端宿主的测试全是零 TTY 依赖的离线用例，`host.rs` 甚至静默丢弃 `Scroll*`、`Up`、`Drag`。
- **根因**：把"代码路径跨平台 + 单测通过"当成"三端可用"；把"披露了差异"当成"差异已闭合"。`done` 也不在仓库定义的 5 个分诊标签里。
- **现状**：29 张 ticket 全为 `done`，`docs/agents/triage-labels.md` 仍只有 5 个标签，覆盖率仍无 CI 证据。
- 📎 excerpt: [evidence.gz](./evidence.gz) → VER-01

---

<a id="ver-02"></a>

### VER-02 · 基准断言在 bench 下被裁，批均值被当成 P95

`batch` 2026-12-14 · `severity` 中 · `status` 部分修复 · `source` `magent/01a26b7d-c4b5`（chat_history 第 82 行；export:4846-4858）· `magent/01a2726f`（export:3864-3873）· `magent/01a2794a`（export:24614-24626,24808-24825,25728-25760；Original line 444, 451, 489）

- **怎么出现**：评审逐条列出三类失真 —— 挂载基准的闭包里混进了 `Runtime::new()` 与析构；`debug_assert_eq!(tree.len(), 100)` 在 `bench` 下会被移除，等于没校验节点数；亚微秒用例逐次调用 `Instant::now()`，计时开销与量化误差主导结果。
- **第三类**：增量（×20）与 `hit_test`（×500）的 P95/P99 实际是"批均值"，`samples = 100` 时 `(samples*99)/100` 取到索引 99，就是 Max。
- **2026-12-15 第四类（Apple Silicon 异构核 5.1× 波动 + 汇报挑拣数据）**：在 `magent/01a2794a` 中，紧跟三平台 `clippy` 与重编译后单次跑 `cargo bench`，同一份代码连跑 3 次出现剧烈漂移——`subscribe_and_fifo_unsubscribe_2000` 第 1 次飙到 `242.084 us`，第 2、3 次骤降到 `46.917 / 47.167 us`（相差 **5.1 倍**）；`mount_100_widgets` 未改一字从 `43.833 us`（P95 `76.417 us`）掉到 `31.375 us`（P95 `33.667 us`）。更糟的是，agent 第一次总结表格隐去了 P95 恶化与两项轻微退化的 runtime 基准，被用户当场质问；二次优化后的最终总结仍只贴稳态后两次、未披露第 1 次异常离散度。
- **根因**：手写基准没有框架兜底，断言放在 release 下会被裁的位置，分位数口径没写清；同时把编译和微基准绑在同一阶段运行，Apple Silicon 的 P/E 核调度与热降频会直接污染单次读数。
- **验证到哪一步**：POC-2 的报告里已显式披露"分批均值分位"与"本机缺覆盖率工具"；`01a2794a` 后续对 3 项热点做了底层优化并实测显著提速，但自定义 bench harness 仍缺独立编译预热与多轮中位/离散度自动汇总机制。
- 📎 excerpt: [evidence.gz](./evidence.gz) → VER-02

---

<a id="ver-03"></a>

### VER-03 · 导出的 DSH 记录里几乎看不到 assistant 文本，不等于 agent 没解释

`batch` 2026-12-14 · `severity` 中 · `status` 未修 · `source` `dsh/session-32212c36`（本次考古会话）

- **怎么出现**：用旧版 `search sessions export` 导出 `dsh/session-f23ae609`，得到的 Markdown 里 `grep -c "### 🤖"` 是 `0`，只有 8 个用户块和一堆工具块；看起来像"这个 agent 全程没写一句推理"。
- **新版也没补全**：更新 CLI（17:13 安装）重新导出后，该会话只有 `1` 条 assistant（最后一条总结，export:3825），而原始 `session.v4.jsonl.zstd` 580 行里有 62 条 `assistant/message`。
- **事实**：同一会话的原始 `session.v4.jsonl.zstd` 里 `assistant/message` 记录齐全（`seq` 从 28 起），推理与结论都在。
- **影响**：只读导出会把"agent 从未说明理由"当成事实，进而误判它"没验证、没解释、没结论"。本次两个会话的对比（AGENT-03、DEPLOY-01）差点因此得出相反结论。
- **怎么做**：引用 DSH 的推理或结论前，用 `search --json read --file <原始 zstd>` 回读原始记录；做不到时在正文里写明"导出缺 assistant，结论仅据工具调用"。
- 📎 excerpt: [evidence.gz](./evidence.gz) → VER-03

---

<a id="ver-04"></a>

### VER-04 · 会话归属看记录里的 cwd，不看目录名；MAgent / agy 要指对 store

`batch` 2026-12-14 · `severity` 中 · `status` 已修 · `source` `dsh/session-32212c36`（本次考古会话）· `antigravity/ab4803f4` step 000–010

- **怎么出现**：`~/.claude/projects/-Users-cyrus-codes-hubs-ironside/` 下有两个 7–10MB 的文件 `cf705644`、`fd700917`，但文件里的 `sessionId` 是 `41c2f804` / `88e3b9d0`，`"cwd"` 全部是 `~/codes/hubs/ferrum`。按 `--project ~/codes/hubs/ironside` 扫描时它们被正确排除，目录名不能当归属证据。
- **新版 CLI 已支持 MAgent 与 agy**：更新后的 `search --json doctor` 把 `magent` 与 `agy` 都列为 available。ironside 重扫得到 46 个会话（40 magent + 5 dsh + 1 claude-code），`agy` 的 `candidate_files` 却是 0。
- **要用对 store**：agy adapter 默认看 `~/.gemini/antigravity-cli/brain`（CLI 版），本次的 `ab4803f4` 在 IDE 的 `~/.gemini/antigravity`。加 `--store agy=~/.gemini/antigravity` 后扫描得到 47 个会话，agy 命中 1 个（`ab4803f4`，493KB 导出）。
- **仍要手工剔重**：5 个 DSH 里有 3 个是本轮自己派出的 subagent 会话（08:46 UTC 起，首条是 `Agent lead sent a message:`），加上当前会话 `32212c36`，都不算历史证据；MAgent 40 个会话的官方导出共 11.4MB。
- **教训**：`doctor` 里 available 不等于数据在默认路径；先看 diagnostics 的 `candidate_files`，再用 `--store SOURCE=PATH` 指对目录。目录 slug 只是存放位置，归属仍以记录里的 `cwd` / registry 为准。
- 📎 excerpt: [evidence.gz](./evidence.gz) → VER-04

---

<a id="ver-05"></a>

### VER-05 · 对 Vite Dev Server 跑性能审计产生 27 MiB 假红，`perf.mjs` 按位图比例误判矢量 SVG

`batch` 2026-12-15 · `severity` 中 · `status` 已修 · `source` `magent/01a27785`（export:18730-18745,18978-18988,19148-19156；Original line 612, 630, 647）

- **怎么出现**：第一次跑 `perf.mjs` 对着 `pnpm run dev` 测出 9 条 FAIL：`total transfer 27246.6 KiB`、`requests 198`、`JS parsed 26749.8 KiB (176 files)`。切到 `pnpm run build && pnpm run preview` 复测后，传输立刻降到 `1037.8 KiB` / `25 requests`，但 `390px` 移动端仍剩 1 条 FAIL：4 个矢量 `.svg` 图（`viewBox="0 0 1280 ..."`）被判为 `oversized images (natural > 2.2x shown)`。
- **怎么定位**：对比 JS 文件数（dev 176 个未打包 ESM vs preview 4 个 chunk）锁定 dev server 假红；检查 `<svg>` 固有尺寸发现浏览器把 `viewBox` 宽度报成 `naturalWidth`，导致 `perf.mjs` 把矢量图套用位图缩略规则误判。
- **方案与取舍**：必须针对生产构建产物（`pnpm run preview`）测性能；给 SVG 硬加 `width="640"` 虽消除了 `390px` 的 FAIL，但在 `1440px` 视口又反向触发 `WARN upscaled images (natural < 0.75x shown): hero-3d-poster.svg 640px for 1278`，证明对矢量 SVG 应走规则豁免而非扭曲固有尺寸。
- **验证到哪一步**：第一版落地页在生产预览下 `1440px` / `390px` 双 0 FAIL；但末轮重写全屏 3D WebGL + GSAP 后未重跑 `perf.mjs`（且 SSR bundle `clipboard` chunk 从 293 KB 增至 552 KB），重构后的真实性能尚未复测。
- 📎 excerpt: [evidence.gz](./evidence.gz) → VER-05

---

<a id="ver-06"></a>

### VER-06 · 无头浏览器验证的五类假结果：水合竞态、同步点击假阴性、滚动隐藏、`about:blank` 空 DOM 与过冲帧冒充终帧

`batch` 2026-12-15 · `severity` 中 · `status` 部分修复 · `source` `magent/01a27785`（export:20194-20234）· `magent/01a27856`（export:10308-10318）· `magent/01a27888`（export:9424-9434,9652-9666）

- **怎么出现**：三场前端验证连续撞上五类测试脚本失真：
  1. `01a27785` 用宽泛选择器 `a[href="/docs/backends"]` 命中顶部下拉层被遮挡链接报 `<div> intercepts pointer events`，随后在 `page.evaluate` 里同步执行 `btn.click()` 紧接读 DOM 属性，因 React 19 异步批处理提交得到 `pauseState: before "false" / after "false"` 与 `todoSync: afterHas2: false` 的假阴性；
  2. `01a27856` 在 TanStack Start SSR 首包 HTML 刚渲染出 `<h1>` 时就点击 `Dark` 按钮（客户端尚未完成水合），导致点击无响应超时；直接点 `#runtime` 内由 GSAP `ScrollTrigger` 初始化为 `autoAlpha: 0` 的按钮则报 `element has visibility: hidden`；
  3. `01a27888` 用裸 Chrome CDP 以 `about:blank` 启动后 `Page.navigate` + 固定 `setTimeout` 查询，连续 4 轮返回 `beam: null` / `hasHeader: false`；直传 URL 读出样式后，测到的 `islandCS.transform` 实为 `matrix(1.04, 0, 0, 1.04, ...)`（动画 72% 过冲峰值），却在总结里称"核验暗黑模式终帧"；另修改 `nav.tsx` 图标尺寸后只补截了桌面左上角特写，未复验亮色/移动端，且 `01a27785` 两次把 PNG 直接 `cp` 成 `apps/web/public/share.jpg`（当前文件实为 `PNG image data, 1440 x 900`）。
- **怎么定位与修**：改用精准区域选择器、`await page.click(...)` + 异步状态等待、先等水合就绪标志（如 `.iron-stage__canvas.is-ready`）再点击、交互滚动触发区前先 `scrollIntoView` 并等 `visibility === "visible"`；裸 CDP 改为等待 `Page.loadEventFired` 与 `getAnimations().every(a => a.playState === 'finished')`。
- **验证到哪一步**：各会话的脚本假阴性已在当场修通；但 `01a27856` 全部浏览器测试跑在 Vite Dev Server 而非生产 `preview` 包，`01a27785` 末轮 3D 重构后未复验降级路径与抽屉，`public/share.jpg` 格式失配仍未修。
- 📎 excerpt: [evidence.gz](./evidence.gz) → VER-06

---

<a id="ver-07"></a>

### VER-07 · 离线测试与特性合并的三处盲区：EOF 掩盖推送阻塞、Feature Unification 掩盖无特性回归、有限样本被当"形式化证明"

`batch` 2026-12-15 · `severity` 中 · `status` 未修 · `source` `magent/01a27969-b1d5`（export:7824-7845）· `magent/01a2794a`（export:10642-10652）· `magent/01a278a7`（Original line 522, 625）

- **怎么出现**：① `crates/protocol/src/mcp/transport.rs:28-59` 的 `serve_stream` 把内核事件暂存进 `pending_events`，主循环阻塞在 `read_json_line(&mut reader)`，只有收到下一条请求或 EOF 时才 flush 通知。然而全部 MCP 集成测试使用内存双工流、写完请求立即关闭写端触发 EOF，测试全绿完全掩盖了"长连接下实时推送发不出去"的缺陷。② `cargo test --workspace` / `clippy --workspace` 因 `ironside-engine` 与 `ironside-protocol` 启用了 `async-handle`，Cargo feature unification 自动打开该特性，`ironside-kernel --no-default-features` 在审查修复后未再跑测试。③ 本机无 `kani`（`which kani` 失败），`CapabilityPolicy` 仅在 2 规则有限集穷举、`AgentKernel` `proptest` 为 64 cases × 1–40 步，属于有界随机回归而非严格形式化证明；另外 `observe.rs` 改用手写字段级 RFC 6902 diff 时未使用完整结构体解构，测试 `ModelApp` 也只覆盖 `label`/`value`/`children` 三个字段，未来增删 `SemanticNode` 字段不会编译报错，也不会被该属性测试拦下。
- **怎么定位**：由 Spec 审查静态通读 `transport.rs`、对照 `cargo` 命令行历史及审阅 `observe.rs` / `state_machine_properties.rs` 源码暴露。
- **方案与取舍**：长连接推送测试必须保持客户端写端打开并断言在下一条请求前收到服务端通知；带可选 feature 的 crate 必须把 `cargo test -p <crate> --no-default-features` 纳入独立门禁；手写字段 diff 使用完整结构体解构保证新增字段必报编译错；测试报告把"有界随机测试"与"形式化证明"分开写。
- **验证到哪一步**：截至 2026-12-15 上述四项盲区均未补齐（且 `todo-agent` 仅跑过 `--json observe`，真实 TTY、Winit 窗口唤醒与 Unix Domain Socket IPC 均未实机运行）。
- 📎 excerpt: [evidence.gz](./evidence.gz) → VER-07
