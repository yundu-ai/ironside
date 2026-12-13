//! Ironside Platform Host
//!
//! 平台 Host、Window、Surface 等协议。

use ironside_types::Error;

/// Platform Host trait
///
/// 提供宿主环境能力，如窗口、Surface、输入等。
pub trait PlatformHost {
    /// 创建窗口
    fn create_window(&mut self, title: &str, width: u32, height: u32) -> Result<(), Error>;

    /// 显示窗口
    fn show_window(&mut self) -> Result<(), Error>;

    /// 隐藏窗口
    fn hide_window(&mut self) -> Result<(), Error>;

    /// 设置窗口标题
    fn set_window_title(&mut self, title: &str) -> Result<(), Error>;

    /// 获取窗口尺寸
    fn get_window_size(&self) -> Option<(u32, u32)>;

    /// 运行事件循环
    fn run_event_loop<F>(&mut self, callback: F) -> Result<(), Error>
    where
        F: FnMut(Event) -> bool;

    /// 请求重绘
    fn request_redraw(&mut self) -> Result<(), Error>;

    /// 退出应用
    fn exit(&mut self) -> Result<(), Error>;
}

/// 事件枚举
#[derive(Debug, Clone)]
pub enum Event {
    /// 窗口事件
    Window(WindowEvent),
    /// 输入事件
    Input(InputEvent),
    /// 生命周期事件
    Lifecycle(LifecycleEvent),
}

/// 窗口事件
#[derive(Debug, Clone)]
pub enum WindowEvent {
    Resized(u32, u32),
    Moved(i32, i32),
    CloseRequested,
    Destroyed,
    Focus,
    Blur,
    ScaleFactorChanged(f64),
}

/// 输入事件
#[derive(Debug, Clone)]
pub enum InputEvent {
    Pointer(PointerEvent),
    Keyboard(KeyboardEvent),
}

/// 指针事件
#[derive(Debug, Clone)]
pub struct PointerEvent {
    pub x: f32,
    pub y: f32,
    pub button: PointerButton,
    pub state: PointerState,
}

/// 按钮类型
#[derive(Debug, Clone)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

/// 按钮状态
#[derive(Debug, Clone)]
pub enum PointerState {
    Pressed,
    Released,
}

/// 键盘事件
#[derive(Debug, Clone)]
pub struct KeyboardEvent {
    pub key: Key,
    pub state: KeyState,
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

/// 键状态
#[derive(Debug, Clone)]
pub enum KeyState {
    Pressed,
    Released,
}

/// 修饰键
#[derive(Debug, Clone, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

/// 生命周期事件
#[derive(Debug, Clone)]
pub enum LifecycleEvent {
    Resume,
    Suspend,
    Focus,
    Blur,
    Exit,
}

/// 默认的 PlatformHost 实现（使用 winit）
#[cfg(feature = "winit")]
pub mod winit_host {
    use super::*;
    use winit::event::{ElementState, KeyboardInput, ModifiersState, VirtualKeyCode, WindowEvent};
    use winit::event_loop::{ControlFlow, EventLoop};
    use winit::window::Window;

    pub struct WinitHost {
        window: Window,
        modifiers: Modifiers,
    }

    impl WinitHost {
        pub fn new(event_loop: &EventLoop<()>, title: &str, width: u32, height: u32) -> Self {
            let window = event_loop.create_window(
                Window::default_attributes()
                    .with_title(title)
                    .with_inner_size(width, height),
            );
            Self {
                window,
                modifiers: Modifiers::default(),
            }
        }
    }

    impl PlatformHost for WinitHost {
        fn create_window(&mut self, title: &str, width: u32, height: u32) -> Result<(), Error> {
            self.window.set_title(title);
            self.window
                .set_inner_size(winit::dpi::PhysicalSize::new(width, height));
            Ok(())
        }

        fn show_window(&mut self) -> Result<(), Error> {
            self.window.set_visible(true);
            Ok(())
        }

        fn hide_window(&mut self) -> Result<(), Error> {
            self.window.set_visible(false);
            Ok(())
        }

        fn set_window_title(&mut self, title: &str) -> Result<(), Error> {
            self.window.set_title(title);
            Ok(())
        }

        fn get_window_size(&self) -> Option<(u32, u32)> {
            let size = self.window.inner_size();
            Some((size.width, size.height))
        }

