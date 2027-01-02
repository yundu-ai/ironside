//! Exact closed-form analytical damped spring solver with velocity-inheriting retargeting
//! and zero-idle settlement across arbitrary display refresh rates (ADR-0036 §3).

use super::clock::NS_PER_MS;

const NANOS_TO_SECS: f64 = 1e-9;
const CRITICAL_EPSILON: f64 = 1e-6;
const DECAY_CUTOFF: f64 = 80.0;

/// Physical parameters of a 1D mass-spring-damper system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringConfig {
    pub mass: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub rest_displacement: f32,
    pub rest_velocity: f32,
}

impl SpringConfig {
    /// Crisp, fast damped spring for pills, indicators, and taps.
    pub const fn snappy() -> Self {
        Self {
            mass: 1.0,
            stiffness: 420.0,
            damping: 36.0,
            rest_displacement: 0.002,
            rest_velocity: 0.01,
        }
    }

    /// Playful tactile spring with subtle overshoot for cards, sleeves, and hero badges.
    pub const fn bouncy() -> Self {
        Self {
            mass: 1.0,
            stiffness: 320.0,
            damping: 22.0,
            rest_displacement: 0.002,
            rest_velocity: 0.01,
        }
    }

    /// Smooth spring for sheets, drawers, and horizontal page pushes.
    pub const fn gentle() -> Self {
        Self {
            mass: 1.0,
            stiffness: 260.0,
            damping: 30.0,
            rest_displacement: 0.002,
            rest_velocity: 0.01,
        }
    }

    /// Spring tuned for FLIP list row reordering in logical pixels.
    pub const fn reorder() -> Self {
        Self {
            mass: 1.0,
            stiffness: 340.0,
            damping: 32.0,
            rest_displacement: 0.25,
            rest_velocity: 0.5,
        }
    }

    /// Constructs a spring parameterized by perceptual `response_sec` (undamped period) and
    /// `damping_ratio` (`< 1.0` underdamped, `1.0` critically damped, `> 1.0` overdamped).
    pub fn from_response_damping(response_sec: f32, damping_ratio: f32) -> Self {
        let response = response_sec.max(0.01);
        let zeta = damping_ratio.max(0.05);
        let omega = std::f32::consts::TAU / response;
        Self {
            mass: 1.0,
            stiffness: omega * omega,
            damping: 2.0 * zeta * omega,
            rest_displacement: 0.002,
            rest_velocity: 0.01,
        }
    }

    /// Constructs a critically damped spring (`zeta == 1.0`, fastest non-overshooting approach).
    pub fn critically_damped(stiffness: f32) -> Self {
        let k = stiffness.max(1.0);
        Self {
            mass: 1.0,
            stiffness: k,
            damping: 2.0 * k.sqrt(),
            rest_displacement: 0.002,
            rest_velocity: 0.01,
        }
    }

    /// Constructs an overdamped spring (`damping_ratio > 1.0`).
    pub fn overdamped(stiffness: f32, damping_ratio: f32) -> Self {
        let k = stiffness.max(1.0);
        let zeta = damping_ratio.max(1.05);
        Self {
            mass: 1.0,
            stiffness: k,
            damping: 2.0 * zeta * k.sqrt(),
            rest_displacement: 0.002,
            rest_velocity: 0.01,
        }
    }

    pub const fn with_rest_thresholds(
        mut self,
        rest_displacement: f32,
        rest_velocity: f32,
    ) -> Self {
        self.rest_displacement = rest_displacement;
        self.rest_velocity = rest_velocity;
        self
    }

    /// Computes the dimensionless damping ratio `zeta = c / (2 * sqrt(k * m))`.
    pub fn damping_ratio(&self) -> f32 {
        let m = self.mass.max(1e-4);
        let k = self.stiffness.max(1e-4);
        let c = self.damping.max(1e-4);
        c / (2.0 * (k * m).sqrt())
    }
}

