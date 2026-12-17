use ironside_core::geometry::{Rect, Size};

/// Preferred side of an anchor rectangle for overlay placement (ADR-0017 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlacementSide {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

impl PlacementSide {
    pub const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// Cross-axis alignment relative to the anchor rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlacementAlign {
    #[default]
    Start,
    Center,
    End,
}

/// Configuration for [`place`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub side: PlacementSide,
    pub align: PlacementAlign,
    pub offset: f32,
    pub flip: bool,
    pub shift: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            side: PlacementSide::Bottom,
            align: PlacementAlign::Start,
            offset: 0.0,
            flip: true,
            shift: true,
        }
    }
}

impl Placement {
    pub const fn new(side: PlacementSide, align: PlacementAlign) -> Self {
        Self {
            side,
            align,
            offset: 0.0,
            flip: true,
            shift: true,
        }
    }

    pub const fn with_offset(mut self, offset: f32) -> Self {
        self.offset = offset;
        self
    }

    pub const fn with_flip(mut self, flip: bool) -> Self {
        self.flip = flip;
        self
    }

    pub const fn with_shift(mut self, shift: bool) -> Self {
        self.shift = shift;
        self
    }
}

/// Computes an overlay rectangle anchored to `anchor_rect` inside `viewport`.
///
/// Shrinks oversized content to `viewport`, flips to the opposite side when the preferred side
/// overflows along the main axis (if `placement.flip`), and shifts into `viewport` bounds (if
/// `placement.shift`).
pub fn place(
    anchor_rect: Rect<f32>,
    content_size: Size<f32>,
    viewport: Rect<f32>,
    placement: Placement,
) -> Rect<f32> {
    let vp_w = viewport.width.max(0.0);
    let vp_h = viewport.height.max(0.0);
    let width = content_size.width.max(0.0).min(vp_w);
    let height = content_size.height.max(0.0).min(vp_h);
    let fitted = Size::new(width, height);

    let preferred_pos = raw_position(
        anchor_rect,
        fitted,
        placement.side,
        placement.align,
        placement.offset,
    );
    let mut pos = preferred_pos;

    if placement.flip {
        let preferred_overflow =
            main_axis_overflow(preferred_pos, fitted, viewport, placement.side);
        if preferred_overflow > 0.0 {
            let opp_side = placement.side.opposite();
            let opp_pos = raw_position(
                anchor_rect,
                fitted,
                opp_side,
                placement.align,
                placement.offset,
            );
            let opp_overflow = main_axis_overflow(opp_pos, fitted, viewport, opp_side);
            if opp_overflow < preferred_overflow {
                pos = opp_pos;
            }
        }
    }

    if placement.shift {
        let max_x = viewport.x + (vp_w - width).max(0.0);
        let max_y = viewport.y + (vp_h - height).max(0.0);
        pos.0 = pos.0.clamp(viewport.x, max_x);
        pos.1 = pos.1.clamp(viewport.y, max_y);
    }

    Rect::new(pos.0, pos.1, width, height)
}

fn raw_position(
    anchor: Rect<f32>,
    content: Size<f32>,
    side: PlacementSide,
    align: PlacementAlign,
    offset: f32,
) -> (f32, f32) {
    match side {
        PlacementSide::Top => (
            align_1d(anchor.x, anchor.width, content.width, align),
            anchor.y - content.height - offset,
        ),
        PlacementSide::Bottom => (
            align_1d(anchor.x, anchor.width, content.width, align),
            anchor.y + anchor.height + offset,
        ),
        PlacementSide::Left => (
            anchor.x - content.width - offset,
            align_1d(anchor.y, anchor.height, content.height, align),
        ),
        PlacementSide::Right => (
            anchor.x + anchor.width + offset,
            align_1d(anchor.y, anchor.height, content.height, align),
        ),
    }
}

fn align_1d(anchor_start: f32, anchor_len: f32, content_len: f32, align: PlacementAlign) -> f32 {
    match align {
        PlacementAlign::Start => anchor_start,
        PlacementAlign::Center => anchor_start + (anchor_len - content_len) * 0.5,
        PlacementAlign::End => anchor_start + anchor_len - content_len,
    }
}

fn main_axis_overflow(
    pos: (f32, f32),
    content: Size<f32>,
    viewport: Rect<f32>,
    side: PlacementSide,
) -> f32 {
    match side {
        PlacementSide::Top => (viewport.y - pos.1).max(0.0),
        PlacementSide::Bottom => (pos.1 + content.height - (viewport.y + viewport.height)).max(0.0),
        PlacementSide::Left => (viewport.x - pos.0).max(0.0),
        PlacementSide::Right => (pos.0 + content.width - (viewport.x + viewport.width)).max(0.0),
    }
}
