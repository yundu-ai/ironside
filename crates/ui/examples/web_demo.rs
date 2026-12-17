//! Browser WebAssembly GPU example driven by `WebHost` and dynamic OFL font loading (issue 44, ADR-0018).
//!
//! Build for the browser using `examples/web-demo/build.sh` (`wasm-bindgen --target web`).

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod web_app {
    use ironside_core::component::{
        BuildContext, Component, DropPayload, Event, EventPropagation, ExternalDropKind, WidgetNode,
    };
    use ironside_core::style::{Color, FlexDirection, FlexLayout, LayoutMode, Style};
    use ironside_core::text::TextEditor;
    use ironside_platform::WindowConfig;
    use ironside_reactivity::Signal;
    use ironside_render_gpu::SharedFontRegistry;
    use ironside_ui::desktop_host::WebHost;
    use ironside_widget::{Button, TextInput, TextInputMode};
    use wasm_bindgen::prelude::*;

    struct WebDemoRoot {
        dark_theme: Signal<bool>,
        editor: Signal<TextEditor>,
        drop_status: Signal<String>,
    }

    impl Component for WebDemoRoot {
        fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
            let drop_sig = self.drop_status.clone();
            ctx.on_event(move |event| {
                if let Event::ExternalDrop(drop_ev) = event {
                    match &drop_ev.kind {
                        ExternalDropKind::Drop { payload, .. } => {
                            let summary = match payload {
                                DropPayload::Url(url) => format!("Dropped URL: {url}"),
                                DropPayload::Text(text) => format!("Dropped text: {text}"),
                                DropPayload::Files(files) => {
                                    format!("Dropped {} file(s)", files.len())
                                }
                                _ => "Dropped payload".to_string(),
                            };
                            drop_sig.set(summary);
                            return EventPropagation::Stop;
                        }
                        ExternalDropKind::Hover { .. } => {
                            drop_sig.set("Release to drop...".to_string());
                            return EventPropagation::Stop;
                        }
                        ExternalDropKind::Cancel => {
                            drop_sig.set("Drop cancelled".to_string());
                            return EventPropagation::Stop;
                        }
                        _ => {}
                    }
                }
                EventPropagation::Continue
            });

            let is_dark = self.dark_theme.get();
            let bg = if is_dark {
                Color::rgb(15, 23, 42)
            } else {
                Color::rgb(241, 245, 249)
            };
            let fg = if is_dark {
                Color::rgb(248, 250, 252)
            } else {
                Color::rgb(15, 23, 42)
            };

            let dark_toggle = self.dark_theme.clone();
            WidgetNode::container(vec![
                WidgetNode::text("Ironside WebAssembly Demo — 中文与跨端输入测试").with_style(
                    Style {
                        color: Some(fg),
                        font_size: Some(18.0),
                        ..Style::empty()
                    },
                ),
                WidgetNode::component(
                    TextInput::new(self.editor.clone())
                        .mode(TextInputMode::SingleLine)
                        .width(360.0),
                ),
                WidgetNode::component(Button::new("Toggle Light / Dark Theme").on_click(
                    move || {
                        dark_toggle.set(!dark_toggle.get());
                    },
                )),
                WidgetNode::text(self.drop_status.get()).with_style(Style {
                    color: Some(fg),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    gap: 12.0,
                    ..FlexLayout::default()
                })),
                background_color: Some(bg),
                ..Style::default()
            })
        }
    }

    /// Registers font bytes downloaded at runtime (e.g. an OFL-licensed subset CJK font) into the
    /// shared GPU text measurement & rasterization font registry (ADR-0018 §4).
    #[wasm_bindgen]
    pub fn register_font_bytes(bytes: &[u8]) -> u64 {
        SharedFontRegistry::global().register_font_bytes(bytes.to_vec())
    }

    /// Mounts the Ironside demo onto `<canvas id="canvas_id">`.
    #[wasm_bindgen]
    pub fn start_web_demo(canvas_id: &str) -> Result<(), JsValue> {
        let root = WebDemoRoot {
            dark_theme: Signal::new(true),
            editor: Signal::new(TextEditor::with_text("输入中文或粘贴 URL...")),
            drop_status: Signal::new("Drag a file or URL onto the canvas".to_string()),
        };
        let config = WindowConfig {
            title: "Ironside Web Demo".to_string(),
            width: 800,
            height: 600,
            resizable: true,
        };
        WebHost::run(canvas_id, config, root).map_err(|err| JsValue::from_str(&err.to_string()))
    }
}

fn main() {
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    {
        println!(
            "web_demo targets wasm32-unknown-unknown. Run ./examples/web-demo/build.sh to build for the browser."
        );
    }
}
