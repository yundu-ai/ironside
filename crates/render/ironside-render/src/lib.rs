//! Ironside Renderer 协议
//!
//! 定义 Renderer 的统一接口。

use ironside_scene::RenderScene;

/// Renderer trait
pub trait Renderer {
    /// 渲染 RenderScene
    fn render(&mut self, scene: &RenderScene);

    /// 获取渲染器名称
    fn name(&self) -> &'static str;

    /// 是否支持特定功能
    fn supports(&self, feature: &str) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestRenderer;

    impl Renderer for TestRenderer {
        fn render(&mut self, _scene: &RenderScene) {
            // 测试实现
        }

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
