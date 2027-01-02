use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use ironside_core::component::PointerButton;

use super::caret::CaretBlink;
use super::motion::{
    AdaptiveFramePacer, DisplayRefreshRate, ReducedMotionPolicy, duration_to_ns, ns_to_duration,
    ns_to_ms_ceil,
};

/// Opaque identifier for a timer scheduled on the Sans-I/O runtime clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimerId(u64);

/// Time and logical-pixel distance thresholds for multi-click (`click_count`) detection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DoubleClickConfig {
    pub max_interval: Duration,
    pub max_distance: f32,
}

impl Default for DoubleClickConfig {
    fn default() -> Self {
        Self {
            max_interval: Duration::from_millis(500),
            max_distance: 4.0,
        }
    }
}

struct ClickRecord {
    button: PointerButton,
    at: Duration,
    position: (f32, f32),
    count: u8,
}

/// Host-driven Sans-I/O monotonic clock, adaptive frame pacer, timer queue, and multi-click detector.
///
/// Never spawns threads or reads system wall/monotonic clocks (ADR-0016 §4, ADR-0018 §3, ADR-0036).
pub(crate) struct RuntimeClock {
    now: Duration,
    pacer: AdaptiveFramePacer,
    next_timer_id: u64,
    timers: BTreeMap<(Duration, TimerId), Box<dyn FnOnce()>>,
    double_click: DoubleClickConfig,
    last_clicks: HashMap<u64, ClickRecord>,
    pub(crate) caret: CaretBlink,
}

impl Default for RuntimeClock {
    fn default() -> Self {
        Self {
            now: Duration::ZERO,
            pacer: AdaptiveFramePacer::new(),
            next_timer_id: 1,
            timers: BTreeMap::new(),
            double_click: DoubleClickConfig::default(),
            last_clicks: HashMap::new(),
            caret: CaretBlink::default(),
        }
    }
}

impl RuntimeClock {
    pub(crate) fn clear(&mut self) {
        self.timers.clear();
        self.last_clicks.clear();
    }

    pub(crate) const fn now(&self) -> Duration {
        self.now
    }

    pub(crate) fn now_ns(&self) -> u64 {
        duration_to_ns(self.now)
    }

    pub(crate) fn set_clock_ns(&mut self, now_ns: u64) {
        let next = ns_to_duration(now_ns);
        if next > self.now {
            self.now = next;
        }
    }

    pub(crate) fn set_display_refresh_rate(&mut self, rate: DisplayRefreshRate) {
        self.pacer.set_explicit(rate);
    }

    pub(crate) fn set_adaptive_refresh_rate(&mut self) {
        self.pacer.set_adaptive();
    }

    pub(crate) const fn display_refresh_rate(&self) -> DisplayRefreshRate {
        self.pacer.refresh_rate()
    }

    pub(crate) const fn frame_interval_ns(&self) -> u64 {
        self.pacer.frame_interval_ns()
    }

    pub(crate) fn next_deadline(&self) -> Option<Duration> {
        self.timers.keys().next().map(|(deadline, _)| *deadline)
    }

    pub(crate) fn schedule_after(
        &mut self,
        delay: Duration,
        callback: impl FnOnce() + 'static,
    ) -> TimerId {
        let deadline = self.now.saturating_add(delay);
        self.schedule_at(deadline, callback)
    }

    pub(crate) fn schedule_at(
        &mut self,
        deadline: Duration,
        callback: impl FnOnce() + 'static,
    ) -> TimerId {
        let id = TimerId(self.next_timer_id);
        self.next_timer_id = self.next_timer_id.saturating_add(1);
        self.timers.insert((deadline, id), Box::new(callback));
        id
    }

    pub(crate) fn cancel(&mut self, id: TimerId) -> bool {
        let key = self
            .timers
            .keys()
            .find(|(_, timer_id)| *timer_id == id)
            .copied();
        key.is_some_and(|k| self.timers.remove(&k).is_some())
    }

    /// Monotonically advances the clock to `now`, updates adaptive VSync pacing, and fires all
    /// timers with `deadline <= now`.
    pub(crate) fn advance_to(&mut self, now: Duration) -> usize {
        if now > self.now {
            let dt_ns = duration_to_ns(now.saturating_sub(self.now));
            self.pacer.observe_interval_ns(dt_ns);
            self.now = now;
        }
        let mut fired = 0;
        loop {
            let next_key = self
                .timers
                .keys()
                .next()
                .filter(|(deadline, _)| *deadline <= self.now)
                .copied();
            let Some(key) = next_key else {
                break;
            };
            if let Some(cb) = self.timers.remove(&key) {
                cb();
                fired += 1;
            }
        }
        fired
    }

    pub(crate) fn set_double_click_config(&mut self, config: DoubleClickConfig) {
        self.double_click = config;
    }

    pub(crate) fn double_click_config(&self) -> DoubleClickConfig {
        self.double_click
    }

    /// Records a pointer `Down` at the current clock time and returns the computed `click_count`.
    pub(crate) fn record_click(
        &mut self,
        pointer_id: u64,
        button: PointerButton,
        position: (f32, f32),
    ) -> u8 {
        let count = match self.last_clicks.get(&pointer_id) {
            Some(prev)
                if prev.button == button
                    && self.now.saturating_sub(prev.at) <= self.double_click.max_interval
                    && distance_sq(prev.position, position)
                        <= self.double_click.max_distance * self.double_click.max_distance =>
            {
                prev.count.saturating_add(1)
            }
            _ => 1,
        };
        self.last_clicks.insert(
            pointer_id,
            ClickRecord {
                button,
                at: self.now,
                position,
                count,
            },
        );
        count
    }
}

