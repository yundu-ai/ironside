use ironside_types::WidgetId;

/// 控制事件是否继续向祖先 Widget 冒泡。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventPropagation {
    /// 继续向祖先冒泡。
    Continue,
    /// 停止向后续祖先冒泡。
    Stop,
}

/// Widget 上注册的事件处理器类型。
pub type EventHandler = Box<dyn Fn(&Event) -> EventPropagation>;

/// 事件枚举
#[derive(Debug, Clone)]
pub enum Event {
    Pointer(PointerEvent),
    Keyboard(KeyboardEvent),
    Focus(FocusEvent),
    Window(WindowEvent),
}

impl Event {
    /// 返回面向 Widget 投递事件的目标 `WidgetId`；`WindowEvent` 返回 `None`。
    pub fn target_widget_id(&self) -> Option<WidgetId> {
        match self {
            Event::Pointer(e) => Some(e.widget_id),
            Event::Keyboard(e) => Some(e.widget_id),
            Event::Focus(e) => Some(e.widget_id),
            Event::Window(_) => None,
        }
    }
}

/// 指针事件
#[derive(Debug, Clone)]
pub struct PointerEvent {
    pub widget_id: WidgetId,
    pub position: (f32, f32),
    pub button: PointerButton,
}

/// 按钮类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

/// 键盘事件
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardEvent {
    pub widget_id: WidgetId,
    pub key: Key,
    pub modifiers: Modifiers,
}

/// 键位
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

/// 焦点事件
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusEvent {
    pub widget_id: WidgetId,
    pub focused: bool,
}

/// 窗口事件
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowEvent {
    Resize(u32, u32),
    Close,
    Focus,
    Blur,
}