/// Evaluates the closed-form analytical solution of `m * x'' + c * x' + k * x = 0` at `dt_sec >= 0`.
///
/// Covers all three damping regimes (underdamped, critically damped, and overdamped) in `f64`
/// precision so trajectories are strictly identical across arbitrary refresh rates.
pub(crate) fn evaluate_analytical(
    mass: f64,
    stiffness: f64,
    damping: f64,
    x0: f64,
    v0: f64,
    dt_sec: f64,
) -> (f64, f64) {
    if dt_sec <= 0.0 || !dt_sec.is_finite() {
        return (x0, v0);
    }
    let m = mass.max(1e-4);
    let k = stiffness.max(1e-4);
    let c = damping.max(1e-4);
    let omega0 = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());

    let (x, v) = if zeta < 1.0 - CRITICAL_EPSILON {
        let decay_arg = zeta * omega0 * dt_sec;
        if decay_arg > DECAY_CUTOFF {
            return (0.0, 0.0);
        }
        let omega_d = omega0 * (1.0 - zeta * zeta).sqrt();
        let a = x0;
        let b = (v0 + zeta * omega0 * x0) / omega_d;
        let env = (-decay_arg).exp();
        let (sin, cos) = (omega_d * dt_sec).sin_cos();
        let disp = env * (a * cos + b * sin);
        let vel = env
            * ((b * omega_d - a * zeta * omega0) * cos - (a * omega_d + b * zeta * omega0) * sin);
        (disp, vel)
    } else if (zeta - 1.0).abs() <= CRITICAL_EPSILON {
        let decay_arg = omega0 * dt_sec;
        if decay_arg > DECAY_CUTOFF {
            return (0.0, 0.0);
        }
        let a = x0;
        let b = v0 + omega0 * x0;
        let env = (-decay_arg).exp();
        let disp = env * (a + b * dt_sec);
        let vel = env * (b - omega0 * (a + b * dt_sec));
        (disp, vel)
    } else {
        let gamma = omega0 * (zeta * zeta - 1.0).sqrt();
        let r1 = -zeta * omega0 + gamma;
        let r2 = -zeta * omega0 - gamma;
        let c1 = (v0 - r2 * x0) / (2.0 * gamma);
        let c2 = x0 - c1;
        let e1 = if -r1 * dt_sec > DECAY_CUTOFF {
            0.0
        } else {
            (r1 * dt_sec).exp()
        };
        let e2 = if -r2 * dt_sec > DECAY_CUTOFF {
            0.0
        } else {
            (r2 * dt_sec).exp()
        };
        let disp = c1 * e1 + c2 * e2;
        let vel = c1 * r1 * e1 + c2 * r2 * e2;
        (disp, vel)
    };

    if x.is_finite() && v.is_finite() {
        (x, v)
    } else {
        (0.0, 0.0)
    }
}

/// Deterministic 1D analytical spring state preserving exact position and velocity on retargeting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringState {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub config: SpringConfig,
    anchor_ns: Option<u64>,
    anchor_value: f64,
    anchor_velocity: f64,
    last_step_ns: Option<u64>,
    cached_value: f32,
    cached_velocity: f32,
    cached_target: f32,
    cached_config: SpringConfig,
}

impl SpringState {
    pub fn settled(value: f32, config: SpringConfig) -> Self {
        let val = if value.is_finite() { value } else { 0.0 };
        Self {
            value: val,
            velocity: 0.0,
            target: val,
            config,
            anchor_ns: None,
            anchor_value: f64::from(val),
            anchor_velocity: 0.0,
            last_step_ns: None,
            cached_value: val,
            cached_velocity: 0.0,
            cached_target: val,
            cached_config: config,
        }
    }

    /// Creates a spring at `now_ns` with explicit initial position, velocity, and target.
    pub fn with_initial_state(
        value: f32,
        velocity: f32,
        target: f32,
        config: SpringConfig,
        now_ns: u64,
    ) -> Self {
        let val = if value.is_finite() { value } else { 0.0 };
        let vel = if velocity.is_finite() { velocity } else { 0.0 };
        let tgt = if target.is_finite() { target } else { val };
        Self {
            value: val,
            velocity: vel,
            target: tgt,
            config,
            anchor_ns: Some(now_ns),
            anchor_value: f64::from(val),
            anchor_velocity: f64::from(vel),
            last_step_ns: Some(now_ns),
            cached_value: val,
            cached_velocity: vel,
            cached_target: tgt,
            cached_config: config,
        }
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() <= self.config.rest_displacement
            && self.velocity.abs() <= self.config.rest_velocity
    }