        fn run_event_loop<F>(&mut self, mut callback: F) -> Result<(), Error>
        where
            F: FnMut(Event) -> bool,
        {
            let mut event_loop = EventLoop::new();
            event_loop.run(move |event, _, control_flow| {
                match event {
                    winit::event::Event::WindowEvent { event, .. } => {
                        let evt = match event {
                            WindowEvent::Resized(size) => {
                                Event::Window(WindowEvent::Resized(size.width, size.height))
                            }
                            WindowEvent::Moved(pos) => {
                                Event::Window(WindowEvent::Moved(pos.x, pos.y))
                            }
                            WindowEvent::CloseRequested => {
                                Event::Window(WindowEvent::CloseRequested)
                            }
                            WindowEvent::Destroyed => Event::Window(WindowEvent::Destroyed),
                            WindowEvent::Focused => Event::Window(WindowEvent::Focus),
                            WindowEvent::Unfocused => Event::Window(WindowEvent::Blur),
                            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                                Event::Window(WindowEvent::ScaleFactorChanged(scale_factor))
                            }
                            WindowEvent::MouseInput { button, state, .. } => {
                                let button = match button {
                                    winit::event::MouseButton::Left => PointerButton::Left,
                                    winit::event::MouseButton::Middle => PointerButton::Middle,
                                    winit::event::MouseButton::Right => PointerButton::Right,
                                    _ => return,
                                };
                                let state = match state {
                                    ElementState::Pressed => PointerState::Pressed,
                                    ElementState::Released => PointerState::Released,
                                };
                                Event::Input(InputEvent::Pointer(PointerEvent {
                                    x: 0.0,
                                    y: 0.0,
                                    button,
                                    state,
                                }))
                            }
                            WindowEvent::KeyboardInput { input, .. } => {
                                if let Some(virtual_key) = input.virtual_keycode {
                                    let key = match virtual_key {
                                        VirtualKeyCode::Space => Key::Character(" ".to_string()),
                                        VirtualKeyCode::Return => Key::Enter,
                                        VirtualKeyCode::Escape => Key::Escape,
                                        VirtualKeyCode::Back => Key::Backspace,
                                        VirtualKeyCode::Tab => Key::Tab,
                                        VirtualKeyCode::Up => Key::ArrowUp,
                                        VirtualKeyCode::Down => Key::ArrowDown,
                                        VirtualKeyCode::Left => Key::ArrowLeft,
                                        VirtualKeyCode::Right => Key::ArrowRight,
                                        VirtualKeyCode::A => Key::Character("A".to_string()),
                                        VirtualKeyCode::B => Key::Character("B".to_string()),
                                        VirtualKeyCode::C => Key::Character("C".to_string()),
                                        VirtualKeyCode::D => Key::Character("D".to_string()),
                                        VirtualKeyCode::E => Key::Character("E".to_string()),
                                        VirtualKeyCode::F => Key::Character("F".to_string()),
                                        VirtualKeyCode::G => Key::Character("G".to_string()),
                                        VirtualKeyCode::H => Key::Character("H".to_string()),
                                        VirtualKeyCode::I => Key::Character("I".to_string()),
                                        VirtualKeyCode::J => Key::Character("J".to_string()),
                                        VirtualKeyCode::K => Key::Character("K".to_string()),
                                        VirtualKeyCode::L => Key::Character("L".to_string()),
                                        VirtualKeyCode::M => Key::Character("M".to_string()),
                                        VirtualKeyCode::N => Key::Character("N".to_string()),
                                        VirtualKeyCode::O => Key::Character("O".to_string()),
                                        VirtualKeyCode::P => Key::Character("P".to_string()),
                                        VirtualKeyCode::Q => Key::Character("Q".to_string()),
                                        VirtualKeyCode::R => Key::Character("R".to_string()),
                                        VirtualKeyCode::S => Key::Character("S".to_string()),
                                        VirtualKeyCode::T => Key::Character("T".to_string()),
                                        VirtualKeyCode::U => Key::Character("U".to_string()),
                                        VirtualKeyCode::V => Key::Character("V".to_string()),
                                        VirtualKeyCode::W => Key::Character("W".to_string()),
                                        VirtualKeyCode::X => Key::Character("X".to_string()),
                                        VirtualKeyCode::Y => Key::Character("Y".to_string()),
                                        VirtualKeyCode::Z => Key::Character("Z".to_string()),
                                        _ => return,
                                    };
                                    let state = match input.state {
                                        ElementState::Pressed => KeyState::Pressed,
                                        ElementState::Released => KeyState::Released,
                                    };
                                    Event::Input(InputEvent::Keyboard(KeyboardEvent {
                                        key,
                                        state,
                                        modifiers: self.modifiers.clone(),
                                    }))
                                } else {
                                    return;
                                }
                            }
                            WindowEvent::ModifiersChanged(state) => {
                                self.modifiers = Modifiers {
                                    shift: state.shift(),
                                    ctrl: state.ctrl(),
                                    alt: state.alt(),
                                    meta: state.super_key(),
                                };
                                return;
                            }
                            _ => return,
                        };
                        callback(evt);
                    }
                    winit::event::Event::LoopDestroyed => {
                        callback(Event::Lifecycle(LifecycleEvent::Exit));
                    }
                    _ => {}
                }
                *control_flow = ControlFlow::Wait;
            });
            Ok(())
        }

        fn request_redraw(&mut self) -> Result<(), Error> {
            self.window.request_redraw();
            Ok(())
        }

        fn exit(&mut self) -> Result<(), Error> {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_modifiers_default() {
        let m = Modifiers::default();
        assert!(!m.shift);
        assert!(!m.ctrl);
        assert!(!m.alt);
        assert!(!m.meta);
    }
}
