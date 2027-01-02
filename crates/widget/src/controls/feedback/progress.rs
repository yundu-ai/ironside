//! Progress controls: linear [`ProgressBar`], [`SegmentedProgressBar`], and [`CircularProgress`].

use std::sync::Arc;

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{
    SemanticKey, SemanticRole, StrokeLineCap, VectorColor, VectorGraphicData, VectorPrimitive,
};
use ironside_core::style::{
    Color, FlexDirection, FlexLayout, LayoutMode, Overflow, Position, Style,
};

use crate::theme::current_theme_tokens;

/// Linear determinate or indeterminate progress bar (`SemanticRole::Progress` or `Meter`).
#[derive(Debug, Clone)]
pub struct ProgressBar {
    fraction: Option<f32>,
    indeterminate_phase: f32,
    width: f32,
    height: f32,
    track_color: Option<Color>,
    fill_color: Option<Color>,
    corner_radius: f32,
    semantic_key: Option<SemanticKey>,
    label: Option<String>,
    role: SemanticRole,
}

impl ProgressBar {
    pub fn determinate(fraction: f32) -> Self {
        Self {
            fraction: Some(sanitize_fraction(fraction)),
            indeterminate_phase: 0.0,
            width: 200.0,
            height: 8.0,
            track_color: None,
            fill_color: None,
            corner_radius: 4.0,
            semantic_key: None,
            label: None,
            role: SemanticRole::Progress,
        }
    }

    pub fn indeterminate(phase: f32) -> Self {
        Self {
            fraction: None,
            indeterminate_phase: if phase.is_finite() {
                phase.rem_euclid(1.0)
            } else {
                0.0
            },
            width: 200.0,
            height: 8.0,
            track_color: None,
            fill_color: None,
            corner_radius: 4.0,
            semantic_key: None,
            label: None,
            role: SemanticRole::Progress,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(0.0);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.0);
        self
    }

    pub fn track_color(mut self, color: Color) -> Self {
        self.track_color = Some(color);
        self
    }

    pub fn fill_color(mut self, color: Color) -> Self {
        self.fill_color = Some(color);
        self
    }

    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.corner_radius = radius.max(0.0);
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn role(mut self, role: SemanticRole) -> Self {
        self.role = role;
        self
    }
}

impl Component for ProgressBar {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let track_color = self.track_color.unwrap_or(tokens.surface_control);
        let fill_color = self.fill_color.unwrap_or(tokens.accent_primary);

        let (bar_left, bar_width, value_text) = match self.fraction {
            Some(f) => (
                0.0,
                self.width * f,
                format!("{}%", (f * 100.0).round() as u32),
            ),
            None => {
                let w = self.width * 0.3;
                let left = (self.width - w).max(0.0) * self.indeterminate_phase;
                (left, w, "indeterminate".to_string())
            }
        };

        let mut children = Vec::new();
        if bar_width > 0.0 {
            children.push(WidgetNode::container(vec![]).with_style(Style {
                position: Some(Position::Absolute),
                inset: Some(Insets::new(Some(0.0), None, None, Some(bar_left))),
                width: Some(bar_width),
                height: Some(self.height),
                background_color: Some(fill_color),
                corner_radius: Some(self.corner_radius),
                ..Style::default()
            }));
        }

        let mut node = WidgetNode::container(children).with_style(Style {
            width: Some(self.width),
            height: Some(self.height),
            background_color: Some(track_color),
            corner_radius: Some(self.corner_radius),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let mut sem = WidgetSemantics::new(key.clone(), self.role).with_value(value_text);
            if let Some(label) = &self.label {
                sem = sem.with_label(label.clone());
            }
            node = node.semantics(sem);
        }
        node
    }
}

/// Single segment in a [`SegmentedProgressBar`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgressSegment {
    pub fraction: f32,
    pub color: Option<Color>,
}