    /// Pure side-effect-free settlement query at monotonic `now_ns`.
    pub fn is_settled_at_ns(&self, now_ns: u64) -> bool {
        if self.is_settled() {
            return true;
        }
        let (pos, vel) = self.evaluate_at_ns(now_ns);
        (pos as f32 - self.target).abs() <= self.config.rest_displacement
            && (vel as f32).abs() <= self.config.rest_velocity
    }

    /// Updates physical parameters without invalidating the current analytical anchor.
    pub fn set_config(&mut self, config: SpringConfig) {
        self.config = config;
        self.cached_config = config;
    }

    /// Returns the next frame wakeup timestamp in nanoseconds, or `None` when settled (zero idle).
    pub fn next_deadline_ns(&self, now_ns: u64, frame_interval_ns: Option<u64>) -> Option<u64> {
        if self.is_settled() {
            None
        } else {
            Some(frame_interval_ns.map_or(now_ns, |step| now_ns.saturating_add(step)))
        }
    }

    /// Returns an immediate VSync wakeup in ms while animating, or `None` when settled (zero idle).
    pub fn next_deadline_ms(&self, now_ms: u64) -> Option<u64> {
        if self.is_settled() {
            None
        } else {
            Some(now_ms)
        }
    }

    fn has_external_edits(&self) -> bool {
        self.value != self.cached_value
            || self.velocity != self.cached_velocity
            || self.target != self.cached_target
            || self.config != self.cached_config
    }

    fn sync_cache(&mut self) {
        self.cached_value = self.value;
        self.cached_velocity = self.velocity;
        self.cached_target = self.target;
        self.cached_config = self.config;
    }

    fn reanchor(&mut self, value: f64, velocity: f64, now_ns: u64) {
        self.anchor_ns = Some(now_ns);
        self.anchor_value = value;
        self.anchor_velocity = velocity;
        self.last_step_ns = Some(now_ns);
        self.value = value as f32;
        self.velocity = velocity as f32;
        self.sync_cache();
    }

    fn evaluate_at_ns(&self, now_ns: u64) -> (f64, f64) {
        let target = f64::from(self.target);
        let (origin_ns, x0, v0) = if self.has_external_edits() {
            (
                self.last_step_ns.unwrap_or(now_ns),
                f64::from(self.value) - target,
                f64::from(self.velocity),
            )
        } else {
            (
                self.anchor_ns.unwrap_or(now_ns),
                self.anchor_value - target,
                self.anchor_velocity,
            )
        };
        let dt_sec = now_ns.saturating_sub(origin_ns) as f64 * NANOS_TO_SECS;
        let (disp, vel) = evaluate_analytical(
            f64::from(self.config.mass),
            f64::from(self.config.stiffness),
            f64::from(self.config.damping),
            x0,
            v0,
            dt_sec,
        );
        (target + disp, vel)
    }

    /// Pure side-effect-free analytical sampling of `(value, velocity)` at monotonic `now_ns`.
    pub fn sample_ns(&self, now_ns: u64) -> (f32, f32) {
        if self.is_settled() {
            return (self.target, 0.0);
        }
        let (pos, vel) = self.evaluate_at_ns(now_ns);
        let pos_f32 = pos as f32;
        let vel_f32 = vel as f32;
        if (pos_f32 - self.target).abs() <= self.config.rest_displacement
            && vel_f32.abs() <= self.config.rest_velocity
        {
            (self.target, 0.0)
        } else {
            (pos_f32, vel_f32)
        }
    }

    /// Retargets the spring at `now_ns` while preserving exact current position and velocity.
    pub fn set_target_ns(&mut self, target: f32, now_ns: u64) {
        if !target.is_finite() {
            return;
        }
        let (cur_val, cur_vel) = if self.is_settled() && !self.has_external_edits() {
            (f64::from(self.value), f64::from(self.velocity))
        } else if self.anchor_ns.is_some() && !self.has_external_edits() {
            self.evaluate_at_ns(now_ns)
        } else {
            (f64::from(self.value), f64::from(self.velocity))
        };
        self.target = target;
        self.reanchor(cur_val, cur_vel, now_ns);
    }

