//! Main WGSL shader source assembled at compile time from modular WGSL segments.

pub(crate) const MAIN_WGSL_SOURCE: &str = concat!(
    include_str!("common.wgsl"),
    "\n",
    include_str!("rect.wgsl"),
    "\n",
    include_str!("primitives.wgsl"),
);
