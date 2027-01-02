use ironside_ui::*;

struct HelloWorld(Signal<usize>);

impl Component for HelloWorld {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.0;
        rsx! {
            <Col surface p={20} gap={12}>
                <Row items-center gap={12}>
                    <Text title_md>"Count: " {count.get()}</Text>
                    <Spacer />
                    <PrimaryButton on_click={count.updater(|n| *n += 1)}>
                        "Increment"
                    </PrimaryButton>
                </Row>
                <Text muted>"Hello, Ironside! Pure-native light & dark UI."</Text>
            </Col>
        }
    }
}

fn main() {
    run_window("Ironside Hello World", 420, 180, HelloWorld(signal(0))).unwrap();
}
