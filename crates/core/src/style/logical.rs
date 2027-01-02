//! Direction-aware logical style primitives, fluent builders, and LTR/RTL resolvers (ADR-0040).

use crate::geometry::{Insets, LogicalInsets};
use crate::text::TextAlign;

use super::layout::LayoutDirection;
use super::properties::{Border, BorderSides, Style};

/// Logical text alignment resolved to physical [`TextAlign::Left`] / [`TextAlign::Right`]
/// according to the active [`LayoutDirection`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogicalTextAlign {
    /// Aligns text to the inline-start edge (`Left` in LTR, `Right` in RTL).
    #[default]
    Start,
    /// Aligns text to the inline-end edge (`Right` in LTR, `Left` in RTL).
    End,
}

impl LogicalTextAlign {
    pub const fn resolve(self, direction: LayoutDirection) -> TextAlign {
        match (self, direction.is_rtl()) {
            (Self::Start, false) | (Self::End, true) => TextAlign::Left,
            (Self::End, false) | (Self::Start, true) => TextAlign::Right,
        }
    }
}

/// Direction-aware per-side border definitions (`top`, `end`, `bottom`, `start`), resolved to
/// physical [`BorderSides`] according to the active [`LayoutDirection`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LogicalBorderSides {
    pub top: Option<Border>,
    pub end: Option<Border>,
    pub bottom: Option<Border>,
    pub start: Option<Border>,
}

impl LogicalBorderSides {
    pub const fn resolve(self, direction: LayoutDirection) -> BorderSides {
        if direction.is_rtl() {
            BorderSides {
                top: self.top,
                right: self.start,
                bottom: self.bottom,
                left: self.end,
            }
        } else {
            BorderSides {
                top: self.top,
                right: self.end,
                bottom: self.bottom,
                left: self.start,
            }
        }
    }

    pub fn merge(&self, source: &Self) -> Self {
        Self {
            top: source.top.or(self.top),
            end: source.end.or(self.end),
            bottom: source.bottom.or(self.bottom),
            start: source.start.or(self.start),
        }
    }
}

pub(super) fn merge_logical_insets(
    base_physical: bool,
    source_physical: bool,
    base: Option<LogicalInsets<Option<f32>>>,
    source: Option<LogicalInsets<Option<f32>>>,
) -> Option<LogicalInsets<Option<f32>>> {
    let _ = base_physical;
    match (base, source) {
        (Some(b), Some(s)) => Some(b.merge(&s)),
        (None, Some(s)) => Some(s),
        (_, None) if source_physical => None,
        (Some(b), None) => Some(b),
        (None, None) => None,
    }
}

pub(super) fn merge_logical_borders(
    source_physical: bool,
    base: Option<LogicalBorderSides>,
    source: Option<LogicalBorderSides>,
) -> Option<LogicalBorderSides> {
    match (base, source) {
        (Some(b), Some(s)) => Some(b.merge(&s)),
        (None, Some(s)) => Some(s),
        (_, None) if source_physical => None,
        (Some(b), None) => Some(b),
        (None, None) => None,
    }
}

pub(super) fn merge_text_align(
    base_phys: Option<TextAlign>,
    base_log: Option<LogicalTextAlign>,
    src_phys: Option<TextAlign>,
    src_log: Option<LogicalTextAlign>,
) -> (Option<TextAlign>, Option<LogicalTextAlign>) {
    if src_log.is_some() {
        (src_phys, src_log)
    } else if src_phys.is_some() {
        (src_phys, None)
    } else {
        (base_phys, base_log)
    }
}

impl Style {
    // ---- Direction fluent builders ----

    pub fn direction_ltr(mut self) -> Self {
        self.direction = Some(LayoutDirection::Ltr);
        self
    }

    pub fn direction_rtl(mut self) -> Self {
        self.direction = Some(LayoutDirection::Rtl);
        self
    }

    pub fn direction_inherit(mut self) -> Self {
        self.direction = Some(LayoutDirection::Inherit);
        self
    }

    // ---- Logical padding builders ----

    pub fn padding_logical(mut self, insets: impl Into<LogicalInsets<Option<f32>>>) -> Self {
        let next = insets.into();
        self.padding_logical = Some(match self.padding_logical {
            Some(prev) => prev.merge(&next),
            None => next,
        });
        self
    }

