# 11: `LazyAsset` 视口异步解码、LRU 纹理内存预算与 `on_memory_warning` 回收

**What to build:** 让图文与媒体密集型纯原生应用在保持高帧率的同时严控冷启动耗时与移动端常驻显存——位图与重型 **VectorGraphic** 通过 `LazyAsset` 句柄按需声明，组件在视口外时不消耗解码 CPU 与 GPU 纹理内存，首次进入视口或目标路由挂载时后台异步解码并安全回到 UI 线程上屏，受可配置 LRU 纹理预算与系统内存告警自动回收约束，同时预留 iOS On-Demand Resources / Android Play Asset Delivery 只读资源包加载接缝。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] 在引擎与渲染资产层提供 `LazyAsset` 句柄与状态机（未加载 / 解码中 / 已就绪 / 已回收 / 失败），支持位图与重型 **VectorGraphic** 资产按需注册，并在组件首次进入可见视口或目标路由挂载时触发后台异步解码（不阻塞 UI 线程）后经 UI 通道提交纹理上传
- [ ] 为解码资产建立可配置字节上限的 LRU 纹理预算控制器，当新增纹理超出预算或收到系统 `on_memory_warning` 回调时，自动释放不可见页面的解码位图与 GPU 纹理并保留轻量句柄，页面重新进入视口时无缝按需重建
- [ ] 定义平台无关的只读按需资源包加载接缝（带确定性内存实现用于离线测试），为 iOS On-Demand Resources 与 Android Play Asset Delivery 预留清晰接入点，并与 **Live Preview** 的远端按需资产拉取语义保持一致
- [ ] 通过 `TestHarness` 与无头 GPU/**Software Renderer** 集成测试验证：视口外零解码上传、滚动入屏后异步上屏呈现、超 LRU 预算与模拟 `on_memory_warning` 回收释放及重入视口自动重建；通过跨平台 Clippy 与单文件 `<= 500` 行检查
