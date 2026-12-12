use ironside_types::WidgetId;

/// 事件枚举
#[derive(Debug, Clone)]
pub enum Event {
    Pointer(PointerEvent),
    Keyboard(KeyboardEvent),
    Focus(FocusEvent),
    Window(WindowEvent),
}

/// 指针事件
#[derive(Debug, Clone)]
pub struct PointerEvent {
    pub widget_id: WidgetId,
    pub position: (f32, f32),
    pub button: PointerButton,
}

/// 按钮类型
#[derive(Debug, Clone)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

/// 键盘事件
#[derive(Debug, Clone)]
pub struct KeyboardEvent {
    pub widget_id: WidgetId,
    pub key: Key,
    pub modifiers: Modifiers,
}

/// 键位
#[derive(Debug, Clone)]
pub enum Key {
    Character(String),
    Enter,
    Escape,
    Backspace,
    Tab,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
}

/// 修饰键
#[derive(Debug, Clone, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

/// 焦点事件
#[derive(Debug, Clone)]
pub struct FocusEvent {
    pub widget_id: WidgetId,
    pub focused: bool,
}

/// 窗口事件
#[derive(Debug, Clone)]
pub enum WindowEvent {
    Resize(u32, u32),
    Close,
    Focus,
    Blur,
}
