# 06 · 前端 Web、SSR 状态与资产管线

> 这一类坑的共同点：**静态构建全绿，但一进真实浏览器、SSR 刷新、双 Dev 进程或浅色标签页就露馅**。持久化水合时序、Vite 文件监听、热区叠加与图标底色，每一条都需要针对真实运行环境逐项验证。

`topic` frontend-web-ui · `pitfalls` 4 · `batch` 2026-12-15

---

<a id="web-01"></a>

### WEB-01 · Zustand `persist(skipHydration: true)` 在 `rehydrate()` 前调用 `setSystemDark()`，刷新瞬间用默认值覆盖 `localStorage`

`batch` 2026-12-15 · `severity` 高 · `status` 已修 · `source` `magent/01a27856`（export:10336-10394；Original line 149, 254, 258, 261）

- **怎么出现**：为避免 TanStack Start SSR 首屏水合告警，`usePreferencesStore` 配置了 `persist(..., { skipHydration: true, partialize: (s) => ({ theme: s.theme, locale: s.locale }) })`。但在 `__root.tsx` 的 `<PreferencesSync />` `useEffect` 中，agent 先调用 `store.setSystemDark(readSystemPrefersDark())`，下一行才执行 `void usePreferencesStore.persist.rehydrate()`。在 Chromium 切到「浅色 + 中文」并执行 `page.reload()` 后，页面立即退回英文默认主题，`waitForFunction` 超时 10000ms。
- **怎么定位**：诊断脚本读出刷新后的 `localStorage.getItem("ironside-preferences")` 为 `{"state":{"theme":"system","locale":"en"},"version":0}`。根因是 **Zustand `persist` 中间件在每次 `set(...)` 时都会把当前内存的 `partialize(state)` 落盘——即使这次 `set` 修改的 `systemDark` 不在 `partialize` 里**。在 `rehydrate()` 之前写 store，等于拿未水合的初始默认值直接抹掉了用户配置；而首版单测跑在 node 环境未测挂载顺序，全靠真实浏览器刷新才拦下。
- **方案与取舍**：可选将 `systemDark` 拆进非 persist store，或在 `<PreferencesSync />` 中严格等待 `rehydrate()` 完成后再写 `systemDark`。agent 选择后者以保持改动最小。
- **怎么修与验证到哪一步**：改为 `Promise.resolve(usePreferencesStore.persist.rehydrate()).then(() => { usePreferencesStore.getState().setSystemDark(readSystemPrefersDark()) })`，补充持久化回归单测并重跑 Chromium `page.reload()`，确认刷新后 `lang: "zh-CN"`、`dataTheme: "light"` 与 `localStorage` 完好保留。边缘提示：若使用异步 storage 且媒体查询监听早于 `rehydrate` 触发，仍建议将纯瞬态状态拆出 persist store 实现结构性免疫。
- 📎 excerpt: [evidence.gz](./evidence.gz) → WEB-01

---

<a id="web-02"></a>

### WEB-02 · Headless Chrome `--profile` 放在 Vite 监听目录内，扩展 HTML 写入触发无限整页重载与 400s+ 门禁挂死

`batch` 2026-12-15 · `severity` 高 · `status` 已修 · `source` `magent/01a27785`（export:16806-16815,17954-17982,17994-18004；Original line 453, 544, 547）

- **怎么出现**：执行 `design-taste-frontend` 的 `check.mjs` 与 `consistency.mjs` 时传入 `--profile .taste-skill/chrome-layout` 与 `--profile .taste-skill/chrome-consistency`（落在 Vite 根目录 `apps/web/` 内部）。`check.mjs` 报错 `Runtime.evaluate: Inspected target navigated or closed`（`exit 2`），`consistency.mjs` 连续两次挂死超过 360s（418.8s 被强杀）与 300s。
- **怎么定位**：agent 先走了两轮弯路——先怀疑首屏 WebGL 光线步进在 SwiftShader 上太慢，调低 `monolith.frag` 步进次数至 34 仍挂死；又怀疑 Google Fonts 代理卡住，`curl` 实测返回 `HTTP/2 200`。最后查看后台 Vite dev server 日志 `Ti3fyYw7.log`，看到满屏 `[vite] (client) page reload .taste-skill/chrome-consistency/run-.../Default/Extensions/.../popup.html`——Chrome 启动后不断向 profile 写入扩展 HTML，触发 Vite 文件监听器循环整页刷新，持续打断 CDP 求值。
- **方案与取舍**：将临时浏览器 profile 移到项目目录外的 `/tmp/ironside-chrome-*` 并清理 `apps/web/.taste-skill/chrome-*`，同时在生产 `pnpm run preview` 上执行重型门禁。
- **怎么修与验证到哪一步**：迁移 `--profile` 至 `/tmp/` 并切至生产预览后，`check.mjs`、`shoot.mjs`、`perf.mjs`、`gate.mjs` 均正常退出。未闭合点：尚未把 `.taste-skill/` 写入 `vite.config.ts` 的 `server.watch.ignored`，其他人沿用默认路径仍会复发。
- 📎 excerpt: [evidence.gz](./evidence.gz) → WEB-02

