# 04: 真实视口同步、高频输入事件合并与 `.native()` 控件防光标回跳

**What to build:** 打通移动端真实设备环境与交互的双向闭环。客户端在握手及环境变化时上报 `ViewportMetrics`（逻辑宽高、Scale/DPI、SafeArea、平台标识、系统亮/暗主题、Dynamic Type `font_scale` 与 Reduce Motion），宿主机据此执行真实移动端尺寸布局并为可折行文本下发显式文本盒宽；客户端将高频连续输入（指针移动、滚动增量、逐帧键盘高度插值）按帧合并后上行，并支持中文 **IME** 预编辑与提交；6 类 `.native()` 原生控件在宿主机与客户端之间双向同步，结合修订号回环去重守卫确保网络 RTT 下连续打字不会出现光标回跳，同时保证来自远端 `Action`（例如 AI Agent 经 MCP 触发）的更高 `Revision` 状态修改能准确同步覆写至客户端控件。

**Blocked by:** 01: 最小端到端 Remote `RenderScene` 握手与帧推送闭环

**Status:** resolved

- [x] 客户端上报 `ViewportMetrics` 变更（横竖屏尺寸、SafeArea、亮/暗主题、`font_scale`、Reduce Motion）后，宿主机按新指标重新布局并推送匹配的新 `RenderScene`，可折行文本均携带显式盒宽
- [x] 客户端侧对高频连续指针移动、滚动增量与软键盘高度变化执行每帧合并（coalescing）上行，避免网络队列积压
- [x] 指针点击、拖拽、软键盘 **IME** 预编辑/提交均能驱动宿主机 `Runtime` 与 `Agent Kernel` 推进状态并回推更新后的场景帧
- [x] 6 类 `.native()` 控件（`TextInput`、`NumberInput`、`TextArea`、`DatePicker`、`Select`、`Switch`）状态与事件双向闭环跑通
- [x] 模拟网络 RTT 下客户端连续编辑 `.native()` 文本控件时，`sync_revision` 守卫忽略过期的回环更新（零光标回跳）；当远端 `Action` 推进更高 `Revision` 修改控件值时，客户端能正确接收并更新且遵守 `EditLease` 约束
