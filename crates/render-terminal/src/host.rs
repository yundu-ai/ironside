//! 终端输入映射、离线协调器（[`TerminalApp`]）与基于 `crossterm` 的真实 TTY 宿主（[`TerminalHost`]）。

use std::cell::RefCell;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use crossterm::event::{
    self, Event as CrosstermEvent, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use crossterm::{cursor, execute, terminal};
use ironside_core::component::Component;
use ironside_core::geometry::{Point, Size};
use ironside_core::render::Renderer;
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::{
    ChangeSubscription, Event, Key, Modifiers, PointerButton, PointerEvent, Runtime, WidgetChanges,
};

use crate::color::TerminalColorMode;
use crate::measurer::TerminalTextMeasurer;
use crate::renderer::TerminalRenderer;

/// 归一化后的终端输入事件（独立于具体 TTY 库）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalInput {
    /// 键盘按键按下事件。
    Key { key: Key, modifiers: Modifiers },
    /// 鼠标点击事件（终端单元格坐标 `(col, row)`）。
    Click {
        col: u16,
        row: u16,
        button: PointerButton,
    },
    /// 终端视口尺寸变更事件（列数与行数）。
    Resize { cols: u16, rows: u16 },
}

/// 将 `crossterm` 原始事件映射为 [`TerminalInput`]；不支持或应忽略的事件返回 `None`。
///
/// 仅处理 [`KeyEventKind::Press`] 与 [`MouseEventKind::Down`]，避免 Windows 平台上的重复按键释放事件。
pub fn map_crossterm_event(event: CrosstermEvent) -> Option<TerminalInput> {
    match event {
        CrosstermEvent::Key(key_event) => {
            if key_event.kind != KeyEventKind::Press {
                return None;
            }
            let mut modifiers = Modifiers {
                shift: key_event.modifiers.contains(KeyModifiers::SHIFT),
                ctrl: key_event.modifiers.contains(KeyModifiers::CONTROL),
                alt: key_event.modifiers.contains(KeyModifiers::ALT),
                meta: key_event.modifiers.contains(KeyModifiers::SUPER),
            };
            let key = match key_event.code {
                KeyCode::Char(c) => Key::Character(c.to_string()),
                KeyCode::Enter => Key::Enter,
                KeyCode::Esc => Key::Escape,
                KeyCode::Backspace => Key::Backspace,
                KeyCode::Tab => Key::Tab,
                KeyCode::BackTab => {
                    modifiers.shift = true;
                    Key::Tab
                }
                KeyCode::Up => Key::ArrowUp,
                KeyCode::Down => Key::ArrowDown,
                KeyCode::Left => Key::ArrowLeft,
                KeyCode::Right => Key::ArrowRight,
                _ => return None,
            };
            Some(TerminalInput::Key { key, modifiers })
        }
        CrosstermEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(btn),
            column,
            row,
            ..
        }) => {
            let button = match btn {
                MouseButton::Left => PointerButton::Left,
                MouseButton::Middle => PointerButton::Middle,
                MouseButton::Right => PointerButton::Right,
            };
            Some(TerminalInput::Click {
                col: column,
                row,
                button,
            })
        }
        CrosstermEvent::Resize(cols, rows) => Some(TerminalInput::Resize { cols, rows }),
        _ => None,
    }
}

/// 纯内存、零 TTY 依赖的终端应用协调器。
///
/// 串联 `Runtime`、`LayoutTree(TerminalTextMeasurer)`、`SceneBuilder` 与 `TerminalRenderer`，
/// 负责将 [`TerminalInput`] 路由到焦点/事件闭环并按需刷新 [`TerminalRenderer`] 画布。
pub struct TerminalApp {
    runtime: Runtime,
    layout: LayoutTree,
    renderer: TerminalRenderer,
    measurer: TerminalTextMeasurer,
    pending_changes: Rc<RefCell<WidgetChanges>>,
    _change_sub: ChangeSubscription,
    viewport: Size<f32>,
}

