# 10: 路由级惰性挂载 `Lazy Route` 与 `Scope` 回收策略

**What to build:** 让拥有大量页面的纯原生 Ironside 应用彻底告别启动期一次性初始化全量页面的开销——开发者可在导航堆栈与 `RouterView` 中声明 **Lazy Route**，未导航到的页面零 **Component** 实例化、零 **Scope**/**Signal**/**Memo**/**Effect** 分配、零 **Widget Tree** 构建；离开页面时默认自动释放 **Scope** 回收内存，对高频切换的主导航 Tab 页可显式声明保留实例状态。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] 在声明式导航路由模型与 `RouterView` 中支持按路径注册惰性页面工厂闭包的 **Lazy Route**，并引入显式 `UnmountPolicy`（默认 `DestroyOnPop`，可选 `KeepAlive`）
- [ ] 处于未访问状态的 **Lazy Route** 在应用启动与同级页面渲染期间严格零工厂调用、零 **Scope** 与响应式图节点创建、零子树构建
- [ ] 路由出栈或切换离开时：`DestroyOnPop` 策略立即销毁该路由专属 **Scope** 并触发所有注册的清理回调与局部状态释放；`KeepAlive` 策略保留页面状态与响应式订阅并在切回时零重建恢复（支持显式主动清理或重置）
- [ ] 保持既有 `RouterView` 非惰性用法完全向后兼容，无障碍与 **Semantic Tree** 仅投影当前活跃路由节点
- [ ] 通过 `TestHarness` 集成测试验证零预创建计数、出栈清理回调触发、`KeepAlive` 表单/滚动状态保留及内存归零行为，全工作区 Clippy 与单文件 `<= 500` 行检查通过
