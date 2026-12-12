//! Ironside Hello World 示例
//!
//! 演示基本的组件定义和挂载。

use ironside_ui::*;

struct HelloWorld {
    count: Signal<usize>,
}

impl Component for HelloWorld {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.count.get();
        WidgetNode::container(vec![
            WidgetNode::text(format!("Count: {}", count)),
            WidgetNode::container(vec![WidgetNode::text("Hello, Ironside!")]),
        ])
    }
}

fn main() {
    let _app = Application::new().with_component(HelloWorld { count: signal(0) });
    println!("Ironside Hello World!");
}
