//! High-level adaptive-refresh layout transitions: FLIP list reordering, Coverflow carousel poses,
//! morphing pagination pills, and elastic bottom sheet transitions (ADR-0036).

use std::collections::HashMap;

use super::clock::NS_PER_MS;
use super::spring::{SpringConfig, SpringState};

/// Tracks smooth FLIP spring Y-positions for reordered list items keyed by stable `ItemKey`.
#[derive(Debug, Default, Clone)]
pub struct AnimatedReorderState {
    springs: HashMap<String, SpringState>,
    reduced_motion: bool,
}

impl AnimatedReorderState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.reduced_motion = enabled;
        if enabled {
            for spring in self.springs.values_mut() {
                spring.snap_ns(spring.target, 0);
            }
        }
    }

    pub const fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// Reconciles each item's target Y coordinate at monotonic `now_ns`, starting or retargeting
    /// springs smoothly while preserving velocity (or snapping when `reduced_motion` is enabled).
    pub fn reconcile_ns(&mut self, targets: &[(&str, f32)], now_ns: u64) {
        let mut active_keys = Vec::with_capacity(targets.len());
        for &(key, target_y) in targets {
            active_keys.push(key);
            if let Some(spring) = self.springs.get_mut(key) {
                if (spring.target - target_y).abs() > 0.25 {
                    spring.set_target_respecting_reduced_motion_ns(
                        target_y,
                        now_ns,
                        self.reduced_motion,
                    );
                }
            } else {
                self.springs.insert(
                    key.to_string(),
                    SpringState::settled(target_y, SpringConfig::reorder()),
                );
            }
        }
        self.springs
            .retain(|k, _| active_keys.contains(&k.as_str()));
    }

    /// Millisecond compatibility wrapper for [`Self::reconcile_ns`].
    pub fn reconcile(&mut self, targets: &[(&str, f32)], now_ms: u64) {
        self.reconcile_ns(targets, now_ms.saturating_mul(NS_PER_MS));
    }

    /// Advances all active row springs to `now_ns`. Returns `true` if any row moved.
    pub fn step_ns(&mut self, now_ns: u64) -> bool {
        let mut any = false;
        for spring in self.springs.values_mut() {
            if spring.step_ns(now_ns) {
                any = true;
            }
        }
        any
    }

    /// Advances all active row springs to `now_ms`. Returns `true` if any row moved.
    pub fn step(&mut self, now_ms: u64) -> bool {
        self.step_ns(now_ms.saturating_mul(NS_PER_MS))
    }

    pub fn visual_y(&self, key: &str) -> Option<f32> {
        self.springs.get(key).map(|s| s.value)
    }

    pub fn is_animating(&self) -> bool {
        self.springs.values().any(|s| !s.is_settled())
    }

    pub fn next_deadline_ns(&self, now_ns: u64, frame_interval_ns: u64) -> Option<u64> {
        self.springs
            .values()
            .filter_map(|s| s.next_deadline_ns(now_ns, Some(frame_interval_ns)))
            .min()
    }

    pub fn next_deadline_ms(&self, now_ms: u64) -> Option<u64> {
        self.springs
            .values()
            .filter_map(|s| s.next_deadline_ms(now_ms))
            .min()
    }
}

/// Visual pose of a single card inside a [`CoverflowCarouselState`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoverflowCardPose {
    pub offset_x_ratio: f32,
    pub scale: f32,
    pub rotation_deg: f32,
    pub opacity: f32,
    pub z_order: i32,
}

/// Interactive Coverflow carousel with finger tracking, velocity-aware spring snapping, and
/// morphing pagination dot-to-pill widths.
#[derive(Debug, Clone)]
pub struct CoverflowCarouselState {
    item_count: usize,
    active_index: usize,
    position: SpringState,
    reduced_motion: bool,
}

