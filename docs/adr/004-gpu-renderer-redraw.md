# ADR-004: GPU Renderer 重绘策略

## 状态

已批准 - 2026-09-22

## 背景

GPU Renderer 需要处理窗口生命周期、Surface 重建和增量更新。

## 决策

### 1. 重触发条件

GPU Scene 必须重绘的场景：

- 状态更新导致 Widget Tree 变化
- Layout Tree 几何变化
- RenderScene 更新
- 窗口尺寸变化
- Surface 重建（窗口最小化/恢复）
- GPU 设备丢失恢复

### 2. 重绘策略

#### 全量重绘（默认）

```
Widget Update → Layout → RenderScene → GPU Command Queue → Present
```

- 简单可靠
- 适合中小型应用
- 开发阶段默认模式

#### 增量重绘（优化）

```
Dirty Region Tracking → Partial RenderScene → GPU Partial Submit
```

- 复杂度高
- 需要脏区域追踪
- 适合大型复杂 UI

### 3. 帧调度

```
Event Loop → Update → Layout → Style → RenderScene → Frame Scheduler → GPU Submit
```

帧调度职责：

- VSync 同步
- 批处理更新
- 后台暂停恢复
- Frame Pacing

### 4. Surface 重建处理

```rust
enum SurfaceState {
    Ready,
    Lost,        // GPU Device Lost
    Resizing,    // Window Resizing
    Paused,      // Background/App Minimized
}
```

重建流程：

1. 检测 Surface Lost
2. 释放 GPU 资源
3. 重建 Surface
4. 重建 RenderTarget
5. 标记全量重绘

### 5. 渲染批次优化

- 合并相同材质的 DrawCall
- Z-order 分组
- 裁剪区域优化
- 折叠透明度批次

## 实施计划

1. 实现基础 GPU Renderer（全量重绘）
2. 实现 Surface Lost 处理
3. 实现窗口尺寸变化处理
4. 实现帧调度
5. 优化：增量重绘和批次合并

## 参考

- Ironside Architecture v0.3.0 第 5.17 章
