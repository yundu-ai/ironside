[English](SKILL.md) | **简体中文**

# Ironside 硬件免烧录实时预览与嵌入式 MCU 开发指南

Ironside 通过第 4 层纯 Rust `#![no_std]` crate `ironside-render-embedded`（ADR-0044），将 **Embedded MCU**（以 ESP32-S3 / ESP32-C3 为首个参考实现，协议层硬件无关）纳入官方第七原生生产目标。开发期无需每次改代码都忍受 15–60 秒的交叉编译与 Flash 擦写烧录：只需向板卡一次性烧录轻量 **Hardware Preview Bridge** 固件，即可通过 `BinaryV1`（COBS + IEEE 802.3 CRC-32 + O(1) 像素 RLE）实时接收宿主机增量脏区画面并双向回传物理输入事件（**Hardware Input Event**）。

AI Agent 调用 `is` 时**始终传入全局 `--json`**，确保 `stdout` 仅输出符合 JSON Schema Draft 2020-12 契约的信封，诊断与提示严格输出至 `stderr`。

## 1. 首先核查 `is` 安装状态

```bash
command -v is
type -a is
```

尚未安装时在仓库根目录执行 `cargo install --path crates/cli --locked`。

## 2. 先执行离线安全嵌入式 `doctor` 体检

检查 Cargo、配置优先级（`CLI 参数 > IRONSIDE_HW_* 环境变量 > ~/.ironside/hardware.toml`）、可选 `espflash`/`probe-rs` 以及已发现的串口或内置模拟设备：

```bash
is --json doctor --target esp32
```

串口直连与内置模拟器无需联网或鉴权；Wi-Fi TCP 复用 128-bit 一次性 Token 且严禁向日志泄露明文。

## 3. 发现并解析稳定硬件设备 ID

发现已连接的 USB-CDC / UART 开发板（按 Espressif `VID 0x303A`、Silicon Labs `0x10C4`、WCH `0x1A86`、FTDI `0x0403` 权威表识别）、已配置 TCP 桥接端与内置虚拟屏（`sim-st7789`、`sim-ssd1306`），并解析为稳定 ID：

```bash
is --json hardware list
is --json hardware resolve <device-id-or-port>
```

## 4. 安全只读检视与 Schema 校验

在推送帧或操作真实设备前，先确认 `BinaryV1` 握手、协商出的 **Display Target**（分辨率、像素格式、`max_tile_bytes`、RLE 能力）与往返延迟：

```bash
is --json hardware inspect <device-id>
is --json schema validate DisplayTarget <display.json>
is --json schema validate HardwareInputEvent <input.json>
```

## 5. 免烧录硬件实时热重载主路径

在物理 ESP32 屏幕或内置虚拟屏上实现改代码即实时响应：

```bash
# 无物理板卡时的单轮端到端免烧录闭环验证（内置 ST7789 虚拟屏）
is --json dev --target esp32 --device sim-st7789 --once

# 连接物理 ESP32 板的实时串口免烧录热重载
is dev --target esp32 --device <device-id> --transport serial --baud 921600 --display st7789
```

亚秒级响应机制：Level 1 资产变更（`<= 50ms`）零重编直接推脏区像素块；Rust 代码变更仅在宿主机增量重编本地进程（完全绕过 MCU 交叉编译与擦写 Flash），**Preview Relay** 保持串口/TCP 连接不断开并点亮轻量 `Rebuilding` 提示，重启后回放 `DevReloadSnapshot` / `Action Log` 保活状态并经 `FrameAck` 背压推送新帧。

## 6. 受控写路径（务必先 `--dry-run`）

```bash
# 1) 生成 #![no_std] Hardware Preview Bridge 固件工程（先预演）
is --json hardware init-bridge ./my-esp32-bridge --board esp32s3 --display st7789-rgb565 --transport usb-cdc --dry-run
is --json hardware init-bridge ./my-esp32-bridge --board esp32s3 --display st7789-rgb565 --transport usb-cdc

# 2) 预演一次性 espflash 烧录计划（未经用户明确同意严禁去掉 --dry-run）
is --json hardware flash-bridge ./my-esp32-bridge --device <device-id> --dry-run

# 3) 校验并注入物理 HardwareInputEvent（button / encoder / touch / gpio / sensor）
is --json hardware send-input <device-id> --kind encoder --params '{"id":0,"delta":2,"pressed":false}' --dry-run
is --json hardware send-input <device-id> --kind encoder --params '{"id":0,"delta":2,"pressed":false}'
```

## 7. 脱离 PC 的独立量产固件与零残留审计

量产发布离线运行在 ESP32 上的固件时，使用 `platform-shells/embedded/esp32/standalone-esp-idf/`（ESP-IDF `std`）或 `#![no_std]` `ironside-render-embedded`（`default-features = false`），并运行门禁确保零 Debug/Preview/Web 残留：

```bash
is --json package --target esp32 --dry-run
cargo check -p ironside-render-embedded --no-default-features --locked
cargo run -p ironside-xtask --locked -- audit
```

## 8. 底层 BinaryV1 原始帧逃生口

```bash
is --json hardware frame <device-id> --op ping --payload '{"nonce":42}'
is --json hardware frame <device-id> --op info
```

## 9. 禁做安全红线

- **未经用户明确确认，严禁去掉 `--dry-run` 执行真机 `is hardware flash-bridge` 或 `is run --target esp32 --device <serial>`**，擦写 Flash 会覆盖板卡现有固件。
- 对真实设备首次执行 `init-bridge`、`flash-bridge`、`send-input` 前**必须先运行 `--dry-run`**。
- **严守 `ironside-render-embedded` 的 `#![no_std]` 纯净性与第 4 层零横向依赖**（严禁依赖 `render-software`、`render-gpu`、`platform` 或第 5 层 crate）。
- **严禁将 `ironside-devtools` 或预览桥接代码混入独立量产固件清单**（由 `xtask audit` 自动拦截）。

## 10. 可直接复制运行的命令示例

```bash
# 示例 1：离线嵌入式体检 + 发现虚拟屏 + 握手测延迟
is --json doctor --target esp32 && is --json hardware list --transport sim && is --json hardware inspect sim-st7789

# 示例 2：无硬件单轮免烧录推帧 + 旋转编码器事件端到端验证
is --json dev --target esp32 --device sim-st7789 --once
is --json hardware send-input sim-st7789 --kind encoder --params '{"id":0,"delta":-3,"pressed":true}'

# 示例 3：安全预演 ESP32-C3 + SSD1306 桥接工程生成与烧录计划
is --json hardware init-bridge /tmp/esp32c3-oled-bridge --board esp32c3 --display ssd1306-mono1 --transport uart --dry-run
is --json hardware flash-bridge /tmp/esp32c3-oled-bridge --device sim-ssd1306 --dry-run
```

## 渐进披露参考资料

- [权威硬件/嵌入式规范基线与 BinaryV1 二进制帧协议](references/standards-and-protocol.md)
- [ESP32 免烧录桥接与独立量产固件实战工作流](references/esp32-workflows.md)
