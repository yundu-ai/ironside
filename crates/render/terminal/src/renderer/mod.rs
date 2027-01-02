mod diff;
mod paint;
mod primitives;
mod rich_text;
mod vector;

use ironside_core::render::Renderer;
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::TextModifiers;
use primitives::{LogicalRect, apply_opacity, sanitize_opacity, translate_point, translate_rect};

use crate::cell::CellBuffer;
use crate::color::TerminalColorMode;

pub use diff::TerminalCursor;

/// Terminal [`Renderer`] that rasterizes [`RenderScene`] draw calls into a double-buffered
/// in-memory [`CellBuffer`], supporting SGR text modifiers, rounded/double/thick borders, alpha
/// blending, linear gradients, hardware cursor placement, and minimal ANSI diff flushes.
#[derive(Debug, Clone)]
pub struct TerminalRenderer {
    buffer: CellBuffer,
    prev_buffer: CellBuffer,
    prev_valid: bool,
    cursor: Option<TerminalCursor>,
    prev_cursor: Option<TerminalCursor>,
    color_mode: TerminalColorMode,
    diagnostic_mode: bool,
    diagnostics: Vec<String>,
}

impl TerminalRenderer {
    /// Creates a renderer with [`TerminalColorMode::TrueColor`] and diagnostics disabled.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            buffer: CellBuffer::new(width, height),
            prev_buffer: CellBuffer::new(0, 0),
            prev_valid: false,
            cursor: None,
            prev_cursor: None,
            color_mode: TerminalColorMode::TrueColor,
            diagnostic_mode: false,
            diagnostics: Vec::new(),
        }
    }

    /// Creates a renderer using [`TerminalColorMode::detect_from_env`].
    pub fn from_env(width: usize, height: usize) -> Self {
        Self::new(width, height).with_color_mode(TerminalColorMode::detect_from_env())
    }

    pub fn with_color_mode(mut self, mode: TerminalColorMode) -> Self {
        self.color_mode = mode;
        self
    }

    /// Enables or disables recording of unsupported-feature degradation diagnostics.
    pub fn with_diagnostics(mut self, enabled: bool) -> Self {
        self.diagnostic_mode = enabled;
        self
    }

    /// Resizes the backing cell buffer, clears previous frame contents, and invalidates diff state.
    pub fn resize(&mut self, width: usize, height: usize) {
        self.buffer.resize(width, height);
        self.invalidate_diff();
    }

    /// Forces the next [`Self::flush_ansi_diff`] call to emit a full-frame redraw.
    pub fn invalidate_diff(&mut self) {
        self.prev_valid = false;
        self.prev_cursor = None;
    }

    pub const fn color_mode(&self) -> TerminalColorMode {
        self.color_mode
    }

    pub fn buffer(&self) -> &CellBuffer {
        &self.buffer
    }

    /// Returns the resolved hardware terminal cursor placement for the current frame, if any.
    pub const fn cursor(&self) -> Option<TerminalCursor> {
        self.cursor
    }

    /// Returns degradation diagnostics recorded during the most recent [`Renderer::render`] call.
    pub fn diagnostics(&self) -> &[String] {
        &self.diagnostics
    }

    pub fn to_plain_text(&self) -> String {
        self.buffer.to_plain_text()
    }

    /// Flushes the minimal ANSI diff from the previously flushed frame to the current frame at
    /// row 0, optionally wrapped in DEC Mode 2026 synchronized output markers, and commits the
    /// current buffer as the new baseline.
    ///
    /// Returns an empty string when neither cells nor cursor state changed since the last flush.
    pub fn flush_ansi_diff(&mut self, synchronized: bool) -> String {
        self.flush_ansi_diff_at_origin(0, synchronized)
    }

    /// Flushes the minimal ANSI diff anchored at terminal row `origin_row` (0-based), supporting
    /// inline viewport rendering without entering the alternate screen.
    pub fn flush_ansi_diff_at_origin(&mut self, origin_row: u16, synchronized: bool) -> String {
        let prev = self.prev_valid.then_some(&self.prev_buffer);
        let diff_frame = diff::encode_diff_frame(
            &self.buffer,
            prev,
            self.cursor,
            self.prev_cursor,
            self.color_mode,
            origin_row,
            synchronized,
        );
        if diff_frame.cells_changed {
            self.prev_buffer.copy_from(&self.buffer);
            self.prev_valid = true;
        }
        self.prev_cursor = self.cursor;
        diff_frame.output
    }

    /// Exports the full frame with ANSI SGR color and modifier escapes separated by `'\n'`.
    ///
    /// Tracks active `(fg, bg, modifiers)` per row to avoid redundant escapes, skips wide-character
    /// continuation cells, and appends [`crate::color::ANSI_RESET`] at the end of styled lines.
    pub fn to_ansi_string(&self) -> String {
        diff::encode_ansi_string(&self.buffer, self.color_mode)
    }

    fn resolve_scene_cursor(&self, scene: &RenderScene) -> Option<TerminalCursor> {
        let cursor = scene.cursor?;
        if !cursor.position.x.is_finite() || !cursor.position.y.is_finite() {
            return None;
        }
        let col = usize::try_from(cursor.position.x.floor() as i64).ok()?;
        let row = usize::try_from(cursor.position.y.floor() as i64).ok()?;
        if !self.buffer.bounds().contains(col, row) {
            return None;
        }
        Some(TerminalCursor {
            col: u16::try_from(col).ok()?,
            row: u16::try_from(row).ok()?,
            shape: cursor.shape,
        })
    }
}

