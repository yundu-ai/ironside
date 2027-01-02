# 04: 鸿蒙 HAR 经 ohpm 分发

**What to build:** 让外部鸿蒙工程不必拷贝源码即可接入 Ironside：`@ironside/shell` HAR 具备可发布 ohpm 元数据与库/绑定声明，经 ohpm 拉取后在干净 ArkUI 工程中即可构建并运行；生产产物继续保持零 ArkWeb 且不含动态代码下发。

**Blocked by:** 03（鸿蒙主嵌入改为 ArkUI NodeContent/ContentSlot 节点挂载）

**Status:** ready-for-human

**Completion:** partial（本地 HAR/ohpm 依赖消费闭环、示例 entry 与六端模板已实证；公开 ohpm registry 发布仍待发布凭据）

关联 ADR-0048 决策 3、5。保持 ADR-0038 生产零残留与 ADR-0042 开发态隔离约束。

- [x] `@ironside/shell` HAR 具备可发布 ohpm 元数据与本地库/绑定声明，在干净 ArkUI 工程中经 `ohpm install`（或本地 ohpm 包）拉取后可完成 hvigor 构建并启动。
- [x] 工程内本地文件拷贝引用被 ohpm 依赖取代，示例工程与六端模板同步更新且构建通过（示例 `entry` 改用 `file:../vendor/ironside.har`；`is new --template six-platform` 生成 `harmonyos/` ArkUI 工程与 HAR 暂存/构建脚本，干净临时工程 ohpm 安装与 hvigor 构建均通过）。
- [x] 发布产物审计零 ArkWeb / DOM、Release HAP 不含调试 Preview Host/Client、自测或热补丁实现，且不包含生产动态包下发机制（宿主保留通用 `registerPreviewHooks`/`ironside-dev://` 开发态接缝，非 Release debug 源集实现）。

## 验证记录

