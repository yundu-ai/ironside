//! macOS `NSView` / `NSTextField` 原生控件岛宿主实现（Z-order 位于 GPU 画布之上）。

use std::collections::HashMap;
use std::ffi::c_void;

use ironside_geometry::Rect;
use ironside_types::WidgetId;
use objc2::rc::Retained;
use objc2_app_kit::{NSTextField, NSView};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

use super::NativeViewHost;

/// 将左上角逻辑坐标矩形转换为 macOS Cocoa（左下角原点、非翻转 `NSView`）逻辑点矩形。
pub fn logical_to_cocoa_rect(rect: Rect<f32>, content_height: f32) -> (f64, f64, f64, f64) {
    let x = f64::from(rect.x.max(0.0));
    let w = f64::from(rect.width.max(0.0));
    let h = f64::from(rect.height.max(0.0));
    let y = f64::from((content_height - (rect.y + rect.height)).max(0.0));
    (x, y, w, h)
}

/// 绑定在 macOS 窗口父 `NSView` 上的原生控件岛宿主。
pub struct MacOsNativeViewHost {
    parent_view_ptr: *mut c_void,
    content_height: f32,
    views: HashMap<WidgetId, Retained<NSTextField>>,
}

impl MacOsNativeViewHost {
    /// 绑定目标窗口的内容 `NSView` 指针与当前逻辑内容区高度。
    ///
    /// # Safety
    /// 调用方须在主线程调用，并保证 `parent_view_ptr` 在本宿主存活期间指向有效的 `NSView`。
    #[allow(unsafe_code)]
    pub unsafe fn new(parent_view_ptr: *mut c_void, content_height: f32) -> Self {
        Self {
            parent_view_ptr,
            content_height,
            views: HashMap::new(),
        }
    }

    /// 窗口逻辑高度变化时更新用于 Cocoa 坐标翻转的基准高度。
    pub fn set_content_height(&mut self, content_height: f32) {
        self.content_height = content_height.max(0.0);
    }

    /// 轮询读取各原生输入框当前文本值（用于主循环双向同步回 `Signal`）。
    #[allow(unsafe_code)]
    pub fn poll_texts(&self) -> Vec<(WidgetId, String)> {
        self.views
            .iter()
            .map(|(&id, field)| {
                let text = unsafe { field.stringValue().to_string() };
                (id, text)
            })
            .collect()
    }

    /// 检查某个原生输入框当前是否为窗口的 first responder（是否聚焦）。
    #[allow(unsafe_code)]
    pub fn is_field_focused(&self, id: WidgetId) -> bool {
        let Some(field) = self.views.get(&id) else {
            return false;
        };
        unsafe {
            let Some(window) = field.window() else {
                return false;
            };
            let Some(responder) = window.firstResponder() else {
                return false;
            };
            // NSTextField 编辑时会把 fieldEditor（NSTextView）设为 firstResponder，其 delegate/superview 属于该 field。
            let resp_ptr = Retained::as_ptr(&responder).cast::<c_void>();
            let field_ptr = Retained::as_ptr(field).cast::<c_void>();
            if resp_ptr == field_ptr {
                return true;
            }
            if let Some(editor) = field.currentEditor() {
                let editor_ptr = Retained::as_ptr(&editor).cast::<c_void>();
                return resp_ptr == editor_ptr;
            }
            false
        }
    }

    fn to_ns_rect(&self, frame: Rect<f32>) -> NSRect {
        let (x, y, w, h) = logical_to_cocoa_rect(frame, self.content_height);
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
    }
}

impl NativeViewHost for MacOsNativeViewHost {
    #[allow(unsafe_code)]
    fn create_text_input(
        &mut self,
        id: WidgetId,
        frame: Rect<f32>,
        value: &str,
        placeholder: &str,
    ) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if self.parent_view_ptr.is_null() {
            return;
        }
        unsafe {
            let ns_rect = self.to_ns_rect(frame);
            let field = NSTextField::initWithFrame(mtm.alloc(), ns_rect);
            field.setEditable(true);
            field.setSelectable(true);
            field.setBezeled(true);
            field.setDrawsBackground(true);
            field.setStringValue(&NSString::from_str(value));
            field.setPlaceholderString(Some(&NSString::from_str(placeholder)));

            let parent_view: &NSView = &*(self.parent_view_ptr.cast::<NSView>());
            parent_view.addSubview(&field);
            self.views.insert(id, field);
        }
    }

    #[allow(unsafe_code)]
    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
        if let Some(field) = self.views.get(&id) {
            let ns_rect = self.to_ns_rect(frame);
            unsafe {
                field.setFrame(ns_rect);
            }
        }
    }

    #[allow(unsafe_code)]
    fn update_text(&mut self, id: WidgetId, value: &str) {
        if let Some(field) = self.views.get(&id) {
            unsafe {
                field.setStringValue(&NSString::from_str(value));
            }
        }
    }

    fn blur(&mut self, id: WidgetId) {
        if let Some(field) = self.views.get(&id) {
            if let Some(window) = field.window() {
                let _ = window.makeFirstResponder(None);
            }
        }
    }

    #[allow(unsafe_code)]
    fn destroy(&mut self, id: WidgetId) {
        if let Some(field) = self.views.remove(&id) {
            unsafe {
                field.removeFromSuperview();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_to_cocoa_rect_flips_y_axis_cleanly() {
        let (x, y, w, h) = logical_to_cocoa_rect(Rect::new(20.0, 50.0, 200.0, 36.0), 400.0);
        assert_eq!((x, y, w, h), (20.0, 314.0, 200.0, 36.0));
    }
}