impl Renderer for TerminalRenderer {
    fn render(&mut self, scene: &RenderScene) {
        #[cfg(feature = "debug")]
        let _debug_span = ironside_debug::debug_span!(
            ironside_debug::DebugLayer::Render,
            ironside_debug::DebugEventKind::FrameTiming,
            "ui.render.terminal.render",
            format!(
                "draw_calls={} grid={}x{}",
                scene.draw_calls.len(),
                self.buffer.width(),
                self.buffer.height()
            );
            "render.draw_calls" => scene.draw_calls.len(),
            "render.cols" => self.buffer.width(),
            "render.rows" => self.buffer.height(),
        );
        self.buffer.clear();
        self.diagnostics.clear();
        self.cursor = None;

        if !scene.transforms.is_empty() && self.diagnostic_mode {
            self.diagnostics.push(format!(
                "TerminalRenderer does not support Transform ({} transform op(s) ignored)",
                scene.transforms.len()
            ));
        }

        let initial_clip =
            (self.buffer.width() > 0 && self.buffer.height() > 0).then(|| self.buffer.bounds());
        let mut clip_stack = vec![initial_clip];
        let mut layer_opacity_stack = vec![1.0_f32];

        for (call_idx, call) in scene.draw_calls.iter().enumerate() {
            let active_clip = clip_stack.last().copied().flatten();
            let layer_opacity = *layer_opacity_stack.last().unwrap_or(&1.0);
            let opacity =
                (layer_opacity * sanitize_opacity(scene.opacity_for(call_idx))).clamp(0.0, 1.0);
            let draw_transform = scene.draw_transform_for(call_idx);
            let dim_mod = if opacity < 0.5 {
                TextModifiers::DIM
            } else {
                TextModifiers::NONE
            };

            match call {
                DrawCall::PushClip(clip) => {
                    if clip.corner_radius.is_finite()
                        && clip.corner_radius > 0.0
                        && self.diagnostic_mode
                    {
                        self.diagnostics.push(format!(
                            "clip corner_radius ({}) degraded to rectangular clip in TerminalRenderer",
                            clip.corner_radius
                        ));
                    }
                    let clip_rect = translate_rect(clip.rect, draw_transform);
                    let next_clip = active_clip.and_then(|current| {
                        LogicalRect::from_rect(clip_rect)
                            .and_then(|logical| logical.intersect_cell_rect(current))
                    });
                    clip_stack.push(next_clip);
                }
                DrawCall::PopClip => {
                    if clip_stack.len() > 1 {
                        clip_stack.pop();
                    }
                }
                DrawCall::Rectangle {
                    rect,
                    color,
                    corner_radius,
                    border,
                } => {
                    if corner_radius.is_finite()
                        && *corner_radius > 0.0
                        && border.is_none()
                        && self.diagnostic_mode
                    {
                        self.diagnostics.push(format!(
                            "TerminalRenderer degraded borderless corner_radius ({corner_radius}) to square fill"
                        ));
                    }
                    if opacity <= 0.01 {
                        continue;
                    }
                    if let Some(clip) = active_clip {
                        let shifted = translate_rect(*rect, draw_transform);
                        let effective_border = border.map(|mut b| {
                            b.color = apply_opacity(b.color, opacity);
                            b
                        });
                        paint::render_rectangle(
                            &mut self.buffer,
                            shifted,
                            apply_opacity(*color, opacity),
                            *corner_radius,
                            effective_border,
                            dim_mod,
                            clip,
                        );
                    }
                }
                DrawCall::Text {
                    position,
                    text,
                    color,
                    ..
                } => {
                    if opacity <= 0.01 {
                        continue;
                    }
                    if let Some(clip) = active_clip {
                        let modifiers = scene.text_modifiers_for(call_idx).union(dim_mod);
                        paint::render_text(
                            &mut self.buffer,
                            translate_point(*position, draw_transform),
                            text,
                            *color,
                            modifiers,
                            clip,
                        );
                    }
                }
                DrawCall::RichText {
                    position,
                    spans,
                    default_color,
                    ..
                } => {
                    if opacity <= 0.01 {
                        continue;
                    }
                    if let Some(clip) = active_clip {
                        let base_modifiers = scene.text_modifiers_for(call_idx).union(dim_mod);
                        let box_width = scene
                            .text_style_for(call_idx)
                            .filter(|s| !s.no_wrap)
                            .and_then(|s| s.box_width);
                        rich_text::render_rich_text(
                            &mut self.buffer,
                            translate_point(*position, draw_transform),
                            spans,
                            *default_color,
                            base_modifiers,
                            opacity,
                            box_width,
                            clip,
                        );
                    }
                }
                DrawCall::Image {
                    rect,
                    image_id,
                    alt_text,
                } => {
                    let fallback = alt_text.as_deref().filter(|s| !s.is_empty());
                    if self.diagnostic_mode {
                        if fallback.is_some() {
                            self.diagnostics.push(format!(
                                "TerminalRenderer degraded Image (image_id={}) to text fallback",
                                image_id.0
                            ));
                        } else {
                            self.diagnostics.push(format!(
                                "TerminalRenderer does not support Image (image_id={}) and ignored it",
                                image_id.0
                            ));
                        }
                    }
                    if opacity <= 0.01 {
                        continue;
                    }
                    let shifted = translate_rect(*rect, draw_transform);
                    if let (Some(clip), Some(alt)) = (active_clip, fallback)
                        && let Some(clipped) = LogicalRect::from_rect(shifted)
                            .and_then(|logical| logical.intersect_cell_rect(clip))
                        && let Ok(row) = usize::try_from(shifted.y.floor() as i64)
                    {
                        paint::write_line_at(
                            &mut self.buffer,
                            shifted.x.floor() as i64,
                            row,
                            &format!("[{alt}]"),
                            None,
                            dim_mod,
                            clipped,
                        );
                    }
                }
                DrawCall::Path { path, .. } => {
                    if self.diagnostic_mode {
                        self.diagnostics.push(format!(
                            "TerminalRenderer does not support Path ({} op(s)) and ignored it",
                            path.len()
                        ));
                    }
                }
                DrawCall::BoxShadow { .. } => {
                    if self.diagnostic_mode {
                        self.diagnostics.push(
                            "TerminalRenderer does not support BoxShadow and ignored it".into(),
                        );
                    }
                }
                DrawCall::GradientRect { rect, gradient, .. } => {
                    if opacity <= 0.01 {
                        continue;
                    }
                    if let Some(clip) = active_clip {
                        paint::render_gradient_rect(
                            &mut self.buffer,
                            translate_rect(*rect, draw_transform),
                            *gradient,
                            opacity,
                            clip,
                        );
                    }
                }
                DrawCall::RadialGradientRect {
                    rect,
                    gradient,
                    corner_radius,
                } => {
                    if self.diagnostic_mode {
                        self.diagnostics.push(
                            "TerminalRenderer degraded RadialGradientRect to solid fill".into(),
                        );
                    }
                    if opacity <= 0.01 {
                        continue;
                    }
                    if let Some(clip) = active_clip {
                        paint::render_rectangle(
                            &mut self.buffer,
                            translate_rect(*rect, draw_transform),
                            apply_opacity(gradient.start, opacity),
                            *corner_radius,
                            None,
                            dim_mod,
                            clip,
                        );
                    }
                }
                DrawCall::InsetShadow { .. } => {
                    if self.diagnostic_mode {
                        self.diagnostics.push(
                            "TerminalRenderer does not support InsetShadow and ignored it".into(),
                        );
                    }
                }
                DrawCall::PushLayer {
                    opacity: layer_op,
                    backdrop_blur,
                    ..
                } => {
                    if self.diagnostic_mode {
                        self.diagnostics.push(format!(
                            "TerminalRenderer degraded PushLayer (opacity={layer_op}, backdrop_blur={backdrop_blur}) to flattened layer"
                        ));
                    }
                    layer_opacity_stack
                        .push((layer_opacity * sanitize_opacity(*layer_op)).clamp(0.0, 1.0));
                }
                DrawCall::PopLayer => {
                    if layer_opacity_stack.len() > 1 {
                        layer_opacity_stack.pop();
                    }
                }
                DrawCall::VectorGraphic {
                    rect,
                    data,
                    current_color,
                } => {
                    if self.diagnostic_mode {
                        self.diagnostics.push(format!(
                            "TerminalRenderer degraded VectorGraphic ('{}', {} primitive(s)) to character fallback",
                            data.title,
                            data.primitives.len()
                        ));
                    }
                    if opacity <= 0.01 {
                        continue;
                    }
                    if let Some(clip) = active_clip {
                        vector::render_vector_graphic(
                            &mut self.buffer,
                            translate_rect(*rect, draw_transform),
                            data,
                            *current_color,
                            dim_mod,
                            clip,
                        );
                    }
                }
            }
        }

        self.cursor = self.resolve_scene_cursor(scene);
    }

    fn name(&self) -> &'static str {
        "TerminalRenderer"
    }

    fn supports(&self, feature: &str) -> bool {
        match feature {
            "text"
            | "text_modifiers"
            | "container"
            | "flex_layout"
            | "stack_layout"
            | "clip"
            | "color_16"
            | "keyboard"
            | "key_repeat"
            | "mouse"
            | "scroll"
            | "rounded_border"
            | "alpha_blend"
            | "gradient"
            | "diff_flush"
            | "synchronized_output"
            | "hardware_cursor"
            | "inline_viewport" => true,
            "color_256" => matches!(
                self.color_mode,
                TerminalColorMode::Ansi256 | TerminalColorMode::TrueColor
            ),
            "truecolor" => self.color_mode == TerminalColorMode::TrueColor,
            _ => false,
        }
    }
}
