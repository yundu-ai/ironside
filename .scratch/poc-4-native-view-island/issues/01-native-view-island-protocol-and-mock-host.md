# 01: Native View Island 统一协议、生命周期联动与 Mock 宿主契约闭环

**What to build:** 确立声明式 **Native View Island**（首批支持原生单行文本输入框）与 `NativeViewHost` 宿主协议，使原生视图的创建、跟随 **Computed Geometry** 同步坐标、与 **Signal** 双向防回环同步以及随 **Widget** 卸载销毁完整打通，并通过内存 Mock 宿主实现全自动契约测试。

**Blocked by:** POC-3 `04: 桌面 WinitHost 窗口、按需重绘与共享 Todo List 桌面闭环`

**Status:** ready-for-agent

- [ ] 组件与平台边界定义受控的 **Native View Island** 声明与 `NativeViewHost` 协议（创建、更新坐标尺寸、同步属性、主动失焦、销毁），组件不持有平台原生句柄
- [ ] **Native View Island** 正常参与 Flex / Stack 布局，每次布局更新（含窗口 Resize 与动态兄弟变更）均将其 **Computed Geometry** 同步给 `NativeViewHost`
- [ ] 打通双向状态同步：原生输入框回调写入绑定 **Signal** / **WriteSignal** 驱动 GPU 侧界面更新；Rust 侧修改同一 **Signal** 时回写原生输入框，仅值变化时回写以阻断同步回环
- [ ] 组件因条件隐藏或父子树移除而卸载时，`NativeViewHost` 立即收到销毁通知且不再触发残留回调
- [ ] 基于内存 Mock 宿主的集成测试覆盖：挂载创建、布局变化几何同步、双向同步无回环、级联卸载销毁
