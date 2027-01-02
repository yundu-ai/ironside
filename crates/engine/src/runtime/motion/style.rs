//! `Runtime` entry points for adaptive style transitions, analytical springs, keyframes,
//! staggered choreography, and declarative compositor-layer sync (ADR-0036 §3).

use std::time::Duration;

use ironside_core::geometry::Transform;
use ironside_core::style::Color;
use ironside_core::types::WidgetId;

use super::super::Runtime;
use super::choreography::{KeyframeTrack, StaggerSequence};
use super::easing::Easing;
use super::policy::TransitionSpec;
use super::spring::SpringConfig;

impl Runtime {
    pub fn set_display_refresh_rate_hz(&mut self, hz: Option<f32>) {
        match hz.filter(|v| v.is_finite() && *v > 0.0) {
            Some(valid) => {
                self.set_display_refresh_rate(super::DisplayRefreshRate::from_hz(valid));
            }
            None => self.set_adaptive_refresh_rate(),
        }
    }

    pub fn display_refresh_rate_hz(&self) -> Option<f32> {
        self.transitions.refresh_rate_hz()
    }

    pub fn motion_dirty_state(&self) -> super::MotionDirtyState {
        self.transitions.dirty_state()
    }

    pub fn take_motion_dirty_state(&mut self) -> super::MotionDirtyState {
        self.transitions.take_dirty_state()
    }

    pub fn start_scalar_transition(
        &mut self,
        id: WidgetId,
        property: impl Into<String>,
        from: f32,
        to: f32,
        spec: TransitionSpec,
    ) {
        let now_ns = self.clock.now_ns();
        self.transitions
            .start_scalar_ns(now_ns, id, property.into(), from, to, spec, 0);
    }

    pub fn start_color_transition(
        &mut self,
        id: WidgetId,
        property: impl Into<String>,
        from: Color,
        to: Color,
        spec: TransitionSpec,
    ) {
        let now_ns = self.clock.now_ns();
        self.transitions
            .start_color_ns(now_ns, id, property.into(), from, to, spec, 0);
    }

    pub fn start_transform_transition(
        &mut self,
        id: WidgetId,
        property: impl Into<String>,
        from: Transform,
        to: Transform,
        spec: TransitionSpec,
    ) {
        let now_ns = self.clock.now_ns();
        self.transitions
            .start_transform_ns(now_ns, id, property.into(), from, to, spec, 0);
    }

    /// Starts or retargets an interruptible velocity-inheriting analytical spring transition.
    pub fn start_spring_transition(
        &mut self,
        id: WidgetId,
        property: impl Into<String>,
        from: f32,
        to: f32,
        config: SpringConfig,
    ) {
        let now_ns = self.clock.now_ns();
        self.transitions
            .start_spring_ns(now_ns, id, property.into(), from, to, config, None);
    }

    /// Starts or retargets an analytical spring transition with an explicit gesture velocity.
    pub fn start_spring_transition_with_velocity(
        &mut self,
        id: WidgetId,
        property: impl Into<String>,
        from: f32,
        to: f32,
        velocity: f32,
        config: SpringConfig,
    ) {
        let now_ns = self.clock.now_ns();
        self.transitions.start_spring_ns(
            now_ns,
            id,
            property.into(),
            from,
            to,
            config,
            Some(velocity),
        );
    }

    pub fn start_keyframe_scalar(
        &mut self,
        id: WidgetId,
        property: impl Into<String>,
        track: KeyframeTrack<f32>,
    ) {
        let now_ns = self.clock.now_ns();
        self.transitions
            .start_keyframe_scalar_ns(now_ns, id, property.into(), track);
    }

    pub fn start_keyframe_color(
        &mut self,
        id: WidgetId,
        property: impl Into<String>,
        track: KeyframeTrack<Color>,
    ) {
        let now_ns = self.clock.now_ns();
        self.transitions
            .start_keyframe_color_ns(now_ns, id, property.into(), track);
    }

    pub fn start_keyframe_transform(
        &mut self,
        id: WidgetId,
        property: impl Into<String>,
        track: KeyframeTrack<Transform>,
    ) {
        let now_ns = self.clock.now_ns();
        self.transitions
            .start_keyframe_transform_ns(now_ns, id, property.into(), track);
    }

    pub fn start_stagger_scalar(
        &mut self,
        items: &[(WidgetId, f32, f32)],
        property: &str,
        sequence: StaggerSequence,
    ) {
        let now_ns = self.clock.now_ns();
        self.transitions
            .start_stagger_scalar_ns(now_ns, items, property, sequence);
    }

    pub fn sample_scalar_transition(&self, id: WidgetId, property: &str) -> Option<f32> {
        self.transitions
            .sample_scalar_ns(self.clock.now_ns(), id, property)
    }

    pub fn sample_spring_velocity(&self, id: WidgetId, property: &str) -> Option<f32> {
        self.transitions
            .sample_velocity_ns(self.clock.now_ns(), id, property)
    }

    pub fn sample_color_transition(&self, id: WidgetId, property: &str) -> Option<Color> {
        self.transitions
            .sample_color_ns(self.clock.now_ns(), id, property)
    }

    pub fn sample_transform_transition(&self, id: WidgetId, property: &str) -> Option<Transform> {
        self.transitions
            .sample_transform_ns(self.clock.now_ns(), id, property)
    }

    pub fn has_active_transitions(&self) -> bool {
        self.transitions.has_active_ns(self.clock.now_ns())
    }

    /// Scans the mounted widget tree for widgets with declarative [`ironside_core::style::StyleTransition`]
    /// and starts/updates compositor transitions whenever `opacity`, `background_color`, or `transform` changes.
    pub fn sync_declarative_transitions(&mut self) {
        let Some(tree) = self.widget_tree() else {
            return;
        };
        let now_ns = self.clock.now_ns();
        let mut stack = vec![tree.root_id()];
        let mut updates = Vec::new();
        while let Some(id) = stack.pop() {
            let Some(widget) = tree.get(id) else {
                continue;
            };
            stack.extend_from_slice(widget.children());
            let Some(style) = widget.style() else {
                continue;
            };
            let resolved = if style.states.is_some() {
                style.resolve_for_state(self.widget_state(id))
            } else {
                style.clone()
            };
            if let Some(tr) = resolved.transition
                && tr.duration_ms > 0
            {
                let spec = TransitionSpec::new(
                    Duration::from_millis(u64::from(tr.duration_ms)),
                    Easing::from(tr.easing),
                );
                updates.push((
                    id,
                    resolved.opacity.unwrap_or(1.0),
                    resolved.background_color,
                    resolved.transform.unwrap_or_else(Transform::identity),
                    spec,
                ));
            }
        }
        for (id, opacity, bg, transform, spec) in updates {
            self.transitions
                .observe_declarative(now_ns, id, opacity, bg, transform, spec);
        }
    }
}