    pub fn padding_start(mut self, v: f32) -> Self {
        let slot = self.padding_logical.get_or_insert_with(LogicalInsets::none);
        slot.start = Some(v);
        self
    }

    pub fn padding_end(mut self, v: f32) -> Self {
        let slot = self.padding_logical.get_or_insert_with(LogicalInsets::none);
        slot.end = Some(v);
        self
    }

    pub fn padding_inline(mut self, v: f32) -> Self {
        let slot = self.padding_logical.get_or_insert_with(LogicalInsets::none);
        slot.start = Some(v);
        slot.end = Some(v);
        self
    }

    pub fn padding_block(mut self, v: f32) -> Self {
        let slot = self.padding_logical.get_or_insert_with(LogicalInsets::none);
        slot.top = Some(v);
        slot.bottom = Some(v);
        self
    }

    // ---- Logical margin builders ----

    pub fn margin_logical(mut self, insets: impl Into<LogicalInsets<Option<f32>>>) -> Self {
        let next = insets.into();
        self.margin_logical = Some(match self.margin_logical {
            Some(prev) => prev.merge(&next),
            None => next,
        });
        self
    }

    pub fn margin_start(mut self, v: f32) -> Self {
        let slot = self.margin_logical.get_or_insert_with(LogicalInsets::none);
        slot.start = Some(v);
        self
    }

    pub fn margin_end(mut self, v: f32) -> Self {
        let slot = self.margin_logical.get_or_insert_with(LogicalInsets::none);
        slot.end = Some(v);
        self
    }

    pub fn margin_inline(mut self, v: f32) -> Self {
        let slot = self.margin_logical.get_or_insert_with(LogicalInsets::none);
        slot.start = Some(v);
        slot.end = Some(v);
        self
    }

    pub fn margin_block(mut self, v: f32) -> Self {
        let slot = self.margin_logical.get_or_insert_with(LogicalInsets::none);
        slot.top = Some(v);
        slot.bottom = Some(v);
        self
    }

    // ---- Logical inset (positioning) builders ----

    pub fn inset_logical(mut self, insets: impl Into<LogicalInsets<Option<f32>>>) -> Self {
        let next = insets.into();
        self.inset_logical = Some(match self.inset_logical {
            Some(prev) => prev.merge(&next),
            None => next,
        });
        self
    }

    pub fn inset_start(mut self, v: f32) -> Self {
        let slot = self.inset_logical.get_or_insert_with(LogicalInsets::none);
        slot.start = Some(v);
        self
    }

    pub fn inset_end(mut self, v: f32) -> Self {
        let slot = self.inset_logical.get_or_insert_with(LogicalInsets::none);
        slot.end = Some(v);
        self
    }

    pub fn inset_top(mut self, v: f32) -> Self {
        let slot = self.inset_logical.get_or_insert_with(LogicalInsets::none);
        slot.top = Some(v);
        self
    }

    pub fn inset_bottom(mut self, v: f32) -> Self {
        let slot = self.inset_logical.get_or_insert_with(LogicalInsets::none);
        slot.bottom = Some(v);
        self
    }

    // ---- Logical border builders ----

    pub fn border_logical(mut self, sides: LogicalBorderSides) -> Self {
        self.border_logical = Some(match self.border_logical {
            Some(prev) => prev.merge(&sides),
            None => sides,
        });
        self
    }

    pub fn border_start(mut self, border: Border) -> Self {
        let slot = self.border_logical.get_or_insert_with(Default::default);
        slot.start = Some(border);
        self
    }

    pub fn border_end(mut self, border: Border) -> Self {
        let slot = self.border_logical.get_or_insert_with(Default::default);
        slot.end = Some(border);
        self
    }

    // ---- Logical text alignment & directional icon mirroring builders ----

    pub fn text_align_logical(mut self, align: LogicalTextAlign) -> Self {
        self.text_align_logical = Some(align);
        self.text_align = None;
        self
    }

    pub fn text_align_start(self) -> Self {
        self.text_align_logical(LogicalTextAlign::Start)
    }