impl CoverflowCarouselState {
    pub fn new(item_count: usize) -> Self {
        Self {
            item_count,
            active_index: 0,
            position: SpringState::settled(0.0, SpringConfig::bouncy()),
            reduced_motion: false,
        }
    }

    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.reduced_motion = enabled;
        if enabled {
            self.position.snap_ns(self.active_index as f32, 0);
        }
    }

    pub const fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    pub fn item_count(&self) -> usize {
        self.item_count
    }

    pub fn active_index(&self) -> usize {
        self.active_index
    }

    pub fn position(&self) -> f32 {
        self.position.value
    }

    /// Updates the continuous carousel position directly during finger drag at `now_ns`.
    pub fn drag_by_ns(&mut self, delta_px: f32, card_stride_px: f32, now_ns: u64) {
        if self.item_count == 0 || card_stride_px <= 1.0 {
            return;
        }
        let max_idx = (self.item_count - 1) as f32;
        let raw = self.position.value - (delta_px / card_stride_px);
        // Subtle rubber-band past the first/last card.
        let clamped = if raw < 0.0 {
            raw * 0.35
        } else if raw > max_idx {
            max_idx + (raw - max_idx) * 0.35
        } else {
            raw
        };
        self.position.snap_ns(clamped, now_ns);
    }

    /// Updates the continuous carousel position directly during finger drag (millisecond API).
    pub fn drag_by(&mut self, delta_px: f32, card_stride_px: f32, now_ms: u64) {
        self.drag_by_ns(delta_px, card_stride_px, now_ms.saturating_mul(NS_PER_MS));
    }

    /// Releases finger drag at `now_ns` and snaps with velocity-aware spring physics (or instant
    /// completion under reduced motion).
    pub fn release_ns(
        &mut self,
        velocity_px_per_sec: f32,
        card_stride_px: f32,
        now_ns: u64,
    ) -> usize {
        if self.item_count == 0 || card_stride_px <= 1.0 {
            return 0;
        }
        let max_idx = (self.item_count - 1) as f32;
        let idx_velocity = -velocity_px_per_sec / card_stride_px;
        let projected = (self.position.value + idx_velocity * 0.14).clamp(0.0, max_idx);
        let target_idx = projected.round() as usize;
        self.active_index = target_idx.min(self.item_count - 1);
        if self.reduced_motion {
            self.position.snap_ns(self.active_index as f32, now_ns);
        } else {
            self.position.set_target_with_velocity_ns(
                self.active_index as f32,
                idx_velocity,
                now_ns,
            );
        }
        self.active_index
    }

    /// Releases finger drag and snaps with velocity-aware spring physics (millisecond API).
    pub fn release(&mut self, velocity_px_per_sec: f32, card_stride_px: f32, now_ms: u64) -> usize {
        self.release_ns(
            velocity_px_per_sec,
            card_stride_px,
            now_ms.saturating_mul(NS_PER_MS),
        )
    }

    /// Programmatically animates to `index` at `now_ns`.
    pub fn select_ns(&mut self, index: usize, now_ns: u64) {
        if self.item_count == 0 {
            return;
        }
        let clamped = index.min(self.item_count - 1);
        self.active_index = clamped;
        self.position.set_target_respecting_reduced_motion_ns(
            clamped as f32,
            now_ns,
            self.reduced_motion,
        );
    }

    /// Programmatically animates to `index` (millisecond API).
    pub fn select(&mut self, index: usize, now_ms: u64) {
        self.select_ns(index, now_ms.saturating_mul(NS_PER_MS));
    }

    pub fn step_ns(&mut self, now_ns: u64) -> bool {
        self.position.step_ns(now_ns)
    }

    pub fn step(&mut self, now_ms: u64) -> bool {
        self.position.step(now_ms)
    }

    pub fn next_deadline_ns(&self, now_ns: u64, frame_interval_ns: u64) -> Option<u64> {
        self.position
            .next_deadline_ns(now_ns, Some(frame_interval_ns))
    }

    pub fn next_deadline_ms(&self, now_ms: u64) -> Option<u64> {
        self.position.next_deadline_ms(now_ms)
    }

    /// Computes scale, tilt rotation, horizontal offset ratio, opacity, and z-order for card `index`.
    pub fn card_pose(&self, index: usize) -> CoverflowCardPose {
        let delta = index as f32 - self.position.value;
        let abs_d = delta.abs();
        let scale = (1.0 - abs_d * 0.12).clamp(0.76, 1.0);
        let rotation_deg = (delta * -6.0).clamp(-14.0, 14.0);
        let opacity = (1.0 - abs_d * 0.22).clamp(0.45, 1.0);
        let z_order = 100 - (abs_d * 10.0).round() as i32;
        CoverflowCardPose {
            offset_x_ratio: delta,
            scale,
            rotation_deg,
            opacity,
            z_order,
        }
    }

    /// Computes the morphing pagination indicator width (`6px` dot -> `22px` active black pill).
    pub fn pagination_dot_width(&self, index: usize) -> f32 {
        let proximity = (1.0 - (index as f32 - self.position.value).abs()).clamp(0.0, 1.0);
        6.0 + proximity * 16.0
    }
}

/// Elastic bottom sheet open/close transition (`progress = 0.0` closed, `1.0` open).
#[derive(Debug, Clone)]
pub struct SheetTransitionState {
    progress: SpringState,
    open: bool,
    reduced_motion: bool,
}

impl Default for SheetTransitionState {
    fn default() -> Self {
        Self::new()
    }
}

impl SheetTransitionState {
    pub fn new() -> Self {
        Self {
            progress: SpringState::settled(0.0, SpringConfig::gentle()),
            open: false,
            reduced_motion: false,
        }
    }

    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.reduced_motion = enabled;
        if enabled {
            let target = if self.open { 1.0 } else { 0.0 };
            self.progress.snap_ns(target, 0);
        }
    }

    pub const fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn progress(&self) -> f32 {
        self.progress.value.clamp(0.0, 1.05)
    }

    pub fn open_ns(&mut self, now_ns: u64) {
        self.open = true;
        self.progress
            .set_target_respecting_reduced_motion_ns(1.0, now_ns, self.reduced_motion);
    }

    pub fn open(&mut self, now_ms: u64) {
        self.open_ns(now_ms.saturating_mul(NS_PER_MS));
    }

    pub fn dismiss_ns(&mut self, now_ns: u64) {
        self.open = false;
        self.progress
            .set_target_respecting_reduced_motion_ns(0.0, now_ns, self.reduced_motion);
    }

    pub fn dismiss(&mut self, now_ms: u64) {
        self.dismiss_ns(now_ms.saturating_mul(NS_PER_MS));
    }

    pub fn step_ns(&mut self, now_ns: u64) -> bool {
        self.progress.step_ns(now_ns)
    }

    pub fn step(&mut self, now_ms: u64) -> bool {
        self.progress.step(now_ms)
    }

    pub fn next_deadline_ns(&self, now_ns: u64, frame_interval_ns: u64) -> Option<u64> {
        self.progress
            .next_deadline_ns(now_ns, Some(frame_interval_ns))
    }

    pub fn next_deadline_ms(&self, now_ms: u64) -> Option<u64> {
        self.progress.next_deadline_ms(now_ms)
    }
}
