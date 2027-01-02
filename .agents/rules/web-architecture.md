---
name: web-architecture
description: Ironside 官网与文档站（apps/web/）目录分层、文件命名规范（禁止 A/A-B 重复目录前缀）、单文件 ≤ 500 行红线、SSR 水合边界与前端质量门禁约定。修改或新增 apps/web/ 下 TypeScript/React 代码时遵守。
---

# Ironside 官网与文档站架构规范（`apps/web/`）

## 1. 技术栈与目录分层

`apps/web/` 是 Ironside 仓库内的独立前端应用（TanStack Start + React 19 + Vite 8 + Tailwind CSS v4 + Base UI + Zustand + i18next + Cloudflare Workers SSR）：

```text
apps/web/src/
├── routes/                         # TanStack Start 文件路由（仅做 head / loader 与挂载页面入口）
├── pages/<domain>/                 # 按页面领域组织的视图（主入口统一为 page.tsx，子职责收敛进子目录）
│   ├── home/                       # 官网首页分段模块与 WebGL 背景
│   └── docs/                       # 文档中心（page.tsx、reader.tsx 与 catalog/ 双语文档目录）
├── components/
│   ├── site/                       # 站点级通用导航、页脚与交互控件
│   ├── ui/                         # 基于 Base UI + Tailwind v4 的基础 UI 原语
│   └── shaders/                    # WebGL GLSL 着色器源码（.vert / .frag）
├── lib/                            # 纯工具与国际化配置（i18n/ 按领域拆分再汇总）
├── stores/                         # Zustand 持久化状态（主题与语言偏好）
└── styles/                         # 全局样式与 CSS 变量（app.css、controls.css）
```

## 2. 文件命名与模块化硬规范

文件夹名称已经确立了集合与领域的命名空间，内部文件名禁止重复父目录前缀，多文件子职责收敛进独立子目录：

1. **页面主入口统一为 `page.tsx`**：
   - 每个 `src/pages/<domain>/` 下的页面入口组件统一命名为 `page.tsx`（如 `pages/home/page.tsx`、`pages/docs/page.tsx`）。
2. **领域子模块去父目录前缀，伴生测试同级放置**：
   - 子文件只描述当前目录上下文中的角色（如 `pages/docs/catalog/{types,en-core,en-reference,zh-core,zh-reference,en,zh,index}.ts`、`locales/{en,zh-CN}/{common,home,docs}.json`）。
   - 单元测试与实现文件同级伴生（`<name>.test.ts`），校验中英文结构长度、文档 slug 与章节 ID 一致性以及状态存储行为。
3. **单文件行数硬红线（严格 ≤ 500 行）**：
   - `apps/web/src/**/*.{ts,tsx}` 中任意手写源文件严禁超过 500 行；当 `i18n` 文案或 `docs/catalog` 内容接近上限时，必须按功能域拆分为子模块再在汇总文件中导出。

## 3. 内容口径、SSR 水合与 React 19 编码约定

1. **单一真相源同步**：
   - 官网与文档站中的所有架构分层、Crate 清单、可发布包数量、示例命令、术语定义与 ADR 索引必须与仓库根目录 `.agents/rules/ironside-architecture.md`、`GLOSSARY.md`、`FEATURE_MATRIX.md` 及 Git 历史归档 ADR（`3856a9a`）保持一致。
   - 中英文资源（`src/locales/{en,zh-CN}/*.json` 与 `src/pages/docs/catalog/{en,zh}.ts`）保持严格结构对称，任何新增页面、段落或列表项必须双语同步并由单元测试守卫。
2. **SSR 与客户端水合边界**：
   - 仅浏览器可用状态（如 `localStorage` 中的主题/语言偏好、`matchMedia`、WebGL 上下文）在客户端挂载后通过 `useEffect` 与持久化 store 水合同步，配合 `routes/__root.tsx` 的首屏脚本消除闪烁，避免在 SSR 阶段访问 `window` 或 `document`。
   - 高密度目录/列表检索使用 `useDeferredValue` 保持输入流畅；表格行/列使用基于数据内容的稳定 React `key`，避免以数组下标作 `key`。
3. **依赖与导入规范**：
   - 遵循 `.oxlintrc.json` 规则：具名导入按字母排序，优先使用库导出的具名符号（如 `import { gsap } from "gsap"`），仅作类型使用的导入使用 `import type`。

## 4. 提交前必跑前端门禁

在仓库根目录直接运行一键门禁 `cargo gate:web`（支持 `--json` / `--dry-run`），或在 `apps/web/` 目录下执行以下全部检查，确保 **0 error、0 warning**（与 `.github/workflows/web.yml` 的 `web` Job 对齐，且 `cargo gate:web` 在其基础上额外执行本地 `oxlint`）：

```bash
# 推荐：仓库根目录一键执行
cargo gate:web

# 等价拆步命令：
cd apps/web
pnpm typecheck
pnpm test
pnpm build
pnpm exec oxlint
```

修改 `apps/web/package.json` 或 `apps/web/pnpm-workspace.yaml` 时必须同步更新并提交 `apps/web/pnpm-lock.yaml`（CI 使用 `pnpm install --frozen-lockfile`）。
