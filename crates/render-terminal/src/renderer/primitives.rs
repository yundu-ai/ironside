use ironside_core::geometry::Rect;
use ironside_core::style::BorderStyle;

use crate::cell::CellRect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LogicalRect {
    pub(super) left: i64,
    pub(super) top: i64,
    pub(super) right: i64,
    pub(super) bottom: i64,
}

impl LogicalRect {
    pub(super) fn from_rect(rect: Rect<f32>) -> Option<Self> {
        let right_f = rect.x + rect.width;
        let bottom_f = rect.y + rect.height;
        if !rect.x.is_finite()
            || !rect.y.is_finite()
            || !rect.width.is_finite()
            || !rect.height.is_finite()
            || !right_f.is_finite()
            || !bottom_f.is_finite()
            || rect.width <= 0.0
            || rect.height <= 0.0
        {
            return None;
        }
        let left = rect.x.floor() as i64;
        let top = rect.y.floor() as i64;
        let right = right_f.floor() as i64;
        let bottom = bottom_f.floor() as i64;
        if left < right && top < bottom {
            Some(Self {
                left,
                top,
                right,
                bottom,
            })
        } else {
            None
        }
    }

    pub(super) fn intersect_cell_rect(self, clip: CellRect) -> Option<CellRect> {
        let clip_left = i64::try_from(clip.x).ok()?;
        let clip_top = i64::try_from(clip.y).ok()?;
        let clip_right = i64::try_from(clip.right()).ok()?;
        let clip_bottom = i64::try_from(clip.bottom()).ok()?;

        let left = self.left.max(clip_left);
        let top = self.top.max(clip_top);
        let right = self.right.min(clip_right);
        let bottom = self.bottom.min(clip_bottom);

        if left < right && top < bottom {
            Some(CellRect::new(
                left as usize,
                top as usize,
                (right - left) as usize,
                (bottom - top) as usize,
            ))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct BorderGlyphs {
    pub(super) top_left: char,
    pub(super) top_right: char,
    pub(super) bottom_left: char,
    pub(super) bottom_right: char,
    pub(super) horizontal: char,
    pub(super) vertical: char,
}

impl BorderGlyphs {
    pub(super) const fn for_style(style: BorderStyle) -> Self {
        match style {
            BorderStyle::Solid => Self {
                top_left: '┌',
                top_right: '┐',
                bottom_left: '└',
                bottom_right: '┘',
                horizontal: '─',
                vertical: '│',
            },
            BorderStyle::Dashed => Self {
                top_left: '┌',
                top_right: '┐',
                bottom_left: '└',
                bottom_right: '┘',
                horizontal: '┄',
                vertical: '┆',
            },
            BorderStyle::Dotted => Self {
                top_left: '┌',
                top_right: '┐',
                bottom_left: '└',
                bottom_right: '┘',
                horizontal: '┈',
                vertical: '┊',
            },
        }
    }
}
