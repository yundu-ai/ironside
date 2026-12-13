# 01: 统一 AppController 7 动作状态机与无头前后台恢复闭环

**What to build:** 实现面向所有外部原生应用壳的统一生命周期控制器 **AppController**（收口启动、绑定画布、通知尺寸与倍率、渲染一帧、切后台释放画布、切前台恢复等受控动作），并用无头离屏画布验证完整前后台切换不丢 **Signal** 状态与乱序回调防崩溃。

**Blocked by:** POC-3 `02: 桌面字体测量器与 GPU 文字离屏绘制`、POC-3 `03: Surface 生命周期恢复与高分屏倍率缩放`

**Status:** ready-for-agent

- [ ] 实现 **AppController** 封装 **Runtime**、**Layout Tree**、**SceneBuilder** 与 **GPU Renderer**，状态机清晰区分未初始化、已启动无画布、活跃渲染与后台暂停态
- [ ] 暴露 7 个受控动作：`start`、`attach_surface`、`resize`、`on_touch`、`on_key`、`render_frame`、`detach_surface` / `resume_surface`
- [ ] 切后台调用 `detach_surface` 时安全释放渲染目标与交换链资源，同时完整保留 **Widget Tree** 与全部 **Signal** 状态；切前台重建画布后立即全量重绘恢复画面
- [ ] 对非法或乱序宿主调用（未绑画布请求渲染、重复释放、重复绑定新画布）具备确定安全处理或明确错误返回，绝不 panic
- [ ] 无头离屏集成测试覆盖：首帧渲染像素断言、旋转与倍率变更重布局、切后台释放后切前台恢复且状态完整保留、乱序回调防御
