use std::cell::RefCell;

use common::{
    assert_geom, assert_rect_approx, fixed_box, flex_col, flex_row, id, measurer_10x20, stack_style,
};
use ironside_core::geometry::{Insets, Point, Rect, Size};
use ironside_core::style::Style;
use ironside_engine::layout::{
    ComputedGeometry, Constraints, FlexAlign, FlexDirection, FlexLayout, LayoutMode, LayoutTree,
    MonospaceTextMeasurer, Overflow, StackAlign, TextMeasurer,
};

mod part_1;
mod part_2;
mod part_3;

#[allow(dead_code)]
mod common {
    include!("../common/mod.rs");
}
