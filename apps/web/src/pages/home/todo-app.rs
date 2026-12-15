// crates/ui/src/todo_app/mod.rs — shared by GPU, Terminal and Mobile
impl Component for TodoApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let items = self.state.items.get();
        let remaining = items.iter().filter(|i| !i.completed).count();

        WidgetNode::container(vec![
            WidgetNode::text("Ironside Todo List"),
            WidgetNode::text(format!("Active: {remaining}")),
            WidgetNode::component(TodoList { items }),
        ])
    }
}
