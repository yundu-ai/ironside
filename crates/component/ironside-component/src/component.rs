use crate::context::BuildContext;
use crate::node::WidgetNode;

/// Declarative UI unit instantiated by `Runtime` into a `Widget`.
///
/// Components do not require `Send + Sync` because UI state (e.g. `Signal`) lives on the UI thread.
pub trait Component: 'static {
    /// Builds the declarative `WidgetNode` description for this component.
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode;

    /// Called once when the widget first enters the `WidgetTree`.
    fn on_mount(&mut self) {}

    /// Called once when the widget leaves the `WidgetTree`.
    fn on_unmount(&mut self) {}
}

/// VoidComponent - a component that builds an empty node.
#[derive(Debug, Default)]
pub struct VoidComponent;

impl Component for VoidComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::Empty
    }
}
