# 01: 签名安装与启动

**What to build:** 让用户在物理 iPhone 上从主屏幕直接进入可操作的 Daypulse，并让每轮验收都能从同一合成初态开始。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

关联 iOS 专项规格用户故事 1、2、3、4、25、26。遵循 ADR-0025、0046、0047、0049。

- [ ] 从仓内源码构建签名 Release，编入并显式选择 Daypulse，使用 UIKit 与 CAMetalLayer。保留精简库和宿主自定义工厂，绑定由现有生成器维护。无需公开发包。
- [ ] 沿用七端验收工单 02，采集前固定清单摘要、版本、提交、签名产物摘要、机型、iOS 版本、架构、后端、构建模式、必测场景版本、已知降级与已有预算。缺预算明确标记。
- [ ] 在真机安装并脱离调试器，从主屏幕图标启动，无需参数或远程进程。Today 可滚动，加号可打开 New session。禁止通过发布包调试后门准备状态。
- [ ] 用独立测试配置清数据或还原干净安装快照，重复验证本周 515 分钟、无筛选 Activity log 10,000 条、标题为空、类别 Reading。排除底栏固定的 10k 标签。
- [ ] 负例覆盖指定工厂缺失和空根节点。启动须明确失败并能定位原因，不能进入其他示例或显示空窗口后报告成功。
- [ ] 保存脱敏的安装、启动和重置步骤及实际观测。后续真机运行沿用清单与配置，逐次关联唯一标识、时间、方法、观测及附件摘要。产物变更后重新冻结并复测。缺设备时安装与启动保持待验。

## Comments

- 2026-12-31：修复 `platform-shells/ios/Package.swift` 中 `CIronsideBridge` 与 `IronsideShell` 的 SwiftPM `overlapping sources`（拆出 `platform-shells/ios/CIronsideBridge/{include/IronsideBridge.h,shim.c}`）；通过 `bash platform-shells/scripts/build-ios.sh --device --release --flagship` + `xcodebuild -configuration Release -xcconfig platform-shells/ios/LocalSigning.xcconfig` 完成签名构建（`14M`，Mach-O SHA-256 `57c4ef96852785f57a5b3faa388d6ee7c467f033ef5a73bd89cefad0f08b9fce`，`otool -L` 零 `WebKit`/`JavaScriptCore`，`nm` 零 `ironside_preview_`）；已通过 `xcrun devicectl device install app` 与 `process launch` 在物理 iPhone 17 Pro (`iPhone18,1`, iOS 27.2.1, `00008150-001870C80CA1401C`) 安装并冷启动成功。- 2026-12-31（物理 iPhone 17 Pro 实机 6/6 E2E 自测）：同步修复 `CIronsideBridge/include/IronsideBridge.h` 在 Debug 下引入 `IronsidePreviewBridge.h`，通过真实 Xcode Debug 编签安装并以 `IRONSIDE_IOS_SELFTEST=1` 在物理 iPhone 17 Pro（iOS `27.2.1`，PID `4883`）实跑通过 **6/6（`passed=6 failed=0`）**：`stage1_metal_surface`（`app_state=2, safe_area_top=62.0`）、`stage2_native_controls_mount`（`visible=true, json_len=1675`）、`stage3_chinese_pinyin_ime`（`marked=true, commit_cleared=true, bg_cleared=true`）、`stage4_voiceover_a11y_tree`（`nodes=17, has_semantic_keys=true`）、`stage5_native_os_capabilities`（`wifi / iOS 27.2.1 / keychain_roundtrip=true`）、`stage6_background_3s_foreground_resume`（`bg_state=3 -> resumed_state=2`）。测试完成后已重新编译安装干净 **Release** Daypulse 回设备。注：`xctrace` 因 CoreDevice 隧道未在 Xcode 窗口激活仍显示 `Devices Offline`，后续打开 Xcode 窗口即可直接录 `xctrace` 轨迹。
