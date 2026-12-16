use crate::scene::RenderScene;

pub trait Renderer {
    fn render(&mut self, scene: &RenderScene);

    fn name(&self) -> &'static str;

    fn supports(&self, feature: &str) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestRenderer;

    impl Renderer for TestRenderer {
        fn render(&mut self, _scene: &RenderScene) {}

        fn name(&self) -> &'static str {
            "TestRenderer"
        }

        fn supports(&self, _feature: &str) -> bool {
            true
        }
    }

    #[test]
    fn test_renderer_name() {
        let renderer = TestRenderer;
        assert_eq!(renderer.name(), "TestRenderer");
    }
}
