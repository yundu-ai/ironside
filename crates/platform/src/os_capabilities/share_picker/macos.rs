//! macOS zero-subprocess system share sheet via AppKit `NSSharingServicePicker`.

#![allow(unsafe_code)]

use ironside_core::os_capabilities::{
    OsCapabilityError, OsCapabilityResult, ShareRequest, ShareResult,
};
use objc2::msg_send;
use objc2::rc::autoreleasepool;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

const NS_RECT_EDGE_MIN_Y: usize = 1;

struct ObjcOwned(*mut AnyObject);

impl Drop for ObjcOwned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _: () = msg_send![self.0, release];
            }
        }
    }
}

fn active_anchor_view() -> Option<*mut AnyObject> {
    unsafe {
        let thread_cls = AnyClass::get(c"NSThread")?;
        let is_main: Bool = msg_send![thread_cls, isMainThread];
        if !is_main.as_bool() {
            return None;
        }
        let app_cls = AnyClass::get(c"NSApplication")?;
        let app: *mut AnyObject = msg_send![app_cls, sharedApplication];
        if app.is_null() {
            return None;
        }
        let mut window: *mut AnyObject = msg_send![app, keyWindow];
        if window.is_null() {
            window = msg_send![app, mainWindow];
        }
        if window.is_null() {
            return None;
        }
        let view: *mut AnyObject = msg_send![window, contentView];
        if view.is_null() { None } else { Some(view) }
    }
}

pub fn share(request: &ShareRequest) -> OsCapabilityResult<ShareResult> {
    autoreleasepool(|_| unsafe {
        let Some(anchor_view) = active_anchor_view() else {
            return Err(OsCapabilityError::Unavailable);
        };
        let picker_cls =
            AnyClass::get(c"NSSharingServicePicker").ok_or(OsCapabilityError::Unavailable)?;
        let arr_cls = AnyClass::get(c"NSMutableArray").ok_or(OsCapabilityError::Unavailable)?;
        let url_cls = AnyClass::get(c"NSURL").ok_or(OsCapabilityError::Unavailable)?;

        let items: *mut AnyObject = msg_send![arr_cls, array];
        if items.is_null() {
            return Err(OsCapabilityError::Unavailable);
        }
        if let Some(text) = request.text.as_deref().filter(|s| !s.is_empty()) {
            let ns_text = NSString::from_str(text);
            let _: () = msg_send![items, addObject: &*ns_text];
        }
        if let Some(url) = request.url.as_deref().filter(|s| !s.is_empty()) {
            let ns_str = NSString::from_str(url);
            let ns_url: *mut AnyObject = msg_send![url_cls, URLWithString: &*ns_str];
            if !ns_url.is_null() {
                let _: () = msg_send![items, addObject: ns_url];
            }
        }
        for path in &request.file_paths {
            let ns_path = NSString::from_str(path);
            let file_url: *mut AnyObject = msg_send![url_cls, fileURLWithPath: &*ns_path];
            if !file_url.is_null() {
                let _: () = msg_send![items, addObject: file_url];
            }
        }

        let count: usize = msg_send![items, count];
        if count == 0 {
            return Err(OsCapabilityError::InvalidInput);
        }

        let alloc: *mut AnyObject = msg_send![picker_cls, alloc];
        let picker_raw: *mut AnyObject = msg_send![alloc, initWithItems: items];
        if picker_raw.is_null() {
            return Err(OsCapabilityError::Unavailable);
        }
        let picker = ObjcOwned(picker_raw);
        let rect = NSRect::new(NSPoint::new(16.0, 16.0), NSSize::new(1.0, 1.0));
        let _: () = msg_send![
            picker.0,
            showRelativeToRect: rect,
            ofView: anchor_view,
            preferredEdge: NS_RECT_EDGE_MIN_Y
        ];
        Ok(ShareResult {
            completed: true,
            target_activity: Some("macos.NSSharingServicePicker".to_string()),
        })
    })
}
