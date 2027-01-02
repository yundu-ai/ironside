# 11: 升级六大原生平台真实可分发打包与签名流水线

**What to build:** 将应用打包 CLI 从“输出目录骨架与手工步骤说明”升级为覆盖六大原生平台的真实可分发构建与打包流水线：桌面三端直接产出带图标、URL Scheme 注册与签名/公证挂接的可安装分发包，移动与鸿蒙三端对接标准化构建产物校验流程，且每一类最终发行产物均强制通过生产零 Web DOM/WebView 与零 Debug 残留审计。

**Blocked by:** 01 (`01-wasm-debug-host-isolation-and-zero-web-dom-gate`), 02 (`02-desktop-native-dialogs-notifications-and-preferences`), 03 (`03-linux-tray-menu-multimodal-clipboard-and-dnd`), 09 (`09-ios-120hz-metal-host-xcframework-and-simulator-device-e2e`), 10 (`10-android-ndk-gradle-build-and-emulator-e2e`)

**Status:** resolved

- [x] macOS 打包目标产出完整 `.app` Bundle（自动生成或嵌入 `.icns` 图标与隐私权限配置）、可选 Universal Binary 合并、`codesign` / `notarytool` 签名公证挂接及 `.dmg` 分发镜像生成
- [x] Windows 打包目标产出包含应用图标、开始菜单快捷方式、卸载注册与自定义 URL Scheme 协议绑定的完整 `.msi`（WiX v4）或原生安装器，并提供 Authenticode 签名挂接点
- [x] Linux 打包目标产出包含依赖收集、图标与 `.desktop` 注册的可直接运行 `.AppImage` 与标准 `.deb` 安装包
- [x] iOS / Android / HarmonyOS 打包目标统一对接 `XCFramework`、`AAR`/`APK` 与 `HAR`/`HAP` 构建校验工作流，并对全部六端输出产物自动执行零 `ironside-debug` 与零 Web DOM / 零 WebView 残留审计
- [x] 在对应原生 CI Runner 上通过打包干跑与真实产物结构校验测试，单文件 ≤ 500 行
