//! Child flattening trait backing dynamic `{expr}` blocks inside the `rsx!` macro.

use ironside_core::component::WidgetNode;

use super::Interactive;

/// Converts dynamic Rust expressions embedded inside `rsx!` container children into zero or more
/// [`WidgetNode`] entries.
///
/// Unlike [`super::IntoWidgetNode`], `Option::None` appends nothing instead of inserting a
/// `WidgetNode::Empty` placeholder, preventing unwanted flex/grid gap artifacts in conditional
/// rendering such as `{show.then(|| rsx! { <Text>"Banner"</Text> })}`.
pub trait IntoRsxChildren {
    fn append_to(self, out: &mut Vec<WidgetNode>);
}

impl IntoRsxChildren for WidgetNode {
    fn append_to(self, out: &mut Vec<WidgetNode>) {
        out.push(self);
    }
}

impl IntoRsxChildren for Interactive {
    fn append_to(self, out: &mut Vec<WidgetNode>) {
        out.push(self.into_node());
    }
}

impl IntoRsxChildren for () {
    fn append_to(self, _out: &mut Vec<WidgetNode>) {}
}

impl IntoRsxChildren for String {
    fn append_to(self, out: &mut Vec<WidgetNode>) {
        out.push(WidgetNode::text(self));
    }
}

impl IntoRsxChildren for &str {
    fn append_to(self, out: &mut Vec<WidgetNode>) {
        out.push(WidgetNode::text(self));
    }
}

impl<T: IntoRsxChildren> IntoRsxChildren for Option<T> {
    fn append_to(self, out: &mut Vec<WidgetNode>) {
        if let Some(item) = self {
            item.append_to(out);
        }
    }
}

impl<T: IntoRsxChildren> IntoRsxChildren for Vec<T> {
    fn append_to(self, out: &mut Vec<WidgetNode>) {
        out.reserve(self.len());
        for item in self {
            item.append_to(out);
        }
    }
}

impl<T: IntoRsxChildren, const N: usize> IntoRsxChildren for [T; N] {
    fn append_to(self, out: &mut Vec<WidgetNode>) {
        out.reserve(N);
        for item in self {
            item.append_to(out);
        }
    }
}