fn distance_sq(a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    dx * dx + dy * dy
}

impl super::Runtime {
    pub const fn now(&self) -> Duration {
        self.clock.now()
    }

    /// Current monotonic host timestamp in nanoseconds.
    pub fn now_ns(&self) -> u64 {
        self.clock.now_ns()
    }

    /// Monotonically sets the clock timestamp in nanoseconds without triggering a frame step.
    pub fn set_clock_ns(&mut self, now_ns: u64) {
        self.clock.set_clock_ns(now_ns);
        self.transitions.set_clock_ns(self.clock.now_ns());
    }

    /// Configures an explicit target display refresh rate (60/90/120/144/240Hz or custom).
    pub fn set_display_refresh_rate(&mut self, rate: DisplayRefreshRate) {
        self.clock.set_display_refresh_rate(rate);
        self.transitions.set_display_refresh_rate(rate);
    }

    /// Restores automatic refresh-rate pacing derived from observed external VSync intervals.
    pub fn set_adaptive_refresh_rate(&mut self) {
        self.clock.set_adaptive_refresh_rate();
        self.transitions.set_adaptive_refresh_rate();
    }

    /// Active target or observed display refresh rate.
    pub const fn display_refresh_rate(&self) -> DisplayRefreshRate {
        self.clock.display_refresh_rate()
    }

    /// Exact active display frame interval in nanoseconds.
    pub const fn frame_interval_ns(&self) -> u64 {
        self.clock.frame_interval_ns()
    }

    /// Enables or disables global `prefers-reduced-motion` automatic degradation.
    pub fn set_reduced_motion(&mut self, enabled: bool) {
        let now_ns = self.clock.now_ns();
        self.transitions.set_reduced_motion_at(enabled, now_ns);
    }

    /// Returns whether global `prefers-reduced-motion` degradation is active.
    pub fn reduced_motion(&self) -> bool {
        self.transitions.reduced_motion()
    }

    /// Configures the global degradation policy applied while `reduced_motion()` is `true`.
    pub fn set_reduced_motion_policy(&mut self, policy: ReducedMotionPolicy) {
        self.transitions.set_reduced_motion_policy(policy);
    }

    pub fn reduced_motion_policy(&self) -> ReducedMotionPolicy {
        self.transitions.reduced_motion_policy()
    }

    /// Returns the earliest next wake deadline in nanoseconds, or `None` when completely idle.
    pub fn next_deadline_ns(&self) -> Option<u64> {
        let now = self.clock.now();
        let now_ns = self.clock.now_ns();
        let caret = self
            .focused_widget()
            .and_then(|_| self.clock.caret.next_deadline(now))
            .map(duration_to_ns);
        let clock_timer = self.clock.next_deadline().map(duration_to_ns);
        let transition = self
            .transitions
            .next_deadline_ns(now_ns, Some(self.clock.frame_interval_ns()));
        [clock_timer, transition, caret].into_iter().flatten().min()
    }

    /// Returns the earliest next wake deadline as a [`Duration`], or `None` when completely idle.
    pub fn next_deadline(&self) -> Option<Duration> {
        self.next_deadline_ns().map(ns_to_duration)
    }

    /// Returns the earliest next wake deadline rounded up to milliseconds, or `None` when idle.
    pub fn next_deadline_ms(&self) -> Option<u64> {
        self.next_deadline_ns().map(ns_to_ms_ceil)
    }

    /// Monotonically advances to `now_ns`, firing timers/transitions and updating caret blink.
    pub fn advance_to_ns(&mut self, now_ns: u64) -> usize {
        self.advance_time(ns_to_duration(now_ns))
    }

    /// Advances to `now`, firing timers and transitions and toggling the caret blink phase.
    pub fn advance_time(&mut self, now: Duration) -> usize {
        let timers = {
            let _timer_scope = super::dirty::DeferredTimerScope::enter(
                &self.deferred_timers,
                now.max(self.clock.now()),
            );
            self.clock.advance_to(now)
        };
        self.flush_deferred_timers();
        let transitions = self.transitions.advance_to_ns(self.clock.now_ns());
        let caret = usize::from(self.clock.caret.advance(self.clock.now()));
        timers + transitions + caret
    }

    pub fn schedule_timer(
        &mut self,
        delay: Duration,
        callback: impl FnOnce() + 'static,
    ) -> TimerId {
        self.clock.schedule_after(delay, callback)
    }

    pub fn schedule_timer_at(
        &mut self,
        deadline: Duration,
        callback: impl FnOnce() + 'static,
    ) -> TimerId {
        self.clock.schedule_at(deadline, callback)
    }

    pub fn cancel_timer(&mut self, id: TimerId) -> bool {
        self.clock.cancel(id)
    }

    pub fn set_double_click_config(&mut self, config: DoubleClickConfig) {
        self.clock.set_double_click_config(config);
    }

    pub fn double_click_config(&self) -> DoubleClickConfig {
        self.clock.double_click_config()
    }
}
