# 01: 生成 ABI 只读一致性与离线/SDK 双模式 C11 门禁

**What to build:** 让跨语言生成绑定彻底回归单一真源且零手工漂移，使未安装移动或鸿蒙 SDK 的开发机与装有完整 SDK 的目标构建机都能以零错误通过 C11 严格编译与 ABI 一致性校验。

**Blocked by:** None (can start immediately)

**Status:** done

关联规格用户故事 20、21、22、30，遵循 ADR-0030、ADR-0049 与 ADR-0054。

- [x] 将鸿蒙导出原生控件前的脏状态同步收敛回 `ironside-xtask` 的 N-API 代码生成器或非生成的受控包装函数，重新生成三端绑定并移除生成文件中的全部手工改动。
- [x] 执行 `xtask bindgen --check` 返回退出码 0；当自动化负向夹具人为篡改任一生成绑定文件时，检查返回非零退出码并精确定位漂移项。
- [x] 为原生 C 桥接代码引用高阶平台 SDK 头文件（包括鸿蒙 ArkUI C-API 头文件）落地编译期显式 0/1 能力宏、离线桩头或独立 SDK 编译单元及运行时系统 API 版本检查。
- [x] 在无 Android NDK 且无鸿蒙 DevEco SDK 的宿主机执行移动端离线环境检查（含 C11 `-Wall -Wextra -Werror` 编译链接与 Swift SDK 类型检查），全部通过且零失败；同时在具备完整平台 SDK 的环境下保持零警告编译通过。
- [x] 首次打开表单及编辑后立即读取原生控件快照的自动化测试通过，证明同步行为在消除生成物手工改动后依然完整生效。

## Comments

- 2026-12-30 已完成实施与复验：`xtask bindgen --check` 零漂移通过（含 6 文件负向夹具单测与首次打开表单刷新 E2E），`IRONSIDE_OHOS_ARKUI_CAPI` 0/1 双模式 + API 19+ 门控同时通过无 SDK 离线 C11 检查与真实 OHOS NDK sysroot 及 `hvigorw assembleHap`。