    pub fn text_align_end(self) -> Self {
        self.text_align_logical(LogicalTextAlign::End)
    }

    /// Marks directional vector graphics (e.g. back arrows, chevrons) for automatic horizontal
    /// mirroring when the resolved layout direction is [`LayoutDirection::Rtl`].
    pub fn auto_flip_rtl(mut self, flip: bool) -> Self {
        self.auto_flip_rtl = Some(flip);
        self
    }

    // ---- Direction-aware resolvers ----

    /// Resolves effective physical padding combining physical `padding` with logical
    /// `padding_logical` for `direction`.
    pub fn resolved_padding(&self, direction: LayoutDirection) -> Option<Insets<f32>> {
        resolve_insets_f32(self.padding, self.padding_logical, direction)
    }

    /// Resolves effective physical margin combining physical `margin` with logical
    /// `margin_logical` for `direction`.
    pub fn resolved_margin(&self, direction: LayoutDirection) -> Option<Insets<f32>> {
        resolve_insets_f32(self.margin, self.margin_logical, direction)
    }

    /// Resolves effective physical positioning inset combining physical `inset` with logical
    /// `inset_logical` for `direction`.
    pub fn resolved_inset(&self, direction: LayoutDirection) -> Option<Insets<Option<f32>>> {
        if self.inset.is_none() && self.inset_logical.is_none() {
            return None;
        }
        let base = self.inset.unwrap_or_default();
        let Some(logical) = self.inset_logical else {
            return Some(base);
        };
        let resolved = logical.resolve(direction.is_rtl());
        Some(Insets {
            top: resolved.top.or(base.top),
            right: resolved.right.or(base.right),
            bottom: resolved.bottom.or(base.bottom),
            left: resolved.left.or(base.left),
        })
    }

    /// Resolves effective physical per-side borders combining physical `border_sides` with logical
    /// `border_logical` for `direction`.
    pub fn resolved_border_sides(&self, direction: LayoutDirection) -> Option<BorderSides> {
        if self.border_sides.is_none() && self.border_logical.is_none() {
            return None;
        }
        let base = self.border_sides.unwrap_or_default();
        let Some(logical) = self.border_logical else {
            return Some(base);
        };
        let resolved = logical.resolve(direction);
        Some(BorderSides {
            top: resolved.top.or(base.top),
            right: resolved.right.or(base.right),
            bottom: resolved.bottom.or(base.bottom),
            left: resolved.left.or(base.left),
        })
    }

    /// Resolves effective physical [`TextAlign`] for `direction`, defaulting unset alignment to
    /// inline-start (`Left` in LTR, `Right` in RTL).
    pub fn resolved_text_align(&self, direction: LayoutDirection) -> TextAlign {
        if let Some(logical) = self.text_align_logical {
            logical.resolve(direction)
        } else if let Some(physical) = self.text_align {
            physical
        } else {
            LogicalTextAlign::Start.resolve(direction)
        }
    }

    /// Resolves explicit text alignment for scene metadata, preserving `None` for unset LTR text
    /// while emitting resolved `TextAlign` when explicitly set or under RTL.
    pub fn explicit_resolved_text_align(&self, direction: LayoutDirection) -> Option<TextAlign> {
        if let Some(logical) = self.text_align_logical {
            Some(logical.resolve(direction))
        } else if let Some(physical) = self.text_align {
            Some(physical)
        } else if direction.is_rtl() {
            Some(TextAlign::Right)
        } else {
            None
        }
    }
}

fn resolve_insets_f32(
    physical: Option<Insets<f32>>,
    logical: Option<LogicalInsets<Option<f32>>>,
    direction: LayoutDirection,
) -> Option<Insets<f32>> {
    if physical.is_none() && logical.is_none() {
        return None;
    }
    let base = physical.unwrap_or_else(Insets::zero);
    let Some(logical) = logical else {
        return Some(base);
    };
    let resolved = logical.resolve(direction.is_rtl());
    Some(Insets {
        top: resolved.top.unwrap_or(base.top),
        right: resolved.right.unwrap_or(base.right),
        bottom: resolved.bottom.unwrap_or(base.bottom),
        left: resolved.left.unwrap_or(base.left),
    })
}
