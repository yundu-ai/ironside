# 04: 媒体播放状态机、离线确定性 `SyntheticMediaProvider` 与后端扩展入口

**What to build:** 在第 3 层 `crates/engine/src/media/` 实现纯确定性媒体播放状态机（响应 `ACTION_MEDIA_*`、驱动时间戳推进并匹配 **MediaTrack** WebVTT 字幕线索）、零外部系统库依赖的离线确定性帧生成器 `SyntheticMediaProvider`（用于 CI 离屏 GPU 像素回归）以及 `MediaTextureRegistry` 与可选真实媒体后端扩展预留入口。

**Blocked by:** `01: 核心媒体 Provider 契约、矢量样式属性与 SceneBuilder 管线贯通`

**Status:** done

## 实现范围

- [x] 在 `crates/engine/src/media/` 拆分实现以下高内聚模块（单文件严格 ≤ 500 行，零 C/FFmpeg 系统库依赖）：
  - `playback.rs`（`MediaPlaybackMachine`）：
    - 响应 `MediaCommand::{Play, Pause, Seek, SetVolume, SelectTrack}`（严格对齐 `ACTION_MEDIA_*`）
    - 确定性状态流转：`Idle`/`Paused`/`Ended` 响应 `Play` 转 `Playing`（`Ended` 重播自动归零至 `0ms`）；`Playing` 响应 `Pause` 转 `Paused`；`advance(delta_ms)` 仅在 `Playing` 态递增 `current_time_ms`，触及 `duration_ms` 自动钳制并转 `Ended`
    - `Seek { position_ms }` 按 `duration_ms` 上界钳制；`SetVolume` 钳制至 `0.0..=1.0` 并支持静音切换；`SelectTrack` 按同 `MediaTrackKind` 互斥激活单轨道（`None` 全部关闭）
    - 基于既有 `MediaTrackData::active_cue_at(current_time_ms)` 实时解析当前激活轨道命中的 `WebVttCue`
  - `synthetic.rs`（`SyntheticMediaProvider` 实现 `MediaProvider`）：
    - 零外部依赖的纯 Rust RGBA8 帧生成器，支持多 `SemanticKey` 并发会话与可配置帧尺寸（默认如 `160x90`）
    - 按 `(src, playback_state, current_time_ms, duration_ms, muted, volume)` 生成确定性视觉帧（含状态指示色带、时间桶主色调及按 `current_time_ms / duration_ms` 推进的水平进度条）
    - 维护上次产出帧签名，状态与时间戳未变化时 `poll_video_frame` 返回 `Ok(None)` 避免无效纹理上传，任何控制或推进立即触发新帧
  - `registry.rs`（`MediaTextureRegistry`）：维护 `SemanticKey <-> ImageId` 的确定性稳定映射（严格避开 `GpuRenderer` 矢量缓存高位命名空间），供 `semantic_surface` 与宿主帧同步复用
  - `mod.rs`：导出公共 API、默认 `NoopMediaProvider`（用于无 Provider 场景明确返回 `FallbackSummary`）以及可选真实媒体后端注册/装配入口（`MediaProviderBox` 与 `media.provider` 扩展点命名约定，预留未来纯 Rust `symphonia` 或外部 FFmpeg/GStreamer/平台硬解特性接入）

## 架构边界与关键文件

- **零外部系统库红线**：默认构建严禁引入 FFmpeg、GStreamer、libvpx 或平台 C/ObjC/COM 音视频原生库；所有真实解码器通过 `MediaProvider` Trait 与可选特性/外部包按需接入
- **重点锚定与新增文件**（全部单文件严格 ≤ 500 行）：
  - 修改：`crates/engine/src/lib.rs`
  - 新增：`crates/engine/src/media/{mod,playback,synthetic,registry,tests}.rs`
- **确定性时间与渲染解耦**：
  - 播放推进完全由显式逻辑时钟 `advance(delta_ms)` 驱动，不读取系统挂钟（`Instant::now`），保证 Sans-I/O 确定性与 CI 零抖动
  - `MediaTextureRegistry` 分配的 `ImageId` 严格限定在低位空间（`id < (1u64 << 63)`），绝不与 `GpuRenderer` 内部矢量缓存冲突

## 验收与测试标准

- [x] 单元测试（`crates/engine/src/media/tests.rs`）：
  - 覆盖全部 `ACTION_MEDIA_*` 控制命令、边界钳制、`Ended` 重播归零、多轨道切换与跨时间点 WebVTT 字幕命中/未命中
  - 验证 `SyntheticMediaProvider` 同输入产生字节级一致 RGBA8 帧、未变化返回 `Ok(None)`，执行 `Play` + `advance` 或 `Seek` 后新帧指定采样点像素发生确定性变化
  - 验证 `MediaMetadata::fallback_summary` 在状态流转与字幕切换时输出准确确定性摘要

## 门禁清单

- [x] `cargo fmt --all -- --check`
- [x] 三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [x] `cargo test --workspace --locked` 且所有新增生产源文件严格 ≤ 500 行、默认构建零 C/FFmpeg 系统库依赖

## Comments
