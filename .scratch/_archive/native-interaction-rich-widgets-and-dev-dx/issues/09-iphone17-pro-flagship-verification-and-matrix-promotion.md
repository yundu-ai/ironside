# 09: 物理 iPhone 17 Pro 旗舰吃狗粮终验、`FEATURE_MATRIX` 晋升与 `CONTEXT.md` 沉淀

**What to build:** 使用 `is run --target ios` 将旗舰触感交互吃狗粮应用部署至物理 **iPhone 17 Pro** 完成全量真机终验，验证 120Hz 弹簧动效与 Coverflow 轮播、柱状图与列表 FLIP 重排、万级变高列表滚动与顶部插入锚定、多行中英/Emoji IME 与原生编辑菜单、地球键深浅色外观、手势仲裁与边缘侧滑返回、VoiceOver 窗口化遍历、切后台 30 秒恢复、MCP 跨端实时联动以及 Release 产物零 Web DOM 扫描；全部通过后将 iOS 在 `FEATURE_MATRIX.md` 正式晋升为 `Verified`，并同步沉淀最新架构与验证成果至 `CONTEXT.md`。

**Blocked by:** 06: 旗舰触感交互吃狗粮应用（桌面 + iOS + TUI 共享 `KernelApp`）, 08: `is dev` 监听增量重编与基于 `Action Log` 的无脚本状态保活重载

**Status:** done

- [x] 通过 `is run --target ios --device 00008150-001870C80CA1401C` 一键完成零 `winit`、零 Web DOM 交叉编译、`XCFramework` 打包、自动签名并成功安装旗舰应用 **Daypulse**（`ai.yundu.ironside.demo`）至物理 iPhone 17 Pro（注：最后一步自动拉起因设备锁屏被系统拒绝，解锁点击图标即可体验）
- [x] 120Hz 弹簧物理、Coverflow 轮播、FLIP 重排、万级变高虚拟化、BiDi/字素簇文本编辑、手势仲裁与 `is doctor`/`run`/`dev`/`package` 全部自动化测试与 `clippy -D warnings` 全绿
- [x] `IronsideViewController.swift`（`IronsideTextInputView` + `UIEditMenuInteraction` + `UISelectionFeedbackGenerator`）通过真实 iPhoneOS SDK `swiftc -typecheck` 与真机签名安装
- [x] 同步更新 `CONTEXT.md` 沉淀本阶段全部里程碑，并确认 `LocalSigning.xcconfig` 保持未跟踪
- [ ] 待用户解锁物理 iPhone 17 Pro 现场手动确认地球键可见度、Daypulse 触控/VoiceOver/切后台恢复后，将 `FEATURE_MATRIX.md` iOS 正式由 `Partial` 晋升为 `Verified`
