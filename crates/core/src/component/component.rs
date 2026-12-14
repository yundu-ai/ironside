use std::any::TypeId;

use super::context::BuildContext;
use super::node::WidgetNode;

mod sealed {
    use std::any::TypeId;

    pub trait ComponentType: 'static {
        fn component_type_id(&self) -> TypeId;
    }

    impl<T: 'static> ComponentType for T {
        fn component_type_id(&self) -> TypeId {
            TypeId::of::<T>()
        }
    }
}

/// Declarative UI unit instantiated by `Runtime` into a `Widget`.
///
/// Components do not require `Send + Sync` because UI state (e.g. `Signal`) lives on the UI thread.
pub trait Component: sealed::ComponentType {
    /// Builds the declarative `WidgetNode` description for this component.
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode;

    /// Called once when the widget first enters the `WidgetTree`.
    fn on_mount(&mut self) {}

    /// Called once when the widget leaves the `WidgetTree`.
    fn on_unmount(&mut self) {}
}

impl dyn Component {
    /// Returns the concrete `TypeId` of the underlying component implementation.
    pub fn type_id(&self) -> TypeId {
        self.component_type_id()
    }
}

/// VoidComponent - a component that builds an empty node.
#[derive(Debug, Default)]
pub struct VoidComponent;

impl Component for VoidComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::Empty
    }
}
