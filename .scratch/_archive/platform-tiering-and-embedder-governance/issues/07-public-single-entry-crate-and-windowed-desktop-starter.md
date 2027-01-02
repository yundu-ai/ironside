# 07: 轻量单一公开入口包与可弹窗仓外桌面脚手架

**What to build:** 让首次接入的 Rust 开发者在仓库外空目录只需引入一个可发布的轻量公开入口包，通过 `is new` 生成的项目在 25 行以内代码即可弹出带默认无障碍能力的原生交互窗口并完成一次状态更新。

**Blocked by:** 02 (桌面默认开启 AccessKit 无障碍与浮层富文本一致测量), 06 (Tier 1/2/3 平台分级承诺、元数据单源校验与工作区清理)

**Status:** done

关联规格用户故事 2、3、7、30，遵循 ADR-0038、ADR-0043、ADR-0049 与 ADR-0052。

- [x] 在 Layer 5 交付轻量的可发布单一公开入口 crate，聚合已发布 Layer 1–4 能力、桌面默认窗口启动与无头 `KernelApp` 接入，严格满足五层单向依赖、零 `publish = false` 传递依赖以及按 **Platform Slice** 裁剪要求；`ironside-ui` 保持仓内展示与吃狗粮定位。
- [x] 更新 `is new` 脚手架的桌面与多端模板直接引用该可发布单一入口包：`minimal` 模板默认启动真实交互窗口并响应一次点击更新状态，`desktop-agent` 模板清晰提供可核验的无头 **Action** 与 **Semantic Tree** 观测，`six-platform` 桌面默认入口挂载同一业务视图并移除空函数与过期包名注释。
- [x] 在仓库外临时目录通过黑盒 `is new` 生成三个模板工程，使用本地候选源（发版后使用公开索引，禁用路径覆盖）完成编译并验证窗口首屏渲染、默认 AccessKit 树导出及一次可观察状态变更。
- [x] 同步更新稳定度契约、快速开始说明与发版干跑校验，确保 `cargo publish --workspace --dry-run` 与元数据单源一致性脚本全部通过。

## Comments

- 2026-12-30 已完成实施与复验：交付可发布 Layer-5 单一公开入口 `crates/ironside`（默认 AccessKit、`Platform Slice` 裁剪、零 `publish = false` 依赖），`is new` 三模板通过仓外本地候选源编译/测试/运行与全工作区 17 包 `cargo publish --workspace --dry-run`（公网 `crates.io` 正式发包待发版凭证）。
