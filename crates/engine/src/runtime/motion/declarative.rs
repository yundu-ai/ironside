//! Declarative observation, sampling, and keyframe/stagger builders for [`MotionEngine`].

use std::time::Duration;

use ironside_core::geometry::Transform;
use ironside_core::style::Color;
use ironside_core::types::WidgetId;

use super::choreography::{Keyframe, KeyframeTrack, StaggerSequence};
use super::easing::Easing;
use super::engine::{LastObservedStyle, MotionEngine};
use super::policy::TransitionSpec;
use super::tracks::TrackPayload;

impl MotionEngine {
    pub fn start_keyframe_scalar_ns(
        &mut self,
        now_ns: u64,
        id: WidgetId,
        property: String,
        track: KeyframeTrack<f32>,
    ) {
        if self.reduced_motion() {
            let start = track.initial_value().unwrap_or(0.0);
            let end = track.final_value().unwrap_or(start);
            let spec = TransitionSpec::new(track.duration(), Easing::Linear);
            self.start_scalar_ns(now_ns, id, property, start, end, spec, 0);
            return;
        }
        self.insert_track(
            now_ns,
            id,
            property,
            TrackPayload::KeyframeScalar {
                started_at_ns: now_ns,
                track,
            },
        );
    }

    pub fn start_keyframe_color_ns(
        &mut self,
        now_ns: u64,
        id: WidgetId,
        property: String,
        track: KeyframeTrack<Color>,
    ) {
        if self.reduced_motion() {
            let start = track.initial_value().unwrap_or_else(Color::black);
            let end = track.final_value().unwrap_or(start);
            let spec = TransitionSpec::new(track.duration(), Easing::Linear);
            self.start_color_ns(now_ns, id, property, start, end, spec, 0);
            return;
        }
        self.insert_track(
            now_ns,
            id,
            property,
            TrackPayload::KeyframeColor {
                started_at_ns: now_ns,
                track,
            },
        );
    }

    pub fn start_keyframe_transform_ns(
        &mut self,
        now_ns: u64,
        id: WidgetId,
        property: String,
        track: KeyframeTrack<Transform>,
    ) {
        if self.reduced_motion() {
            let end = track.final_value().unwrap_or_else(Transform::identity);
            let reduced = KeyframeTrack::new(Duration::ZERO, vec![Keyframe::new(1.0, end)]);
            self.insert_track(
                now_ns,
                id,
                property,
                TrackPayload::KeyframeTransform {
                    started_at_ns: now_ns,
                    track: reduced,
                },
            );
            return;
        }
        self.insert_track(
            now_ns,
            id,
            property,
            TrackPayload::KeyframeTransform {
                started_at_ns: now_ns,
                track,
            },
        );
    }

    pub fn start_stagger_scalar_ns(
        &mut self,
        now_ns: u64,
        items: &[(WidgetId, f32, f32)],
        property: &str,
        sequence: StaggerSequence,
    ) {
        let spec = TransitionSpec::new(sequence.item_duration, sequence.easing);
        for (idx, &(id, from, to)) in items.iter().enumerate() {
            let delay_ns = sequence.item_start_ns(idx);
            self.start_scalar_ns(now_ns, id, property.to_string(), from, to, spec, delay_ns);
        }
    }

    pub(crate) fn observe_declarative(
        &mut self,
        now_ns: u64,
        id: WidgetId,
        opacity: f32,
        background_color: Option<Color>,
        transform: Transform,
        spec: TransitionSpec,
    ) {
        let current = LastObservedStyle {
            opacity,
            background_color,
            transform,
        };
        if let Some(prev) = self.observed.insert(id, current) {
            if (prev.opacity - opacity).abs() > 1e-3 {
                let start = self
                    .sample_scalar_ns(now_ns, id, "opacity")
                    .unwrap_or(prev.opacity);
                self.start_scalar_ns(now_ns, id, "opacity".to_string(), start, opacity, spec, 0);
            }
            if let (Some(prev_bg), Some(next_bg)) = (prev.background_color, background_color)
                && prev_bg != next_bg
            {
                let start = self
                    .sample_color_ns(now_ns, id, "background_color")
                    .unwrap_or(prev_bg);
                self.start_color_ns(
                    now_ns,
                    id,
                    "background_color".to_string(),
                    start,
                    next_bg,
                    spec,
                    0,
                );
            }
            if prev.transform != transform {
                let start = self
                    .sample_transform_ns(now_ns, id, "transform")
                    .unwrap_or(prev.transform);
                self.start_transform_ns(
                    now_ns,
                    id,
                    "transform".to_string(),
                    start,
                    transform,
                    spec,
                    0,
                );
            }
        }
    }

    pub fn sample_scalar_ns(&self, now_ns: u64, id: WidgetId, property: &str) -> Option<f32> {
        self.tracks
            .get(&(id, property.to_string()))?
            .sample_scalar(now_ns)
    }

    pub fn sample_velocity_ns(&self, now_ns: u64, id: WidgetId, property: &str) -> Option<f32> {
        self.tracks
            .get(&(id, property.to_string()))?
            .sample_velocity(now_ns)
    }

    pub fn sample_color_ns(&self, now_ns: u64, id: WidgetId, property: &str) -> Option<Color> {
        self.tracks
            .get(&(id, property.to_string()))?
            .sample_color(now_ns)
    }

    pub fn sample_transform_ns(
        &self,
        now_ns: u64,
        id: WidgetId,
        property: &str,
    ) -> Option<Transform> {
        self.tracks
            .get(&(id, property.to_string()))?
            .sample_transform(now_ns)
    }
}