    /// Retargets the spring at `now_ns` and injects an explicit gesture velocity.
    pub fn set_target_with_velocity_ns(&mut self, target: f32, velocity: f32, now_ns: u64) {
        let cur_val =
            if self.anchor_ns.is_some() && !self.has_external_edits() && !self.is_settled() {
                self.evaluate_at_ns(now_ns).0
            } else {
                f64::from(self.value)
            };
        if target.is_finite() {
            self.target = target;
        }
        let vel = if velocity.is_finite() {
            f64::from(velocity)
        } else {
            f64::from(self.velocity)
        };
        self.reanchor(cur_val, vel, now_ns);
    }

    /// Retargets the spring, snapping immediately when `reduced_motion` is active.
    pub fn set_target_respecting_reduced_motion_ns(
        &mut self,
        target: f32,
        now_ns: u64,
        reduced_motion: bool,
    ) {
        if reduced_motion {
            self.snap_ns(target, now_ns);
        } else {
            self.set_target_ns(target, now_ns);
        }
    }

    /// Snaps immediately to `value` with zero velocity (used for finger tracking or reduced motion).
    pub fn snap_ns(&mut self, value: f32, now_ns: u64) {
        if value.is_finite() {
            self.target = value;
            self.reanchor(f64::from(value), 0.0, now_ns);
        }
    }

    /// Advances the spring analytically to monotonic timestamp `now_ns`.
    /// Returns `true` if `value` changed or the spring transitioned to settled on this tick.
    pub fn step_ns(&mut self, now_ns: u64) -> bool {
        if self.has_external_edits() {
            let origin = self.last_step_ns.unwrap_or(now_ns);
            self.anchor_ns = Some(origin);
            self.anchor_value = f64::from(self.value);
            self.anchor_velocity = f64::from(self.velocity);
            self.sync_cache();
        }
        if self.is_settled() {
            let changed = self.value != self.target || self.velocity != 0.0;
            self.value = self.target;
            self.velocity = 0.0;
            self.anchor_ns = Some(now_ns);
            self.anchor_value = f64::from(self.target);
            self.anchor_velocity = 0.0;
            self.last_step_ns = Some(now_ns);
            self.sync_cache();
            return changed;
        }
        let origin_ns = match self.anchor_ns {
            Some(ts) => ts,
            None => {
                self.reanchor(f64::from(self.value), f64::from(self.velocity), now_ns);
                return false;
            }
        };
        let prev_step_ns = self.last_step_ns.unwrap_or(origin_ns);
        if now_ns <= prev_step_ns {
            self.last_step_ns = Some(prev_step_ns);
            return false;
        }

        let prev_val = self.value;
        let (pos, vel) = self.evaluate_at_ns(now_ns);
        self.value = pos as f32;
        self.velocity = vel as f32;
        self.last_step_ns = Some(now_ns);

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            self.anchor_ns = Some(now_ns);
            self.anchor_value = f64::from(self.target);
            self.anchor_velocity = 0.0;
            self.sync_cache();
            return true;
        }

        self.sync_cache();
        (self.value - prev_val).abs() > 1e-6 || !self.is_settled()
    }

    pub fn set_target(&mut self, target: f32, now_ms: u64) {
        self.set_target_ns(target, now_ms.saturating_mul(NS_PER_MS));
    }

    pub fn set_target_with_velocity(&mut self, target: f32, velocity: f32, now_ms: u64) {
        self.set_target_with_velocity_ns(target, velocity, now_ms.saturating_mul(NS_PER_MS));
    }

    pub fn snap(&mut self, value: f32, now_ms: u64) {
        self.snap_ns(value, now_ms.saturating_mul(NS_PER_MS));
    }

    pub fn step(&mut self, now_ms: u64) -> bool {
        self.step_ns(now_ms.saturating_mul(NS_PER_MS))
    }
}
