# 11: Live Preview Fail-Loud 协议与开发机多视口共享内核拓扑

**What to build:** 让开发机端 **Preview Relay** 按每个连接的移动设备独立驱动无头 **AppController** 且共享同一 **KernelApp** 状态（不干扰开发机桌面窗口），并对任何未编入真实渲染接缝的客户端在握手阶段立即显式报错拒连。

**Blocked by:** 04 (诚实开发态热重载收口（Level 1 资产热载 + Action Log 保活重启）)

**Status:** done

关联规格用户故事 12、13、14、30，遵循 ADR-0042（按 ADR-0053 修订）与 ADR-0053。

- [x] 在 **Live Preview** 握手协议中增加客户端渲染能力声明；当移动端 **Preview Client** 未编入真实 `preview-client` 渲染接缝时，握手必须显式返回错误并阻断推流，端侧界面展示清晰错误原因，彻底移除静默丢弃远端场景或上报虚假 GPU 帧耗的占位分支。
- [x] 将开发机侧预览 IPC 桥接重构为「单一共享内核句柄 + 按连接设备标识维护独立无头 **AppController**」拓扑，每个设备按自身视口、DPI、安全区、系统亮暗模式与字号缩放独立布局并输出 **RenderScene**，保持开发机本地桌面窗口尺寸与渲染不受任何影响。
- [x] 在 iOS 真机闭环验收完成前，将 Android 与 HarmonyOS 预览客户端显式置于实验门控并在尝试连接时按 Fail-Loud 契约报错提示，移除丢弃远端场景参数的伪接线。
- [x] 通过自动化集成测试同时连接两台不同分辨率与亮暗模式的模拟 **Preview Client**，验证两端独立收到匹配各自视口的场景、共享同一业务 **Revision**、本地桌面视口未改变，且未声明渲染能力的客户端在握手期被明确拒绝。

## Comments

- 2026-12-30 已完成实施与复验：协议握手落地 `supports_remote_scene` Fail-Loud 与 Android/HarmonyOS 实验门控，开发机 `PreviewIpcBridge` 与 `examples/daypulse.rs` 接入按设备独立无头 `AppController` 共享内核拓扑且不覆写桌面窗口，通过 `preview`、`multi_viewport_preview` 与 `pipeline_wiring_and_preview_e2e`。
