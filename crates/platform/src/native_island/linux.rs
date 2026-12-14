//! Linux（X11 / Wayland）原生控件岛宿主适配（同契约骨架，遵循 ADR-0011）。

use std::collections::HashMap;

use ironside_core::geometry::Rect;
use ironside_core::types::WidgetId;

use super::NativeViewHost;

/// Linux 桌面合成器原生子视图能力边界声明。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxDisplayServer {
    X11,
    Wayland,
}

#[derive(Debug, Clone)]
struct LinuxFieldState {
    frame: Rect<f32>,
    value: String,
    placeholder: String,
    focused: bool,
}

/// Linux 平台 `NativeViewHost` 适配层（X11 子窗口 / Wayland subsurface 契约实现）。
#[derive(Debug)]
pub struct LinuxNativeViewHost {
    display_server: LinuxDisplayServer,
    fields: HashMap<WidgetId, LinuxFieldState>,
}

impl LinuxNativeViewHost {
    pub fn new(display_server: LinuxDisplayServer) -> Self {
        Self {
            display_server,
            fields: HashMap::new(),
        }
    }

    pub fn display_server(&self) -> LinuxDisplayServer {
        self.display_server
    }

    pub fn field_count(&self) -> usize {
        self.fields.len()
    }
}

impl NativeViewHost for LinuxNativeViewHost {
    fn create_text_input(
        &mut self,
        id: WidgetId,
        frame: Rect<f32>,
        value: &str,
        placeholder: &str,
    ) {
        self.fields.insert(
            id,
            LinuxFieldState {
                frame,
                value: value.to_string(),
                placeholder: placeholder.to_string(),
                focused: false,
            },
        );
    }

    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
        if let Some(field) = self.fields.get_mut(&id) {
            field.frame = frame;
        }
    }

    fn update_text(&mut self, id: WidgetId, value: &str) {
        if let Some(field) = self.fields.get_mut(&id) {
            field.value = value.to_string();
        }
    }

    fn blur(&mut self, id: WidgetId) {
        if let Some(field) = self.fields.get_mut(&id) {
            field.focused = false;
        }
    }

    fn destroy(&mut self, id: WidgetId) {
        self.fields.remove(&id);
    }
}
