//! Windows Win32 子窗口原生控件岛宿主适配（同契约骨架，遵循 ADR-0011）。

use std::collections::HashMap;

use ironside_core::geometry::Rect;
use ironside_core::types::WidgetId;

use super::NativeViewHost;

/// 将逻辑坐标与高分屏 `scale_factor` 换算为 Win32 物理子窗口整数坐标。
pub fn logical_to_win32_rect(rect: Rect<f32>, scale_factor: f32) -> (i32, i32, i32, i32) {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    (
        (rect.x * scale).round() as i32,
        (rect.y * scale).round() as i32,
        (rect.width * scale).round().max(0.0) as i32,
        (rect.height * scale).round().max(0.0) as i32,
    )
}

#[derive(Debug, Clone)]
struct Win32FieldState {
    frame: (i32, i32, i32, i32),
    value: String,
    placeholder: String,
    focused: bool,
}

/// Windows 平台 `NativeViewHost` 适配层（管理 Win32 `EDIT` 子窗口句柄镜像状态）。
#[derive(Debug, Default)]
pub struct Win32NativeViewHost {
    scale_factor: f32,
    fields: HashMap<WidgetId, Win32FieldState>,
}

impl Win32NativeViewHost {
    pub fn new(scale_factor: f32) -> Self {
        Self {
            scale_factor,
            fields: HashMap::new(),
        }
    }

    pub fn set_scale_factor(&mut self, scale_factor: f32) {
        self.scale_factor = scale_factor;
    }

    pub fn field_count(&self) -> usize {
        self.fields.len()
    }
}

impl NativeViewHost for Win32NativeViewHost {
    fn create_text_input(
        &mut self,
        id: WidgetId,
        frame: Rect<f32>,
        value: &str,
        placeholder: &str,
    ) {
        self.fields.insert(
            id,
            Win32FieldState {
                frame: logical_to_win32_rect(frame, self.scale_factor),
                value: value.to_string(),
                placeholder: placeholder.to_string(),
                focused: false,
            },
        );
    }

    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
        if let Some(field) = self.fields.get_mut(&id) {
            field.frame = logical_to_win32_rect(frame, self.scale_factor);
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
