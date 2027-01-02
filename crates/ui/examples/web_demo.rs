//! Debug-only browser WebAssembly GPU example driven by `WebHost` (`wasm-debug-host`, ADR-0026).
//!
//! Development debug aid only; production six-platform releases exclude browser DOM and WebHost.

#[cfg(all(
    feature = "wasm-debug-host",
    target_arch = "wasm32",
    target_os = "unknown"
))]
mod web_app {
    use ironside_core::component::{
        BuildContext, Component, DropPayload, Event, EventPropagation, ExternalDropKind, WidgetNode,
    };
    use ironside_core::style::Color;
    use ironside_core::text::TextEditor;
    use ironside_platform::WindowConfig;
    use ironside_reactivity::Signal;
    use ironside_render_gpu::SharedFontRegistry;
    use ironside_ui::desktop_host::WebHost;
    use ironside_widget::{TextInput, TextInputMode, rsx};
    use wasm_bindgen::prelude::*;

    struct WebDemoRoot {
        dark_theme: Signal<bool>,
        editor: Signal<TextEditor>,
        drop_status: Signal<String>,
    }

    impl Component for WebDemoRoot {
        fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
            let drop_sig = self.drop_status;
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

            let dark_toggle = self.dark_theme;
            rsx! {
                <Col gap={12} bg={bg}>
                    <Text color={fg} font-size={18}>
                        "Ironside WebAssembly Demo — 中文与跨端输入测试"
                    </Text>
                    <Component
                        value={TextInput::new(self.editor)
                            .mode(TextInputMode::SingleLine)
                            .width(360.0)}
                    />
                    <Button on_click={move || dark_toggle.set(!dark_toggle.get())}>
                        "Toggle Light / Dark Theme"
                    </Button>
                    <Text color={fg}>{self.drop_status.get()}</Text>
                </Col>
            }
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
        let config = WindowConfig::new("Ironside Web Demo", 800, 600);
        WebHost::run(canvas_id, config, root).map_err(|err| JsValue::from_str(&err.to_string()))
    }
}

fn main() {
    #[cfg(not(all(
        feature = "wasm-debug-host",
        target_arch = "wasm32",
        target_os = "unknown"
    )))]
    {
        println!(
            "web_demo is a debug-only wasm32-unknown-unknown example gated behind `--features wasm-debug-host` (ADR-0026)."
        );
    }
}
