//! External monotonic nanosecond clock and adaptive refresh-rate scheduling (ADR-0036 §3).

use std::time::Duration;

/// Nanoseconds per millisecond (`1_000_000`).
pub const NS_PER_MS: u64 = 1_000_000;
const NANOS_PER_SEC: f64 = 1_000_000_000.0;
const DEFAULT_ADAPTIVE_INTERVAL_NS: u64 = 8_333_333; // ~120Hz initial adaptive target
const MIN_OBSERVED_INTERVAL_NS: u64 = 2_000_000; // 500Hz sanity floor
const MAX_OBSERVED_INTERVAL_NS: u64 = 50_000_000; // 20Hz sanity ceiling

/// Converts a [`Duration`] into saturating monotonic nanoseconds.
#[inline]
pub const fn duration_to_ns(duration: Duration) -> u64 {
    let nanos = duration.as_nanos();
    if nanos > u64::MAX as u128 {
        u64::MAX
    } else {
        nanos as u64
    }
}

/// Converts monotonic nanoseconds back into a [`Duration`].
#[inline]
pub const fn ns_to_duration(ns: u64) -> Duration {
    Duration::from_nanos(ns)
}

/// Converts nanoseconds to milliseconds rounding up (so wakeup timers never fire early).
#[inline]
pub const fn ns_to_ms_ceil(ns: u64) -> u64 {
    if ns == 0 {
        0
    } else {
        ns.saturating_add(NS_PER_MS - 1) / NS_PER_MS
    }
}

/// Supported target display refresh rates for frame-rate-independent animation pacing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DisplayRefreshRate {
    Hz60,
    Hz90,
    Hz120,
    Hz144,
    Hz240,
    Custom(f32),
}

impl DisplayRefreshRate {
    /// Returns the numeric refresh rate in Hz.
    pub fn hz(self) -> f32 {
        match self {
            Self::Hz60 => 60.0,
            Self::Hz90 => 90.0,
            Self::Hz120 => 120.0,
            Self::Hz144 => 144.0,
            Self::Hz240 => 240.0,
            Self::Custom(v) if v.is_finite() && v > 0.0 => v,
            Self::Custom(_) => 60.0,
        }
    }

    /// Returns the exact frame period in nanoseconds.
    pub fn frame_interval_ns(self) -> u64 {
        match self {
            Self::Hz60 => 16_666_667,
            Self::Hz90 => 11_111_111,
            Self::Hz120 => 8_333_333,
            Self::Hz144 => 6_944_444,
            Self::Hz240 => 4_166_667,
            Self::Custom(v) if v.is_finite() && v > 0.0 => {
                (NANOS_PER_SEC / f64::from(v)).round().max(1.0) as u64
            }
            Self::Custom(_) => 16_666_667,
        }
    }

    /// Constructs a [`DisplayRefreshRate`] from a numeric Hz value.
    pub fn from_hz(hz: f32) -> Self {
        if !hz.is_finite() || hz <= 0.0 {
            return Self::Hz60;
        }
        if (hz - 60.0).abs() < 0.5 {
            Self::Hz60
        } else if (hz - 90.0).abs() < 0.5 {
            Self::Hz90
        } else if (hz - 120.0).abs() < 0.5 {
            Self::Hz120
        } else if (hz - 144.0).abs() < 0.5 {
            Self::Hz144
        } else if (hz - 240.0).abs() < 0.5 {
            Self::Hz240
        } else {
            Self::Custom(hz)
        }
    }
}

/// Adaptive VSync frame pacer supporting explicit refresh targets and observed host cadence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdaptiveFramePacer {
    explicit: Option<DisplayRefreshRate>,
    observed_interval_ns: u64,
}

impl Default for AdaptiveFramePacer {
    fn default() -> Self {
        Self::new()
    }
}

impl AdaptiveFramePacer {
    pub const fn new() -> Self {
        Self {
            explicit: None,
            observed_interval_ns: DEFAULT_ADAPTIVE_INTERVAL_NS,
        }
    }

    pub fn set_explicit(&mut self, rate: DisplayRefreshRate) {
        self.explicit = Some(rate);
        self.observed_interval_ns = rate.frame_interval_ns();
    }

    pub fn set_adaptive(&mut self) {
        self.explicit = None;
    }

