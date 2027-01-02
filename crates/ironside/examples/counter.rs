use ironside::prelude::*;

struct Counter(Signal<usize>);

impl Component for Counter {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.0;
        rsx! {
            <Col surface p={20} gap={12}>
                <Row items-center gap={12}>
                    <Text title_md>"Count: " {count.get()}</Text>
                    <Spacer />
                    <PrimaryButton on_click={count.updater(|n| *n += 1)}>"Increment"</PrimaryButton>
                </Row>
                <Text muted>"Pure-native Ironside counter with default AccessKit."</Text>
            </Col>
        }
    }
}

fn main() {
    run_window("Ironside Counter", 420, 180, Counter(signal(0))).unwrap();
}
