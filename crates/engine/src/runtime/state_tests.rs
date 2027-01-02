use super::state::Runtime;

#[test]
fn test_runtime_creation() {
    let rt = Runtime::new();
    assert!(rt.widget_tree.is_none());
}
