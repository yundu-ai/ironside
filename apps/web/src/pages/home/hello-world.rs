use ironside_ui::*;

struct HelloWorld {
    count: Signal<usize>,
}

impl Component for HelloWorld {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let n = self.count.get();
        WidgetNode::container(vec![
            WidgetNode::text(format!("Count: {n}")),
            WidgetNode::text("Hello, Ironside!"),
        ])
    }
}
