---
name: web-architecture
description: 前端应用（apps/web/）目录分层、职责领域子目录收敛、文件命名规范（禁止 A/A-B 重复目录前缀）、SSR 边界与门禁约定。在修改或新增前端 TypeScript/React 代码时遵守。
---

# 前端架构与文件命名规范（`apps/web/`）

## 1. 目录职责分层与领域子目录

```txt
apps/web/src/
├── routes/                         # TanStack Start 文件路由（仅做 validateSearch / loader / beforeLoad 与挂载页面入口）
├── pages/<domain>/                 # 按业务领域组织的页面视图（主入口统一为 page.tsx，子职责收敛进子目录） 
```

## 2. 文件命名规范（`A/B` 原则，严禁 `A/A-B` 路径重复）

文件夹名称已经确立了集合与领域的命名空间，内部文件名**严禁重复父目录前缀**，同时同目录内有共同前缀或同一子职责的多文件模块应收敛为子目录：

1. **页面主入口统一为 `page.tsx`**：
   - 每个 `src/pages/<domain>/` 目录下的页面入口组件统一命名为 `page.tsx`（配套页面级测试为 `page.test.ts` 或 `pages.test.ts`）。
   - 正例：`pages/admin/page.tsx`、`pages/catalog-sync/page.tsx`、`pages/models/page.tsx`、`pages/public/page.tsx`。
   - 反例（严禁）：`pages/admin/admin-page.tsx`、`pages/catalog-sync/catalog-sync-groups-page.tsx`、`pages/public/public-site.tsx`。
2. **领域子模块去父目录前缀，多文件集合归入子目录**：
   - 子文件只描述其在当前目录上下文中的角色或子概念，不重复父目录名，也不要滥用无意义的 `index.ts` 桶文件（Barrel File）。
   - 测试文件与对应实现文件同级伴生（`<name>.ts` + `<name>.test.ts`），不要散落在父目录顶层，也不要为单个文件加伴生测试而单独套一层空壳目录。
3. **单文件行数硬红线（严格 ≤ 500 行，最高级别规则）**：
   - 严禁任何组件、工具或测试文件超过 500 行；超过时必须按高内聚、低耦合职责立即拆分为同目录子模块或归入职责子目录（详见 `file-size-and-modularity.md`）。
4. **Base UI `Select` 对齐契约（`UI-07` / `UI-17`）**：
   - `@yundu/ui/base/select` 保留 `alignItemWithTrigger={true}`、`outline-1 -outline-offset-1`、`min-w-(--anchor-width) w-max` 与 `SelectPrimitive.List` 的 `p-1`（`SelectGroup` 不再叠加 `p-1`），两侧文字偏移锁定 `12px`（Trigger `1px border + pl-2.75` = List `p-1` + Item `pl-2`），调用方无需额外补丁。
   - 严禁在调用处覆写 `SelectTrigger` / `SelectItem` 的 `pl-*` / `px-*` 或给 `SelectContent` 加盒模型 `border`。
 
## 4. React Compiler 与 React 19 编码约定（`UI-04` / `UI-18`）

三个前端应用均在 `vite.config.ts` 中通过 `reactCompilerPreset()` 启用 `babel-plugin-react-compiler@1.0.0`：

1. **手动 memoization 取舍准则**：
   - 新代码默认交由 React Compiler 自动优化，省略 `useMemo`、`useCallback` 与 `React.memo`。
   - 显式保留手动 memoization 的三类明确边界：① 管理外部/GPU 副作用资源并与 `useEffect` 清理配对的值（如 Three.js `BoxGeometry`/`MeshBasicMaterial`/`CanvasTexture`）；② 传给通用子库 `render prop` 且在高频视口变化中重跑的卡片边界（如 `CanvasStage` 的 `NodeCard`）；③ 对外导出的自定义 Hook 返回函数契约（如 `usePublicCatalog().reload`）。
   - `useEffect` 内读取外部回调或最新状态优先使用 React 19 `useEffectEvent`，将回调移出依赖数组。
2. **React Compiler 1.0 零 bailout 写法边界**：
   - 组件与 Hook 内部避免 `try/finally` 与无 `catch` 的 `try`（改用 `try/catch` 后复位或 `.finally()` 链）。
   - 避免在 `try` 块内部直接写三元 `?:`、逻辑 `&&`/`||`、空值合并 `??`、可选链 `?.` 或直接 `throw`（将入参准备与前置校验移到 `try` 之前，或拆到模块级纯函数）。
   - 动态 `import(...)` 提取为模块顶层加载函数（如 `const loadSidebarFrame = () => import("./sidebar-frame")`），不在组件体或 `useEffect` 内联调用。
   - 禁止在 `useFrame`/回调中直接改写 `useMemo` 返回对象的属性，改经 `useRef` 持有可变句柄。
3. **状态同步与数据拉取约定**：
   - 挂载后同步读取 `localStorage`/`sessionStorage` 统一使用 `useSyncExternalStore` 提供服务端快照；受控 prop 变化重置表单采用 render 期 `prevProp` 比对或父组件 `key`，避免 `useEffect` 内同步 `setState`。
   - 高密度目录/列表搜索使用 `useDeferredValue` 配合 `startTransition` 更新 URL search，长列表卡片按需启用 `[content-visibility:auto]`。
   - `apps/agents` 中 SSE revision 增量刷新与首次加载必须收敛为单 `useEffect` 并通过 `lib/revision-sync.ts` 的 `classifyRevisionSync` 判定，避免切换工作区或筛选条件时双发请求；多图/多输出异步处理一律使用 `Promise.all` 并行执行。

## 5. 提交前必跑门禁

在仓库根目录直接执行 **`make gate-fe`**（底层 `pnpm gate:frontend`，与 `web`/`canvas`/`agents`/`db`/`status-monitor` CI 1:1 对齐），完整包含：

- `pnpm exec oxlint`（**全仓**扫描，修改 `apps/agents` / `apps/db` / `packages/*` / 测试文件也必须过全仓 lint）
- `pnpm exec oxfmt --check apps ` 
- 修改任意 `package.json` 或 `pnpm-workspace.yaml` 时必须同步更新并提交 `pnpm-lock.yaml`（CI 使用 `pnpm install --frozen-lockfile`）
