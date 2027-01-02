//! Virtual monotonic clock stepping, animation settling, viewport resizing, and kernel/layout
//! synchronization for [`super::TestHarness`].

use std::sync::Arc;
use std::time::Duration;

use ironside_core::geometry::Size;
use ironside_engine::layout::{Constraints, TextLayoutMeasurer, TextMeasurer};
use ironside_engine::runtime::DisplayRefreshRate;
use ironside_render_terminal::TerminalTextMeasurer;

use super::config::{HarnessError, IdleReport};
use super::trace::TraceAction;
use super::{KernelAttachment, TestHarness};

impl TestHarness {
    /// Pulls or pushes kernel state, runs reactive reconciliation, and recomputes Taffy layout.
    pub fn sync_kernel(&mut self) -> Result<(), HarnessError> {
        match &mut self.kernel {
            KernelAttachment::None => {}
            KernelAttachment::KernelSurface { sync, .. } => {
                sync.sync_now();
            }
            KernelAttachment::WidgetSurface { bridge, .. } => {
                self.runtime.update();
                let _ = bridge.sync_from_runtime(&self.runtime)?;
            }
        }
        self.update();
        Ok(())
    }

    /// Reconciles reactive signal changes and recomputes Taffy layout.
    pub fn update(&mut self) {
        if let KernelAttachment::KernelSurface { sync, .. } = &self.kernel {
            sync.sync_now();
        }
        self.runtime.update();
        if let KernelAttachment::WidgetSurface { bridge, .. } = &mut self.kernel {
            let _ = bridge.sync_from_runtime(&self.runtime);
        }
        self.relayout();
    }

    pub(super) fn relayout(&mut self) {
        let Some(tree) = self.runtime.widget_tree() else {
            return;
        };
        self.layout.sync_widget_tree(tree);
        let measurer = self.active_measurer();
        self.layout
            .compute(Constraints::tight(self.viewport), measurer.as_ref());
    }

    pub(super) fn active_measurer(&self) -> Box<dyn TextMeasurer> {
        if self.terminal_mode {
            Box::new(TerminalTextMeasurer)
        } else if let Some(engine) = &self.text_layout_engine {
            Box::new(TextLayoutMeasurer::new(Arc::clone(engine)))
        } else {
            Box::new(TextLayoutMeasurer::active())
        }
    }

    /// Resizes the logical viewport, recomputes layout, and records the resize when tracing.
    pub fn resize(&mut self, viewport: Size<f32>) {
        let width = viewport.width.max(1.0);
        let height = viewport.height.max(1.0);
        self.record_action(TraceAction::Resize { width, height });
        self.viewport = Size::new(width, height);
        self.relayout();
    }

    /// Enables or disables `prefers-reduced-motion` degradation and records the change when tracing.
    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.record_action(TraceAction::SetReducedMotion { enabled });
        self.runtime.set_reduced_motion(enabled);
        self.update();
    }

    /// Configures the display refresh rate used by the adaptive frame pacer and records it.
    pub fn set_display_refresh_rate(&mut self, rate: DisplayRefreshRate) {
        self.record_action(TraceAction::SetDisplayRefreshRate { hz: rate.hz() });
        self.runtime.set_display_refresh_rate(rate);
    }

    /// Current virtual monotonic clock time.
    pub const fn now(&self) -> Duration {
        self.runtime.now()
    }

    /// Current virtual monotonic clock time in nanoseconds.
    pub fn now_ns(&self) -> u64 {
        self.runtime.now_ns()
    }

    /// Earliest pending runtime wakeup deadline, or `None` when completely idle.
    pub fn next_deadline(&self) -> Option<Duration> {
        self.runtime.next_deadline()
    }

    pub fn next_deadline_ns(&self) -> Option<u64> {
        self.runtime.next_deadline_ns()
    }

    /// Advances the virtual monotonic clock by `delta`, firing timers/transitions and re-laying out.
    pub fn advance(&mut self, delta: Duration) -> usize {
        let delta_ns = u64::try_from(delta.as_nanos()).unwrap_or(u64::MAX);
        self.record_action(TraceAction::AdvanceTime { delta_ns });
        let target = self.runtime.now().saturating_add(delta);
        let fired = self.runtime.advance_time(target);
        self.update();
        fired
    }

    /// Advances the virtual monotonic clock monotonically to `target` timestamp.
    pub fn advance_to(&mut self, target: Duration) -> usize {
        let delta = target.saturating_sub(self.runtime.now());
        self.advance(delta)
    }

    /// Steps the virtual monotonic clock across pending deadlines until `next_deadline()` becomes
    /// `None` or `max_steps` iterations have been executed.
    ///
    /// Note: when an editable widget holds focus and draws a blinking caret, `next_deadline()`
    /// continues emitting caret blink ticks; use [`Self::run_until_transitions_idle`] to settle
    /// animations without unfocusing the input.
    pub fn run_until_idle(&mut self, max_steps: usize) -> IdleReport {
        self.step_until(max_steps, |runtime| runtime.next_deadline().is_none())
    }

    /// Steps the virtual monotonic clock until all active motion/spring/declarative transitions
    /// have settled (even while a focused editable widget continues blinking its caret).
    pub fn run_until_transitions_idle(&mut self, max_steps: usize) -> IdleReport {
        self.step_until(max_steps, |runtime| !runtime.has_active_transitions())
    }

    fn step_until(
        &mut self,
        max_steps: usize,
        is_settled: impl Fn(&ironside_engine::runtime::Runtime) -> bool,
    ) -> IdleReport {
        let start = self.runtime.now();
        let mut steps = 0usize;
        let min_step = Duration::from_nanos(self.runtime.frame_interval_ns().max(1_000_000));

        while steps < max_steps {
            if is_settled(&self.runtime) {
                return IdleReport {
                    steps,
                    elapsed: self.runtime.now().saturating_sub(start),
                    settled: true,
                    remaining_deadline: self.runtime.next_deadline(),
                };
            }
            let Some(deadline) = self.runtime.next_deadline() else {
                return IdleReport {
                    steps,
                    elapsed: self.runtime.now().saturating_sub(start),
                    settled: true,
                    remaining_deadline: None,
                };
            };
            let now = self.runtime.now();
            let target = if deadline > now {
                deadline
            } else {
                now.saturating_add(min_step)
            };
            let delta = target.saturating_sub(now);
            let delta_ns = u64::try_from(delta.as_nanos()).unwrap_or(u64::MAX);
            self.record_action(TraceAction::AdvanceTime { delta_ns });
            let _ = self.runtime.advance_time(target);
            self.update();
            steps += 1;
        }

        IdleReport {
            steps,
            elapsed: self.runtime.now().saturating_sub(start),
            settled: is_settled(&self.runtime),
            remaining_deadline: self.runtime.next_deadline(),
        }
    }
}
