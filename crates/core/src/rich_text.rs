//! Rich text span types for inline mixed styling (bold, color, monospace) (issue 34).

use crate::style::Color;

/// Inline style overrides for a single [`TextSpan`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextSpanStyle {
    pub color: Option<Color>,
    pub background_color: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub monospace: bool,
    pub font_size: Option<f32>,
}

/// A styled segment inside a rich text paragraph.
#[derive(Debug, Clone, PartialEq)]
pub struct TextSpan {
    pub text: String,
    pub style: TextSpanStyle,
}

impl TextSpan {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: TextSpanStyle::default(),
        }
    }

    pub fn bold(mut self) -> Self {
        self.style.bold = true;
        self
    }

    pub fn italic(mut self) -> Self {
        self.style.italic = true;
        self
    }

    pub fn monospace(mut self) -> Self {
        self.style.monospace = true;
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.style.color = Some(color);
        self
    }

    pub fn background(mut self, color: Color) -> Self {
        self.style.background_color = Some(color);
        self
    }

    pub fn font_size(mut self, size: f32) -> Self {
        self.style.font_size = Some(size);
        self
    }
}

/// Joins all span texts into a single plain string for layout measurement and accessibility.
pub fn rich_text_plain(spans: &[TextSpan]) -> String {
    let total: usize = spans.iter().map(|s| s.text.len()).sum();
    let mut out = String::with_capacity(total);
    for span in spans {
        out.push_str(&span.text);
    }
    out
}
