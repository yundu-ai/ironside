# 05: iPhone 17 Pro 真机 120Hz 验收闭环与能力矩阵升级

**What to build:** 在真实 iPhone 17 Pro 上完成端到端签名部署与 6 项真机生产验收清单，修复真机实测暴露的边界问题，并在全部验收通过后将能力矩阵中 iOS 状态由 `Scaffold` 正式升级为 `Verified`。

**Blocked by:** 01: 生产构建零 Web DOM 守卫与纯原生六端口径对齐, 04: 开箱即用 Xcode 工程生成与 iOS 模拟器端到端冒烟验证

**Status:** ready-for-agent

- [ ] 在 iPhone 17 Pro 真机成功签名安装启动，`CAMetalLayer` 首帧渲染清晰，无 sRGB 暗边、无 3x 模糊、无灵动岛或底部指示条遮挡
- [ ] Instruments / Metal 实测滚动与动画触发 120Hz ProMotion，静态界面无无意义满载耗电
- [ ] 单指/多指触摸、惯性滚动、中文拼音软键盘 IME 预编辑与提交、软键盘弹起避让下点击命中 1:1 精准
- [ ] 开启 iOS VoiceOver 可遍历 **Semantic Tree** 节点并双击触发对应 **Action**
- [ ] 锁屏、切后台 30 秒再切回前台、横竖屏旋转均零崩溃，后台 **Agent Kernel** 异步更新正常唤醒主线程重绘
- [ ] 上述 5 项全部实测通过后，更新能力矩阵将 iOS 状态升级为 `Verified` 并记录验证证据
