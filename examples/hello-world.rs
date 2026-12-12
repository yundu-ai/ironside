//! Ironside Hello World 示例
//!
//! 演示基本的组件定义和使用。

use ironside_ui::*;

struct HelloWorld {
    count: Signal<usize>,
}

impl Component for HelloWorld {
    type Properties = NoProperties;
    type Message = NoMessage;

    fn default_properties() -> Self::Properties {
        NoProperties {}
    }

    fn view(&self, _props: &Self::Properties) -> WidgetNode {
        let count = self.count.get();
        WidgetNode::Container {
            id: WidgetId(1),
            children: vec![
                WidgetNode::Text {
                    id: WidgetId(2),
                    text: format!("Count: {}", count),
                },
                WidgetNode::Container {
                    id: WidgetId(3),
                    children: vec![
                        WidgetNode::Text {
                            id: WidgetId(4),
                            text: "Hello, Ironside!".to_string(),
                        },
                    ],
                },
            ],
        }
    }

    fn update(&self, _props: &mut Self::Properties, _msg: Self::Message) -> bool {
        false
    }
}

fn main() {
    let app = Application::new();
    println!("Ironside Hello World!");
}