impl TerminalApp {
    /// 挂载根组件并完成首帧布局与渲染。
    pub fn new<C: Component>(root: C, cols: u16, rows: u16, color_mode: TerminalColorMode) -> Self {
        let mut runtime = Runtime::new();
        let pending_changes = Rc::new(RefCell::new(WidgetChanges::default()));
        let changes_sink = Rc::clone(&pending_changes);
        let _change_sub = runtime.subscribe_changes(move |changes| {
            changes_sink.borrow_mut().merge(
                changes.added.iter().copied(),
                changes.removed.iter().copied(),
                changes.rebuilt.iter().copied(),
            );
        });

        runtime.mount(root);

        let viewport = Size::new(f32::from(cols), f32::from(rows));
        let measurer = TerminalTextMeasurer;
        let layout = LayoutTree::new();
        let renderer =
            TerminalRenderer::new(usize::from(cols), usize::from(rows)).with_color_mode(color_mode);

        let mut app = Self {
            runtime,
            layout,
            renderer,
            measurer,
            pending_changes,
            _change_sub,
            viewport,
        };
        if let Some(tree) = app.runtime.widget_tree() {
            app.layout.sync_widget_tree(tree);
            app.recompute_and_render();
        }
        app
    }

    /// 将焦点移动到下一个可聚焦节点并在触发变更时刷新画面。
    pub fn focus_next(&mut self) -> Option<ironside_core::types::WidgetId> {
        let next = self.runtime.focus_next();
        self.flush_frame();
        next
    }

    /// 处理一条归一化终端输入事件；若画布已重新渲染则返回 `true`。
    pub fn handle_input(&mut self, input: TerminalInput) -> bool {
        match input {
            TerminalInput::Resize { cols, rows } => {
                self.viewport = Size::new(f32::from(cols), f32::from(rows));
                self.renderer.resize(usize::from(cols), usize::from(rows));
                self.runtime.update();
                let changes = std::mem::take(&mut *self.pending_changes.borrow_mut());
                if let Some(tree) = self.runtime.widget_tree() {
                    if !changes.is_empty() {
                        self.layout.sync_changes(tree, &changes);
                    }
                    self.recompute_and_render();
                }
                true
            }
            TerminalInput::Click { col, row, button } => {
                let hit = self.runtime.widget_tree().and_then(|tree| {
                    self.layout
                        .hit_test(tree, Point::new(f32::from(col) + 0.5, f32::from(row) + 0.5))
                });
                match hit {
                    Some(hit_id) => {
                        let focus_target = self.runtime.nearest_focusable(hit_id);
                        let _ = self.runtime.set_focus(focus_target);
                        let _ = self.runtime.dispatch_event(Event::Pointer(PointerEvent {
                            widget_id: hit_id,
                            position: (f32::from(col), f32::from(row)),
                            button,
                        }));
                    }
                    None => {
                        let _ = self.runtime.set_focus(None);
                    }
                }
                self.flush_frame()
            }
            TerminalInput::Key { key, modifiers } => {
                let _ = self.runtime.dispatch_keyboard(key, modifiers);
                self.flush_frame()
            }
        }
    }

    /// 执行一次 `Runtime::update()`；若产生 Widget 变更则增量同步布局并重绘画面，返回是否重绘。
    pub fn flush_frame(&mut self) -> bool {
        self.runtime.update();
        let changes = std::mem::take(&mut *self.pending_changes.borrow_mut());
        if changes.is_empty() {
            return false;
        }
        let Some(tree) = self.runtime.widget_tree() else {
            return false;
        };
        self.layout.sync_changes(tree, &changes);
        self.recompute_and_render();
        true
    }

    fn recompute_and_render(&mut self) {
        if let Some(tree) = self.runtime.widget_tree() {
            self.layout.compute(self.viewport, &self.measurer);
            let scene = SceneBuilder::build(tree, &self.layout);
            self.renderer.render(&scene);
        }
    }

    /// 只读访问底层 [`Runtime`]。
    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    /// 只读访问底层 [`LayoutTree`]。
    pub fn layout(&self) -> &LayoutTree {
        &self.layout
    }

    /// 只读访问底层 [`TerminalRenderer`]。
    pub fn renderer(&self) -> &TerminalRenderer {
        &self.renderer
    }

    /// 返回当前逻辑视口尺寸（列 × 行）。
    pub const fn viewport(&self) -> Size<f32> {
        self.viewport
    }
}

/// RAII 终端状态守卫：进入原始模式、备用屏幕与鼠标捕获，作用域退出或 panic 展开时可靠还原。
struct TtyGuard;