    pub fn observe_interval_ns(&mut self, dt_ns: u64) {
        if self.explicit.is_some() {
            return;
        }
        if (MIN_OBSERVED_INTERVAL_NS..=MAX_OBSERVED_INTERVAL_NS).contains(&dt_ns) {
            self.observed_interval_ns = dt_ns;
        }
    }

    pub const fn frame_interval_ns(&self) -> u64 {
        self.observed_interval_ns
    }

    pub const fn refresh_rate(&self) -> DisplayRefreshRate {
        match self.explicit {
            Some(rate) => rate,
            None => match self.observed_interval_ns {
                0..=5_500_000 => DisplayRefreshRate::Hz240,
                5_500_001..=7_600_000 => DisplayRefreshRate::Hz144,
                7_600_001..=9_700_000 => DisplayRefreshRate::Hz120,
                9_700_001..=13_500_000 => DisplayRefreshRate::Hz90,
                _ => DisplayRefreshRate::Hz60,
            },
        }
    }
}

/// Host-driven Sans-I/O monotonic nanosecond clock for frame-rate-independent animations.
///
/// Supports arbitrary display refresh rates (60/90/120/144/240Hz and variable ProMotion VSync)
/// without hardcoded frame-step constants or system clock queries.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AnimationClock {
    now_ns: u64,
    refresh_rate_hz: Option<f32>,
}

impl AnimationClock {
    /// Creates an adaptive VSync-driven clock starting at `0 ns` with no artificial rate cap.
    pub const fn new() -> Self {
        Self {
            now_ns: 0,
            refresh_rate_hz: None,
        }
    }

    /// Creates a clock targeting an explicit display refresh rate in Hz (e.g. `60.0`, `120.0`, `240.0`).
    pub fn with_refresh_rate_hz(hz: f32) -> Self {
        let mut clock = Self::new();
        clock.set_refresh_rate_hz(Some(hz));
        clock
    }

    pub const fn now_ns(&self) -> u64 {
        self.now_ns
    }

    pub const fn now(&self) -> Duration {
        ns_to_duration(self.now_ns)
    }

    /// Monotonically advances the clock to `now_ns` and returns the elapsed delta in nanoseconds.
    pub fn advance_ns(&mut self, now_ns: u64) -> u64 {
        if now_ns > self.now_ns {
            let dt = now_ns - self.now_ns;
            self.now_ns = now_ns;
            dt
        } else {
            0
        }
    }

    /// Monotonically advances the clock to `now` and returns the elapsed [`Duration`].
    pub fn advance(&mut self, now: Duration) -> Duration {
        ns_to_duration(self.advance_ns(duration_to_ns(now)))
    }

    /// Configures an optional target display refresh rate in Hz.
    ///
    /// Passing `None` (or a non-positive/non-finite value) selects adaptive external VSync mode.
    pub fn set_refresh_rate_hz(&mut self, hz: Option<f32>) {
        self.refresh_rate_hz = hz.filter(|v| v.is_finite() && *v > 0.0);
    }

    pub const fn refresh_rate_hz(&self) -> Option<f32> {
        self.refresh_rate_hz
    }

    /// Returns the exact frame period in nanoseconds when a display refresh rate is configured,
    /// or `None` in adaptive external-VSync mode.
    pub fn frame_interval_ns(&self) -> Option<u64> {
        self.refresh_rate_hz
            .map(|hz| (NANOS_PER_SEC / f64::from(hz)).round().max(1.0) as u64)
    }

    pub fn frame_interval(&self) -> Option<Duration> {
        self.frame_interval_ns().map(ns_to_duration)
    }

    /// Computes the next wakeup timestamp for active animations at `now_ns`.
    pub fn next_frame_deadline_ns(
        &self,
        now_ns: u64,
        earliest_end_ns: Option<u64>,
        fallback_interval_ns: Option<u64>,
    ) -> u64 {
        let interval = self.frame_interval_ns().or(fallback_interval_ns);
        match interval {
            Some(step) if step > 0 => {
                let candidate = now_ns.saturating_add(step);
                earliest_end_ns.map_or(candidate, |end| candidate.min(end.max(now_ns)))
            }
            _ => now_ns,
        }
    }
}
