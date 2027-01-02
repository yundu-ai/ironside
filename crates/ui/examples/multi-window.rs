//! Multi-window desktop GPU acceptance example: primary window + frameless always-on-top drop
//! target child window + independent child status window sharing reactive `Signal`s.
//!
//! Run: `cargo run -p ironside-ui --example multi-window --locked`

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use std::cell::RefCell;
    use std::rc::Rc;

    use ironside_core::component::{
        BuildContext, Component, DropPayload, Event, EventPropagation, ExternalDropKind, WidgetNode,
    };
    use ironside_platform::{WindowConfig, WindowController, WindowHandle};
    use ironside_reactivity::Signal;
    use ironside_ui::desktop_host::{
        CloseAction, DesktopEventProxy, HostExtensionHooks, WinitHost,
    };
    use ironside_widget::{current_theme_tokens, rsx};

    #[derive(Debug, Clone)]
    enum AppCommand {
        OpenDropTarget,
        OpenProgress,
        DragDropTarget,
        CloseDropTarget,
    }

    struct MainWindow {
        status: Signal<String>,
        proxy: Rc<RefCell<Option<DesktopEventProxy<AppCommand>>>>,
    }

    impl Component for MainWindow {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let tokens = current_theme_tokens();
            let p1 = Rc::clone(&self.proxy);
            let p2 = Rc::clone(&self.proxy);
            rsx! {
                <Col gap={12} p={18} bg={tokens.surface_canvas}>
                    <Text color={tokens.text_title} font-size={18}>"Ironside Multi-Window Demo"</Text>
                    <Text color={tokens.text_muted} font-size={13}>{self.status.get()}</Text>
                    <Row gap={10}>
                        <Button
                            on_click={move || {
                                if let Some(p) = p1.borrow().as_ref() {
                                    let _ = p.send_custom(AppCommand::OpenDropTarget);
                                }
                            }}
                        >
                            "打开置顶无边框拖放窗"
                        </Button>
                        <Button
                            on_click={move || {
                                if let Some(p) = p2.borrow().as_ref() {
                                    let _ = p.send_custom(AppCommand::OpenProgress);
                                }
                            }}
                        >
                            "打开独立进度子窗"
                        </Button>
                    </Row>
                </Col>
            }
        }
    }

    struct DropTargetWindow {
        status: Signal<String>,
        proxy: Rc<RefCell<Option<DesktopEventProxy<AppCommand>>>>,
    }

    impl Component for DropTargetWindow {
        fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
            let status = self.status;
            ctx.on_event(move |ev| {
                if let Event::ExternalDrop(drop) = ev
                    && let ExternalDropKind::Drop {
                        payload: DropPayload::Files(files),
                        ..
                    } = &drop.kind
                {
                    let names: Vec<_> = files.iter().map(|f| f.name.as_str()).collect();
                    status.set(format!("拖放窗收到文件: {}", names.join(", ")));
                    return EventPropagation::Stop;
                }
                EventPropagation::Continue
            });

            let tokens = current_theme_tokens();
            let p_drag = Rc::clone(&self.proxy);
            let p_close = Rc::clone(&self.proxy);
            rsx! {
                <Col gap={8} p={12} bg={tokens.surface_panel}>
                    <Text color={tokens.text_title} font-size={13}>"悬浮拖放篮（置顶 / 无边框）"</Text>
                    <Text color={tokens.text_muted} font-size={12}>"将文件拖入此窗口"</Text>
                    <Row gap={8}>
                        <Button
                            on_click={move || {
                                if let Some(p) = p_drag.borrow().as_ref() {
                                    let _ = p.send_custom(AppCommand::DragDropTarget);
                                }
                            }}
                        >
                            "拖动窗口"
                        </Button>
                        <Button
                            on_click={move || {
                                if let Some(p) = p_close.borrow().as_ref() {
                                    let _ = p.send_custom(AppCommand::CloseDropTarget);
                                }
                            }}
                        >
                            "关闭"
                        </Button>
                    </Row>
                </Col>
            }
        }
    }

    struct ProgressChildWindow {
        status: Signal<String>,
    }

    impl Component for ProgressChildWindow {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let tokens = current_theme_tokens();
            rsx! {
                <Col gap={8} p={16} bg={tokens.surface_canvas}>
                    <Text color={tokens.text_title} font-size={15}>"独立进度子窗"</Text>
                    <Text color={tokens.text_primary} font-size={13}>{self.status.get()}</Text>
                </Col>
            }
        }
    }

    pub fn run() {
        let status = Signal::new("就绪：点击按钮打开子窗口，关闭子窗口不会退出主程序".to_string());
        let proxy_slot: Rc<RefCell<Option<DesktopEventProxy<AppCommand>>>> = Rc::default();
        let drop_handle: Rc<RefCell<Option<WindowHandle>>> = Rc::default();

        let p_ready = Rc::clone(&proxy_slot);
        let status_ev = status;
        let p_ev = Rc::clone(&proxy_slot);
        let dh_ev = Rc::clone(&drop_handle);
        let dh_closed = Rc::clone(&drop_handle);
        let status_closed = status;

        let hooks = HostExtensionHooks {
            on_window_ready: Some(Box::new(move |_ctrl, proxy| {
                *p_ready.borrow_mut() = Some(proxy);
            })),
            on_multi_window_event: Some(Box::new(move |cmd, ctx| match cmd {
                AppCommand::OpenDropTarget => {
                    if let Some(existing) = *dh_ev.borrow()
                        && ctx.focus_window(existing).is_ok()
                    {
                        return;
                    }
                    let cfg = WindowConfig::new("Floating Drop Target", 240, 140)
                        .with_min_size(220, 130)
                        .with_resizable(false)
                        .with_decorations(false)
                        .with_always_on_top(true);
                    if let Ok(h) = ctx.open_window(
                        cfg,
                        DropTargetWindow {
                            status: status_ev,
                            proxy: Rc::clone(&p_ev),
                        },
                    ) {
                        *dh_ev.borrow_mut() = Some(h);
                        status_ev.set(format!("已打开置顶无边框拖放窗 #{:?}", h.0));
                    }
                }
                AppCommand::OpenProgress => {
                    let cfg = WindowConfig::new("Task Progress", 420, 220).with_min_size(320, 180);
                    if let Ok(h) = ctx.open_window(cfg, ProgressChildWindow { status: status_ev }) {
                        status_ev.set(format!("已打开独立进度子窗 #{:?}", h.0));
                    }
                }
                AppCommand::DragDropTarget => {
                    if let Some(h) = *dh_ev.borrow()
                        && let Some(ctrl) = ctx.controller(h)
                    {
                        let _ = ctrl.drag_window();
                    }
                }
                AppCommand::CloseDropTarget => {
                    if let Some(h) = dh_ev.borrow_mut().take() {
                        ctx.close_window(h);
                    }
                }
            })),
            on_window_close_requested: Some(Box::new(|_handle, _ctrl| CloseAction::Close)),
            on_window_closed: Some(Box::new(move |handle| {
                if *dh_closed.borrow() == Some(handle) {
                    *dh_closed.borrow_mut() = None;
                }
                status_closed.set(format!("子窗口 #{} 已关闭并释放资源", handle.0));
            })),
            ..HostExtensionHooks::default()
        };

        let root = MainWindow {
            status,
            proxy: proxy_slot,
        };
        let _ = WinitHost::run_with_extensions(
            WindowConfig::new("Ironside Multi-Window Demo", 560, 280).with_min_size(420, 220),
            root,
            None,
            hooks,
        );
    }
}

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    desktop::run();
}