---

<a id="web-03"></a>

### WEB-03 · Vite 8 `command-lock` 拦截双 dev 进程，单文件改目录致常驻 dev 进程 500，`i18next` v27 移除 `initImmediate`

`batch` 2026-12-15 · `severity` 中 · `status` 已修 · `source` `magent/01a27856`（export:9390-9400,10016-10045）· `magent/01a27888`（export:9434-9448；Original line 397–420）

- **怎么出现**：① 在已有用户开发进程占用 `http://localhost:5173/` 时，两场前端会话尝试另起 `pnpm exec vite --port 4173` 均静默失败；② 在 `01a27856` 把 `src/pages/docs/catalog.ts` 重构为同名目录 `src/pages/docs/catalog/{types,en,zh,index}.ts` 后，去探测原有 `5173` 进程直接返回 HTTP `500`（`{"status":500,"unhandled":true,"message":"HTTPError"}`）；③ 同会话按旧版记忆给 `i18next` v27.2.12 传 `initImmediate: false`，触发 `tsc --noEmit` 报错 `TS2769`；④ `01a27888` 的 E2E 脚本在 `chrome.kill("SIGTERM")` 后立刻 `fs.rmSync(userDataDir)` 触发 `ENOTEMPTY`。
- **怎么定位**：读取 Vite 后台日志发现 Vite `8.4.2` 新增 `vite:command-lock` 插件，检测到同项目运行中 dev 进程即拒绝启动并提示传 `--bypass-lock`；单文件改为同名目录后旧进程模块图无法热恢复；`i18next` v27 已将 `initImmediate` 更名为 `initAsync`；Chrome 收到 SIGTERM 后尚未释放 profile 目录句柄。
- **方案与取舍**：不强杀用户 `5173` 进程，改用 `pnpm exec vite --bypass-lock --host 127.0.0.1 --port 4173 --strictPort` 启动隔离验证实例并提醒用户重启旧进程；`i18next` 改传 `initAsync: false`；`chrome.kill` 后等待退出（延迟 400ms）再删临时目录。
- **怎么修与验证到哪一步**：隔离端口 `4173` 上 `/`、`/docs`、`/docs/backends` 均返回 HTTP 200，`tsc --noEmit`、11 项 `vitest` 单测与 `vite build` 全部通过。
- 📎 excerpt: [evidence.gz](./evidence.gz) → WEB-03

---

<a id="web-04"></a>

### WEB-04 · 分段控件全向 `inset` 致相邻热区重叠、375px 抽屉同行折行，透明白钢 `favicon.svg` 在浅色标签页隐身

`batch` 2026-12-15 · `severity` 中 · `status` 部分修复 · `source` `magent/01a27856`（export:10286-10296,10512-10520；Original line 245, 271, 283）· `magent/01a27888`（export:7666-7682,8614-8622；Original line 284–303, 361）

- **怎么出现**：① 按扩展 44px 触摸热区规范给 `.iron-seg__btn::after` 写了全向负偏移 `inset: min(0px, (100% - 44px) / 2)`，30×30px 紧挨的分段按钮左右各溢出 7px 覆盖相邻按钮；② 375px 移动端侧滑抽屉自动化断言 `overflowX: false` 全绿，但目视截图发现"外观主题"标签与三段带文字开关同行挤压折行；③ `export_variants.py --web-icons` 基于暗底图标生成的 `favicon.svg` 为透明底 + `#EFF0F1` 浅白钢梁（还带双层嵌套 `<title>`），在浅色浏览器标签页几乎隐身，且随后用光学减细白版覆写 SVG 时旧 PNG 未同步重渲。
- **怎么定位与修**：把 `.iron-seg__btn::after` 拆成仅纵向扩展 `inset-block: min(0px, (100% - 44px) / 2); inset-inline: 0;`（仅独立按钮 `.iron-hit::after` 保留双向扩展）；移动端抽屉改为上下堆叠 `flex-col gap-2` + 满宽等分；`web-icons/favicon.svg` 改用深炭钢圆角瓦片底 `#181A1D`（另单独提供 `@media (prefers-color-scheme: dark)` 透明自适应变体）并重生成 `.ico` 与光学减细白版 PNG。
- **验证到哪一步**：上述三处 UI 与图标问题均已修复并经截图目检确认；仍留两处未闭合决策——官网全站 `--primary`（亮 `#DB1800` / 暗 `#FF461C`）与品牌锈橙 `--brand-rust`（亮 `#C84B1F` / 暗 `#E05A2B`）色差并存未统一，且 `apps/web/src/pages/home/bakends/` 拼写错误目录仍未重命名。
- 📎 excerpt: [evidence.gz](./evidence.gz) → WEB-04
