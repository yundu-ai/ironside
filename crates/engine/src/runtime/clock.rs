use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use ironside_core::component::PointerButton;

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
    at: Duration,
    position: (f32, f32),
    count: u8,
}

/// Host-driven Sans-I/O clock, timer queue, and multi-click detector.
///
/// Never spawns threads or reads system wall/monotonic clocks (ADR-0016 §4, ADR-0018 §3).
pub(crate) struct RuntimeClock {
    now: Duration,
    next_timer_id: u64,
    timers: BTreeMap<(Duration, TimerId), Box<dyn FnOnce()>>,
    double_click: DoubleClickConfig,
    last_clicks: HashMap<(u64, u8), ClickRecord>,
}

impl Default for RuntimeClock {
    fn default() -> Self {
        Self {
            now: Duration::ZERO,
            next_timer_id: 1,
            timers: BTreeMap::new(),
            double_click: DoubleClickConfig::default(),
            last_clicks: HashMap::new(),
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

    /// Monotonically advances the clock to `now` and fires all timers with `deadline <= now`.
    pub(crate) fn advance_to(&mut self, now: Duration) -> usize {
        if now > self.now {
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
        let key = (pointer_id, button_key(button));
        let count = match self.last_clicks.get(&key) {
            Some(prev)
                if self.now.saturating_sub(prev.at) <= self.double_click.max_interval
                    && distance_sq(prev.position, position)
                        <= self.double_click.max_distance * self.double_click.max_distance =>
            {
                prev.count.saturating_add(1)
            }
            _ => 1,
        };
        self.last_clicks.insert(
            key,
            ClickRecord {
                at: self.now,
                position,
                count,
            },
        );
        count
    }
}

const fn button_key(button: PointerButton) -> u8 {
    match button {
        PointerButton::Left => 0,
        PointerButton::Middle => 1,
        PointerButton::Right => 2,
    }
}

fn distance_sq(a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    dx * dx + dy * dy
}
