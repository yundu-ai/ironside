//! Compact inline trend [`Sparkline`] backed by [`VectorGraphicData`].

use std::sync::Arc;

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::semantic::{
    SemanticKey, SemanticRole, StrokeLineCap, StrokeLineJoin, VectorColor, VectorGraphicData,
    VectorPrimitive,
};
use ironside_core::style::{Color, Style};

use crate::theme::{ThemeTokens, current_theme_tokens};

use super::plot::{finite, fmt_tick, vg_circle};

/// Compact inline trend [`Sparkline`] backed by [`VectorGraphicData`].
#[derive(Debug, Clone)]
pub struct Sparkline {
    values: Vec<f64>,
    width: f32,
    height: f32,
    color: Option<Color>,
    stroke_width: f32,
    show_endpoint: bool,
    label: Option<String>,
    semantic_key: Option<SemanticKey>,
}

impl Sparkline {
    pub fn new(values: Vec<f64>) -> Self {
        Self {
            values,
            width: 120.0,
            height: 28.0,
            color: None,
            stroke_width: 1.75,
            show_endpoint: true,
            label: None,
            semantic_key: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(24.0);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(12.0);
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn stroke_width(mut self, w: f32) -> Self {
        if w.is_finite() && w > 0.0 {
            self.stroke_width = w;
        }
        self
    }

    pub fn show_endpoint(mut self, show: bool) -> Self {
        self.show_endpoint = show;
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    /// Generates backend-agnostic [`VectorGraphicData`] for this sparkline.
    pub fn build_vector_data(&self, tokens: ThemeTokens) -> VectorGraphicData {
        let mut prims = Vec::new();
        let pad = 3.0_f32;
        let pw = (self.width - pad * 2.0).max(4.0);
        let ph = (self.height - pad * 2.0).max(4.0);
        let col = self.color.unwrap_or(tokens.accent_primary);
        let clean: Vec<f64> = self.values.iter().copied().map(finite).collect();
        let min_v = clean.iter().copied().fold(f64::INFINITY, f64::min);
        let max_v = clean.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let flat = (max_v - min_v).abs() < 1e-9;

        let coords: Vec<[f32; 2]> = clean
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let x = if clean.len() <= 1 {
                    pad + pw * 0.5
                } else {
                    pad + (i as f32 / (clean.len() - 1) as f32) * pw
                };
                let norm = if flat {
                    0.5
                } else {
                    (max_v - v) / (max_v - min_v)
                };
                [x, pad + ph * norm as f32]
            })
            .collect();

        if coords.len() >= 2 {
            prims.push(VectorPrimitive::Polyline {
                points: coords.clone(),
                fill: None,
                stroke: Some(VectorColor::fixed(col)),
                stroke_width: Some(self.stroke_width),
                stroke_linecap: Some(StrokeLineCap::Round),
                stroke_linejoin: Some(StrokeLineJoin::Round),
                label: Some("sparkline".into()),
            });
        }
        if self.show_endpoint
            && let Some(&[cx, cy]) = coords.last()
        {
            prims.push(vg_circle(cx, cy, 2.5, col, Some("endpoint".into())));
        }

        let summary = if clean.is_empty() {
            "empty".into()
        } else {
            format!(
                "min={}, max={}, last={}",
                fmt_tick(min_v),
                fmt_tick(max_v),
                fmt_tick(*clean.last().unwrap_or(&0.0))
            )
        };
        VectorGraphicData {
            title: self.label.clone().unwrap_or_else(|| "Sparkline".into()),
            description: Some(summary),
            view_box: [0.0, 0.0, self.width, self.height],
            primitives: prims,
        }
    }
}

impl Component for Sparkline {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let vg = self.build_vector_data(tokens);
        let summary = vg.description.clone().unwrap_or_default();
        let label = vg.title.clone();
        let mut node = WidgetNode::vector_graphic(Arc::new(vg)).with_style(Style {
            width: Some(self.width),
            height: Some(self.height),
            color: Some(self.color.unwrap_or(tokens.accent_primary)),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::VectorGraphic)
                    .with_label(label)
                    .with_value(summary),
            );
        }
        node
    }
}
