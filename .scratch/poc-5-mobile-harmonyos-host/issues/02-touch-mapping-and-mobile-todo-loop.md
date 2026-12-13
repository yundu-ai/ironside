# 02: 单指触摸映射与共享 Todo List 移动端无头闭环

**What to build:** 在 **AppController** 中打通单指触摸（按下 / 移动 / 抬起 / 取消）按 `scale_factor` 换算逻辑坐标并经 **Hit Test** 映射为 `PointerEvent`，以及软键盘输入路由；挂载零平台依赖的共享 Todo List 组件，在无头画布上完成完整移动端交互与后台恢复回归验证。

**Blocked by:** `01: 统一 AppController 7 动作状态机与无头前后台恢复闭环`、POC-6 `04: 共享 Todo List 组件、终端可交互示例与 POC-6 验收收尾`

**Status:** ready-for-agent

- [ ] 定义平台无关单指触摸阶段（`Down / Move / Up / Cancel`），将物理触控坐标换算为逻辑坐标并经 **Hit Test** 映射为 POC-1 的 `PointerEvent` 与焦点切换；取消阶段安全收尾不报错
- [ ] 接通 `on_key` 软键盘/外接键盘输入路由至当前聚焦 **Widget**
- [ ] 零改动挂载共享 Todo List 组件，通过 **AppController** 模拟完整移动端交互序列（点击输入框 → 软键盘输入待办并回车添加 → 单指点击勾选完成 → 切换筛选 → 旋转屏幕 → 切后台释放画布 → 切前台恢复），每步验证树状态与离屏像素输出一致
