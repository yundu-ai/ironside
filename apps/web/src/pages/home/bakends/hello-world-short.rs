use ironside_ui::*;

struct Hello {
    count: Signal<usize>,
}

impl Component for Hello {
    fn build(&self) {
        let n = self.count.get();
        WidgetNode::text(n)
    }
}
