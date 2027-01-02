//! Pure-Rust vector data visualization controls: [`BarChart`], [`LineChart`], and [`Sparkline`],
//! rendering `VectorGraphicData` primitives with active theme tokens and clean terminal fallback.

mod plot;
mod sparkline;

pub use sparkline::Sparkline;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::semantic::{
    SemanticKey, StrokeLineCap, StrokeLineJoin, VectorColor, VectorGraphicData, VectorPrimitive,
};
use ironside_core::style::Color;

use crate::theme::{ThemeTokens, current_theme_tokens};

use plot::{bounds, chart_panel, finite, fmt_tick, push_axes, series_color, vg_circle};

/// Single labeled numeric observation in a [`ChartSeries`].
#[derive(Debug, Clone, PartialEq)]
pub struct DataPoint {
    pub label: String,
    pub value: f64,
}

impl DataPoint {
    pub fn new(label: impl Into<String>, value: f64) -> Self {
        Self {
            label: label.into(),
            value,
        }
    }
}

/// Named data series plotted by [`BarChart`] or [`LineChart`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChartSeries {
    pub name: String,
    pub points: Vec<DataPoint>,
    pub color: Option<Color>,
}

impl ChartSeries {
    pub fn new(name: impl Into<String>, points: Vec<DataPoint>) -> Self {
        Self {
            name: name.into(),
            points,
            color: None,
        }
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

/// Pure-Rust grouped bar chart backed by [`VectorGraphicData`].
#[derive(Debug, Clone)]
pub struct BarChart {
    series: Vec<ChartSeries>,
    title: Option<String>,
    width: f32,
    height: f32,
    show_legend: bool,
    show_axes: bool,
    semantic_key: Option<SemanticKey>,
}

impl BarChart {
    pub fn new(series: Vec<ChartSeries>) -> Self {
        Self {
            series,
            title: None,
            width: 360.0,
            height: 200.0,
            show_legend: true,
            show_axes: true,
            semantic_key: None,
        }
    }

    pub fn from_points(points: Vec<DataPoint>) -> Self {
        Self::new(vec![ChartSeries::new("Value", points)])
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(80.0);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(60.0);
        self
    }

    pub fn show_legend(mut self, show: bool) -> Self {
        self.show_legend = show;
        self
    }

    pub fn show_axes(mut self, show: bool) -> Self {
        self.show_axes = show;
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    /// Generates backend-agnostic [`VectorGraphicData`] for this bar chart.
    pub fn build_vector_data(&self, tokens: ThemeTokens) -> VectorGraphicData {
        let mut prims = Vec::new();
        let (px, py) = if self.show_axes {
            (42.0, 12.0)
        } else {
            (8.0, 8.0)
        };
        let pw = (self.width - px - 12.0).max(20.0);
        let ph = (self.height - py - if self.show_axes { 24.0 } else { 8.0 }).max(20.0);
        let (min_v, max_v) = bounds(&self.series, true);
        let span = (max_v - min_v).max(1e-9);
        let cats = self
            .series
            .iter()
            .map(|s| s.points.len())
            .max()
            .unwrap_or(0);
        let labels: Vec<String> = self
            .series
            .first()
            .map(|s| s.points.iter().map(|p| p.label.clone()).collect())
            .unwrap_or_default();

        if self.show_axes {
            push_axes(
                &mut prims,
                (px, py, pw, ph),
                (min_v, max_v),
                &labels,
                tokens,
            );
        }

        let zero_y = py + ph * (max_v / span) as f32;
        if cats > 0 {
            let group_w = pw / cats as f32;
            let pad = (group_w * 0.14).clamp(2.0, 10.0);
            let bar_w = ((group_w - pad * 2.0) / self.series.len().max(1) as f32).max(2.0);
            for (s_idx, s) in self.series.iter().enumerate() {
                let fill = Some(VectorColor::fixed(series_color(s_idx, s.color, tokens)));
                for (c_idx, pt) in s.points.iter().enumerate() {
                    let v = finite(pt.value);
                    let vy = py + ph * ((max_v - v) / span) as f32;
                    prims.push(VectorPrimitive::Rect {
                        x: px + c_idx as f32 * group_w + pad + s_idx as f32 * bar_w,
                        y: vy.min(zero_y),
                        width: (bar_w - 1.5).max(1.5),
                        height: (vy - zero_y).abs().max(1.0),
                        rx: Some(2.0),
                        ry: Some(2.0),
                        fill,
                        stroke: None,
                        stroke_width: None,
                        stroke_linecap: None,
                        stroke_linejoin: None,
                        label: Some(format!("{}: {}={}", s.name, pt.label, fmt_tick(v))),
                    });
                }
            }
        }

        VectorGraphicData {
            title: self.title.clone().unwrap_or_else(|| "Bar Chart".into()),
            description: Some(format!("{} series, {} categories", self.series.len(), cats)),
            view_box: [0.0, 0.0, self.width, self.height],
            primitives: prims,
        }
    }
}

impl Component for BarChart {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let vg = self.build_vector_data(tokens);
        chart_panel(
            self.title.as_deref(),
            vg,
            self.width,
            self.height,
            &self.series,
            self.show_legend,
            self.semantic_key.as_ref(),
            tokens,
        )
    }
}

/// Pure-Rust multi-series line chart backed by [`VectorGraphicData`].
#[derive(Debug, Clone)]
pub struct LineChart {
    series: Vec<ChartSeries>,
    title: Option<String>,
    width: f32,
    height: f32,
    show_legend: bool,
    show_axes: bool,
    show_points: bool,
    stroke_width: f32,
    semantic_key: Option<SemanticKey>,
}

impl LineChart {
    pub fn new(series: Vec<ChartSeries>) -> Self {
        Self {
            series,
            title: None,
            width: 360.0,
            height: 200.0,
            show_legend: true,
            show_axes: true,
            show_points: true,
            stroke_width: 2.0,
            semantic_key: None,
        }
    }

    pub fn from_points(points: Vec<DataPoint>) -> Self {
        Self::new(vec![ChartSeries::new("Series", points)])
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(80.0);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(60.0);
        self
    }

    pub fn show_legend(mut self, show: bool) -> Self {
        self.show_legend = show;
        self
    }

    pub fn show_axes(mut self, show: bool) -> Self {
        self.show_axes = show;
        self
    }

    pub fn show_points(mut self, show: bool) -> Self {
        self.show_points = show;
        self
    }

    pub fn stroke_width(mut self, w: f32) -> Self {
        if w.is_finite() && w > 0.0 {
            self.stroke_width = w;
        }
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    /// Generates backend-agnostic [`VectorGraphicData`] for this line chart.
    pub fn build_vector_data(&self, tokens: ThemeTokens) -> VectorGraphicData {
        let mut prims = Vec::new();
        let (px, py) = if self.show_axes {
            (42.0, 12.0)
        } else {
            (8.0, 8.0)
        };
        let pw = (self.width - px - 12.0).max(20.0);
        let ph = (self.height - py - if self.show_axes { 24.0 } else { 8.0 }).max(20.0);
        let (min_v, max_v) = bounds(&self.series, false);
        let span = (max_v - min_v).max(1e-9);
        let max_len = self
            .series
            .iter()
            .map(|s| s.points.len())
            .max()
            .unwrap_or(0);
        let labels: Vec<String> = self
            .series
            .first()
            .map(|s| s.points.iter().map(|p| p.label.clone()).collect())
            .unwrap_or_default();

        if self.show_axes {
            push_axes(
                &mut prims,
                (px, py, pw, ph),
                (min_v, max_v),
                &labels,
                tokens,
            );
        }

        for (s_idx, s) in self.series.iter().enumerate() {
            if s.points.is_empty() {
                continue;
            }
            let col = series_color(s_idx, s.color, tokens);
            let denom = s.points.len().saturating_sub(1).max(1) as f32;
            let coords: Vec<[f32; 2]> = s
                .points
                .iter()
                .enumerate()
                .map(|(i, pt)| {
                    let x = if s.points.len() == 1 {
                        px + pw * 0.5
                    } else {
                        px + (i as f32 / denom) * pw
                    };
                    [x, py + ph * ((max_v - finite(pt.value)) / span) as f32]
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
                    label: Some(s.name.clone()),
                });
            }
            if self.show_points {
                let r = (self.stroke_width + 1.25).min(4.5);
                for (i, &[cx, cy]) in coords.iter().enumerate() {
                    prims.push(vg_circle(
                        cx,
                        cy,
                        r,
                        col,
                        Some(format!("{}: {}", s.name, s.points[i].label)),
                    ));
                }
            }
        }

        VectorGraphicData {
            title: self.title.clone().unwrap_or_else(|| "Line Chart".into()),
            description: Some(format!("{} series, {} points", self.series.len(), max_len)),
            view_box: [0.0, 0.0, self.width, self.height],
            primitives: prims,
        }
    }
}

impl Component for LineChart {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let vg = self.build_vector_data(tokens);
        chart_panel(
            self.title.as_deref(),
            vg,
            self.width,
            self.height,
            &self.series,
            self.show_legend,
            self.semantic_key.as_ref(),
            tokens,
        )
    }
}