impl ProgressSegment {
    pub fn new(fraction: f32) -> Self {
        Self {
            fraction: sanitize_fraction(fraction),
            color: None,
        }
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

/// Multi-segment progress bar displaying independent completion ratios (e.g. parallel download chunks).
#[derive(Debug, Clone)]
pub struct SegmentedProgressBar {
    segments: Vec<ProgressSegment>,
    width: f32,
    height: f32,
    gap: f32,
    track_color: Option<Color>,
    fill_color: Option<Color>,
    corner_radius: f32,
    semantic_key: Option<SemanticKey>,
    label: Option<String>,
}

impl SegmentedProgressBar {
    pub fn new(segments: Vec<ProgressSegment>) -> Self {
        Self {
            segments,
            width: 240.0,
            height: 8.0,
            gap: 2.0,
            track_color: None,
            fill_color: None,
            corner_radius: 2.0,
            semantic_key: None,
            label: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(0.0);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.0);
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self
    }

    pub fn track_color(mut self, color: Color) -> Self {
        self.track_color = Some(color);
        self
    }

    pub fn fill_color(mut self, color: Color) -> Self {
        self.fill_color = Some(color);
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl Component for SegmentedProgressBar {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let track_color = self.track_color.unwrap_or(tokens.surface_control);
        let fill_color = self.fill_color.unwrap_or(tokens.accent_primary);

        let count = self.segments.len();
        let total_gap = if count > 1 {
            self.gap * (count - 1) as f32
        } else {
            0.0
        };
        let seg_width = if count > 0 {
            ((self.width - total_gap).max(0.0)) / count as f32
        } else {
            0.0
        };

        let mut segment_nodes = Vec::with_capacity(count);
        for seg in &self.segments {
            let f = sanitize_fraction(seg.fraction);
            let fill_w = seg_width * f;
            let mut inner = Vec::new();
            if fill_w > 0.0 {
                inner.push(WidgetNode::container(vec![]).with_style(Style {
                    width: Some(fill_w),
                    height: Some(self.height),
                    background_color: Some(seg.color.unwrap_or(fill_color)),
                    corner_radius: Some(self.corner_radius),
                    ..Style::default()
                }));
            }
            segment_nodes.push(WidgetNode::container(inner).with_style(Style {
                width: Some(seg_width),
                height: Some(self.height),
                background_color: Some(track_color),
                corner_radius: Some(self.corner_radius),
                overflow: Some(Overflow::Clip),
                ..Style::default()
            }));
        }

        let avg = if count > 0 {
            self.segments
                .iter()
                .map(|s| sanitize_fraction(s.fraction))
                .sum::<f32>()
                / count as f32
        } else {
            0.0
        };

        let mut node = WidgetNode::container(segment_nodes).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                gap: self.gap,
                ..FlexLayout::default()
            })),
            width: Some(self.width),
            height: Some(self.height),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let mut sem = WidgetSemantics::new(key.clone(), SemanticRole::Progress)
                .with_value(format!("{}%", (avg * 100.0).round() as u32));
            if let Some(label) = &self.label {
                sem = sem.with_label(label.clone());
            }
            node = node.semantics(sem);
        }
        node
    }
}

/// Circular progress ring rendered via [`VectorGraphicData`] (with automatic terminal summary fallback).
#[derive(Debug, Clone)]
pub struct CircularProgress {
    fraction: f32,
    size: f32,
    stroke_width: f32,
    track_color: Option<Color>,
    fill_color: Option<Color>,
    semantic_key: Option<SemanticKey>,
    label: Option<String>,
}

impl CircularProgress {
    pub fn new(fraction: f32) -> Self {
        Self {
            fraction: sanitize_fraction(fraction),
            size: 32.0,
            stroke_width: 3.0,
            track_color: None,
            fill_color: None,
            semantic_key: None,
            label: None,
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size.max(4.0);
        self
    }

    pub fn stroke_width(mut self, width: f32) -> Self {
        self.stroke_width = width.max(1.0);
        self
    }

    pub fn track_color(mut self, color: Color) -> Self {
        self.track_color = Some(color);
        self
    }

    pub fn fill_color(mut self, color: Color) -> Self {
        self.fill_color = Some(color);
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl Component for CircularProgress {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let track_color = self.track_color.unwrap_or(tokens.surface_control);
        let fill_color = self.fill_color.unwrap_or(tokens.accent_primary);

        let pct = (self.fraction * 100.0).round() as u32;
        let half = self.size * 0.5;
        let radius = (half - self.stroke_width * 0.5).max(1.0);

        let mut primitives = vec![VectorPrimitive::Circle {
            cx: half,
            cy: half,
            r: radius,
            fill: None,
            stroke: Some(VectorColor::fixed(track_color)),
            stroke_width: Some(self.stroke_width),
            stroke_linecap: Some(StrokeLineCap::Round),
            stroke_linejoin: None,
            label: Some("track".into()),
        }];

        if self.fraction >= 0.9999 {
            primitives.push(VectorPrimitive::Circle {
                cx: half,
                cy: half,
                r: radius,
                fill: None,
                stroke: Some(VectorColor::fixed(fill_color)),
                stroke_width: Some(self.stroke_width),
                stroke_linecap: Some(StrokeLineCap::Round),
                stroke_linejoin: None,
                label: Some(format!("{pct}%")),
            });
        } else if self.fraction > 0.0 {
            let angle = self.fraction * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let sx = half;
            let sy = half - radius;
            let ex = half + radius * angle.cos();
            let ey = half + radius * angle.sin();
            let large_arc = u8::from(self.fraction > 0.5);
            let d = format!(
                "M {sx:.3} {sy:.3} A {radius:.3} {radius:.3} 0 {large_arc} 1 {ex:.3} {ey:.3}"
            );
            primitives.push(VectorPrimitive::Path {
                d,
                fill: None,
                stroke: Some(VectorColor::fixed(fill_color)),
                stroke_width: Some(self.stroke_width),
                stroke_linecap: Some(StrokeLineCap::Round),
                stroke_linejoin: None,
                label: Some(format!("{pct}%")),
            });
        }

        let title = match &self.label {
            Some(label) => format!("{label}: {pct}%"),
            None => format!("Progress {pct}%"),
        };

        let graphic = Arc::new(VectorGraphicData {
            title,
            description: None,
            view_box: [0.0, 0.0, self.size, self.size],
            primitives,
        });

        let mut node = WidgetNode::vector_graphic(graphic).with_style(Style {
            width: Some(self.size),
            height: Some(self.size),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let mut sem = WidgetSemantics::new(key.clone(), SemanticRole::Progress)
                .with_value(format!("{pct}%"));
            if let Some(label) = &self.label {
                sem = sem.with_label(label.clone());
            }
            node = node.semantics(sem);
        }
        node
    }
}

fn sanitize_fraction(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