impl TtyGuard {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let mut stdout = io::stdout();
        if let Err(err) = execute!(
            stdout,
            terminal::EnterAlternateScreen,
            event::EnableMouseCapture,
            cursor::Hide
        ) {
            let _ = terminal::disable_raw_mode();
            return Err(err);
        }
        Ok(Self)
    }
}

impl Drop for TtyGuard {
    fn drop(&mut self) {
        let mut stdout = io::stdout();
        let _ = execute!(
            stdout,
            cursor::Show,
            event::DisableMouseCapture,
            terminal::LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

/// 基于 `crossterm` 的真实 TTY 交互宿主。
pub struct TerminalHost;

impl TerminalHost {
    /// 在当前终端启动交互式事件循环，按 `Esc` 或 `Ctrl+C` 干净退出并恢复终端状态。
    pub fn run<C: Component>(root: C) -> io::Result<()> {
        let (_tx, rx) = mpsc::channel::<()>();
        Self::run_with_wakeup(root, rx, || false)
    }

    /// 启动支持外部异步变更唤醒的终端交互循环（多路复用 TTY 输入与外部内核变更通知）。
    ///
    /// 当外部线程（例如 AI Agent 提交 `Action`）通过通道发送唤醒信号时，主循环立即调用
    /// `on_external_wake` 同步本地快照并刷新画面，无需用户手动按键。
    pub fn run_with_wakeup<C, F>(
        root: C,
        wakeup_rx: mpsc::Receiver<()>,
        mut on_external_wake: F,
    ) -> io::Result<()>
    where
        C: Component,
        F: FnMut() -> bool,
    {
        let _guard = TtyGuard::enter()?;
        let (cols, rows) = terminal::size()?;
        let mut app = TerminalApp::new(root, cols, rows, TerminalColorMode::detect_from_env());
        app.focus_next();

        let mut stdout = io::stdout();
        write_frame(&mut stdout, app.renderer())?;

        loop {
            let mut woke = false;
            while wakeup_rx.try_recv().is_ok() {
                woke = true;
            }
            if woke && on_external_wake() && app.flush_frame() {
                write_frame(&mut stdout, app.renderer())?;
            }

            if !event::poll(Duration::from_millis(16))? {
                continue;
            }
            let raw_event = event::read()?;
            let Some(input) = map_crossterm_event(raw_event) else {
                continue;
            };
            if should_exit(&input) {
                break;
            }
            if app.handle_input(input) {
                write_frame(&mut stdout, app.renderer())?;
            }
        }

        Ok(())
    }
}

fn should_exit(input: &TerminalInput) -> bool {
    matches!(
        input,
        TerminalInput::Key {
            key: Key::Escape,
            ..
        }
    ) || matches!(
        input,
        TerminalInput::Key {
            key: Key::Character(ch),
            modifiers,
        } if modifiers.ctrl && ch.eq_ignore_ascii_case("c")
    )
}

fn write_frame(out: &mut impl Write, renderer: &TerminalRenderer) -> io::Result<()> {
    let frame = renderer.to_ansi_string().replace('\n', "\r\n");
    execute!(out, cursor::MoveTo(0, 0))?;
    out.write_all(frame.as_bytes())?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_exit_matches_escape_and_ctrl_c_only() {
        assert!(should_exit(&TerminalInput::Key {
            key: Key::Escape,
            modifiers: Modifiers::default(),
        }));
        assert!(should_exit(&TerminalInput::Key {
            key: Key::Character("c".into()),
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::default()
            },
        }));
        assert!(should_exit(&TerminalInput::Key {
            key: Key::Character("C".into()),
            modifiers: Modifiers {
                ctrl: true,
                shift: true,
                ..Modifiers::default()
            },
        }));
        assert!(!should_exit(&TerminalInput::Key {
            key: Key::Character("c".into()),
            modifiers: Modifiers::default(),
        }));
        assert!(!should_exit(&TerminalInput::Resize { cols: 80, rows: 24 }));
    }

    #[test]
    fn write_frame_moves_cursor_home_and_converts_newlines_to_crlf() {
        let renderer = TerminalRenderer::new(3, 2);
        let mut out = Vec::new();
        write_frame(&mut out, &renderer).unwrap();
        let written = String::from_utf8(out).unwrap();
        assert!(written.starts_with("\x1b[1;1H"));
        assert!(written.ends_with("   \r\n   "));
    }
}