- `hvigorw assembleHar` 产出 `ironside.har`（ohpm 可分发的 package 结构），包含预编译 `libs/arm64-v8a/{libironside_ui.so,libironside_napi.so,libc++_shared.so}` 与类型声明，不含 C/C++ 源需外部重编；`ohpm prepublish @ironside/shell 0.6.0 succeed`。
- 干净 ArkUI 工程 `/tmp/ironside-clean-arkui` 通过本地 `.tgz`（`ohpm install --all`）安装 `@ironside/shell`，页面 `import { IronsideHostView } from '@ironside/shell'` 后 `hvigorw assembleHap` `BUILD SUCCESSFUL`；产物 HAP 含两个 native 库且 SHA-256 与 HAR 一致。
- 示例工程 `assembleHar`/`assembleHap` `BUILD SUCCESSFUL`；HAR 与 HAP 无 `.html/.css/.js/.wasm`，零 `IronsidePreviewHost`/热补丁/Debug 残留。
- 说明：本机 ohpm 6.1.2.268 无 `pack` 子命令，使用 `hvigorw assembleHar` 生成的 `.har` 官方分发格式验证；HAR 当前仅 `arm64-v8a`。未向公开 ohpm registry 发布（待账号/凭据与发版冻结）。
- 2026-12-31 本地 HAR/ohpm 消费闭环收口（ohpm 6.1.2.285 / hvigor 6.24.4）：
  - `bash platform-shells/scripts/build-harmonyos.sh --all --device --release`（PATH 含 DevEco `tools/hvigor/bin`、`tools/ohpm/bin`、`tools/node/bin`、`sdk/default/openharmony/toolchains`）依次完成 Rust `libironside_ui.so`、`hvigorw assembleHar --mode module -p module=ironside@default`、归一化时间戳重打包并暂存 `platform-shells/harmonyos/vendor/ironside.har`、`ohpm install --all`、`hvigorw assembleHap --mode module -p module=entry@default`，`BUILD SUCCESSFUL`；`--hap` 重复构建两次 HAR SHA-256 均为 `e726b122f460146ab0c02bfea230414deb9a270646707a0cb0803c8187688157` 且 `entry/oh-package-lock.json5` 不抖动；`--skip-hvigor` 仍只构建并落盘 Rust `.so`。`vendor/ironside.har` 被 `*.har` 忽略，回归脚本自动重建；无需也不提交二进制 HAR。删除 `oh_modules`、`.hvigor`、`.cache`、`build` 与 `vendor/ironside.har` 模拟干净检出后重跑仍 `BUILD SUCCESSFUL`（脚本会先补齐 `ironside/oh_modules/libironside_napi.so` 本地类型链接再装配 HAR），HAR SHA 与 `entry/oh-package-lock.json5` 均保持不变。
  - 示例 `entry/oh-package.json5` 已改为 `"@ironside/shell": "file:../vendor/ironside.har"`（无工作区本地模块 `file:../ironside`），`entry-default-signed.hap` 含 `libs/arm64-v8a/{libironside_ui.so,libironside_napi.so,libc++_shared.so}`，三个 `.so` SHA-256 与 HAR 内一致；HAP/HAR 无 `.html/.css/.js/.wasm`、无 `IronsidePreviewHost/IronsidePreviewClient/IronsideDeviceSelfTest` 残留；`ohpm prepublish ironside.har` 通过（仅提示 HAR 含 ArkTS 源文件）。`cargo tree` 审计保持零 `winit`/零 Web DOM/ArkWeb。
  - 干净临时工程 `/var/folders/f2/q461y29d7h3d5gqnmzy32dt00000gn/T/deveco/six-platform-ohpm-verify-final/demo-six`：`target/debug/is --json new demo-six --template six-platform` 生成 `harmonyos/` ArkUI 工程与 `scripts/stage-shell-har.sh` / `scripts/build-hap.sh`；`bash harmonyos/scripts/build-hap.sh <ironside.har>` 完成 stage + `ohpm install --all` + `hvigorw assembleHap --mode module -p module=entry@default -p buildMode=release` `BUILD SUCCESSFUL`（12,289,040 B unsigned HAP），HAP 含 `libs/arm64-v8a/{libironside_ui.so,libironside_napi.so,libc++_shared.so}` 且 SHA-256 与该 HAR 一致，零 ArkWeb/DOM/Preview 残留；`build-hap.sh` 复用已暂存 HAR 重复构建亦通过。
  - `cargo test -p ironside-cli --locked scaffold` 与 `cargo test -p ironside-cli --locked --test new_scaffold` 全部通过（含新增 HarmonyOS 工程文件、`file:../vendor/ironside.har` 依赖、`IronsideHostView` 导入与零 ArkWeb/WebView 断言）。
  - 公开 ohpm registry 发布仍缺 `publish_id`/私钥凭据，未尝试 `ohpm publish`；HAR 仍仅 `arm64-v8a`。此项保留待办。

## 待用户操作（公开 ohpm 发布）

- 在 https://ohpm.openharmony.cn 登录并确认有发布权限，确认 `@ironside` 作用域可用（无则创建组织/命名空间或调整包名）。
- 本机生成密钥并上传公钥获取 `publish_id`（私钥/密码不要发聊天）：
  ```bash
  mkdir -p ~/.ohpm
  ssh-keygen -t rsa -b 4096 -m PEM -f ~/.ohpm/ironside_ohpm_key
  cat ~/.ohpm/ironside_ohpm_key.pub
  ```
- 在 `~/.ohpm/.ohpmrc` 补齐 `publish_registry=https://ohpm.openharmony.cn/ohpm/`、`publish_id=<平台生成>`、`key_path=/Users/cyrus/.ohpm/ironside_ohpm_key`；如设私钥密码再补 `key_passphrase`/`crypto_path`。
- 配好后告知代理，由代理重新执行 `bash platform-shells/scripts/build-harmonyos.sh --har --release` 生成/暂存 `platform-shells/harmonyos/vendor/ironside.har`，执行 `ohpm prepublish`、`ohpm publish`，并复核公开 `ohpm install` / 干净工程构建。
