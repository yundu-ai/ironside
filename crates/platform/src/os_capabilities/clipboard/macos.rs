//! macOS direct AppKit `NSPasteboard` multimodal clipboard (zero subprocesses, works even
//! when `desktop-clipboard` / `arboard` feature is disabled).

#![allow(unsafe_code)]

use std::ptr;

use ironside_core::os_capabilities::{
    ClipboardFormat, ClipboardImagePayload, ClipboardPayload, OsCapabilityError, OsCapabilityResult,
};
use objc2::msg_send;
use objc2::rc::autoreleasepool;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_foundation::NSString;

const PASTEBOARD_TYPE_STRING: &str = "public.utf8-plain-text";
const PASTEBOARD_TYPE_HTML: &str = "public.html";
const PASTEBOARD_TYPE_PNG: &str = "public.png";
const PASTEBOARD_TYPE_TIFF: &str = "public.tiff";
const PASTEBOARD_TYPE_FILENAMES: &str = "NSFilenamesPboardType";
const NS_BITMAP_IMAGE_FILE_TYPE_PNG: usize = 4;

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

fn general_pasteboard() -> OsCapabilityResult<*mut AnyObject> {
    let cls = AnyClass::get(c"NSPasteboard").ok_or(OsCapabilityError::Unavailable)?;
    let pb: *mut AnyObject = unsafe { msg_send![cls, generalPasteboard] };
    if pb.is_null() {
        Err(OsCapabilityError::Unavailable)
    } else {
        Ok(pb)
    }
}

unsafe fn read_string_type(pb: *mut AnyObject, uti: &str) -> Option<String> {
    let ns_type = NSString::from_str(uti);
    let raw: *mut NSString = unsafe { msg_send![pb, stringForType: &*ns_type] };
    if raw.is_null() {
        None
    } else {
        Some(unsafe { (*raw).to_string() })
    }
}

unsafe fn read_image(pb: *mut AnyObject) -> Option<ClipboardImagePayload> {
    let png_type = NSString::from_str(PASTEBOARD_TYPE_PNG);
    let mut data: *mut AnyObject = unsafe { msg_send![pb, dataForType: &*png_type] };
    if data.is_null() {
        let tiff_type = NSString::from_str(PASTEBOARD_TYPE_TIFF);
        data = unsafe { msg_send![pb, dataForType: &*tiff_type] };
    }
    if data.is_null() {
        return None;
    }
    let rep_cls = AnyClass::get(c"NSBitmapImageRep")?;
    let rep: *mut AnyObject = unsafe { msg_send![rep_cls, imageRepWithData: data] };
    if rep.is_null() {
        return None;
    }

    let width: isize = unsafe { msg_send![rep, pixelsWide] };
    let height: isize = unsafe { msg_send![rep, pixelsHigh] };
    let bps: isize = unsafe { msg_send![rep, bitsPerSample] };
    let spp: isize = unsafe { msg_send![rep, samplesPerPixel] };
    let is_planar: Bool = unsafe { msg_send![rep, isPlanar] };
    let bytes_per_row: isize = unsafe { msg_send![rep, bytesPerRow] };
    let bitmap_ptr: *const u8 = unsafe { msg_send![rep, bitmapData] };

    if width <= 0
        || height <= 0
        || bps != 8
        || !(spp == 3 || spp == 4)
        || is_planar.as_bool()
        || bitmap_ptr.is_null()
    {
        return None;
    }
    let w = usize::try_from(width).ok()?;
    let h = usize::try_from(height).ok()?;
    let ch = usize::try_from(spp).ok()?;
    let stride = usize::try_from(bytes_per_row).ok()?;
    if stride < w.checked_mul(ch)? {
        return None;
    }

    let total = w.checked_mul(h)?.checked_mul(4)?;
    let mut rgba = Vec::with_capacity(total);
    for row in 0..h {
        let row_ptr = unsafe { bitmap_ptr.add(row * stride) };
        let row_slice = unsafe { std::slice::from_raw_parts(row_ptr, w * ch) };
        if ch == 4 {
            rgba.extend_from_slice(row_slice);
        } else {
            for px in row_slice.chunks_exact(3) {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
    }
    Some(ClipboardImagePayload {
        width: u32::try_from(w).ok()?,
        height: u32::try_from(h).ok()?,
        rgba,
    })
}

unsafe fn read_files(pb: *mut AnyObject) -> Option<Vec<String>> {
    let ptype = NSString::from_str(PASTEBOARD_TYPE_FILENAMES);
    let plist: *mut AnyObject = unsafe { msg_send![pb, propertyListForType: &*ptype] };
    if plist.is_null() {
        return None;
    }
    let array_cls = AnyClass::get(c"NSArray")?;
    let is_array: Bool = unsafe { msg_send![plist, isKindOfClass: array_cls] };
    if !is_array.as_bool() {
        return None;
    }
    let count: usize = unsafe { msg_send![plist, count] };
    if count == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for idx in 0..count {
        let item: *mut NSString = unsafe { msg_send![plist, objectAtIndex: idx] };
        if !item.is_null() {
            out.push(unsafe { (*item).to_string() });
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

pub fn read(format: ClipboardFormat) -> OsCapabilityResult<Option<ClipboardPayload>> {
    autoreleasepool(|_| unsafe {
        let pb = general_pasteboard()?;
        match format {
            ClipboardFormat::Text => Ok(read_string_type(pb, PASTEBOARD_TYPE_STRING)
                .map(|text| ClipboardPayload::Text { text })),
            ClipboardFormat::Html => {
                let alt_text = read_string_type(pb, PASTEBOARD_TYPE_STRING);
                Ok(read_string_type(pb, PASTEBOARD_TYPE_HTML)
                    .map(|html| ClipboardPayload::Html { html, alt_text }))
            }
            ClipboardFormat::ImageRgba => Ok(read_image(pb).map(ClipboardPayload::Image)),
            ClipboardFormat::Files => {
                Ok(read_files(pb).map(|paths| ClipboardPayload::Files { paths }))
            }
        }
    })
}

pub fn write(payload: &ClipboardPayload) -> OsCapabilityResult<()> {
    autoreleasepool(|_| unsafe {
        let pb = general_pasteboard()?;
        let _: isize = msg_send![pb, clearContents];
        match payload {
            ClipboardPayload::Text { text } => {
                let ns_text = NSString::from_str(text);
                let ns_type = NSString::from_str(PASTEBOARD_TYPE_STRING);
                let ok: Bool = msg_send![pb, setString: &*ns_text, forType: &*ns_type];
                if ok.as_bool() {
                    Ok(())
                } else {
                    Err(OsCapabilityError::Unavailable)
                }
            }
            ClipboardPayload::Html { html, alt_text } => {
                let ns_html = NSString::from_str(html);
                let html_type = NSString::from_str(PASTEBOARD_TYPE_HTML);
                let ok: Bool = msg_send![pb, setString: &*ns_html, forType: &*html_type];
                if let Some(alt) = alt_text {
                    let ns_alt = NSString::from_str(alt);
                    let str_type = NSString::from_str(PASTEBOARD_TYPE_STRING);
                    let _: Bool = msg_send![pb, setString: &*ns_alt, forType: &*str_type];
                }
                if ok.as_bool() {
                    Ok(())
                } else {
                    Err(OsCapabilityError::Unavailable)
                }
            }
            ClipboardPayload::Image(img) => write_image(pb, img),
            ClipboardPayload::Files { paths } => write_files(pb, paths),
        }
    })
}

unsafe fn write_image(pb: *mut AnyObject, img: &ClipboardImagePayload) -> OsCapabilityResult<()> {
    let rep_cls = AnyClass::get(c"NSBitmapImageRep").ok_or(OsCapabilityError::Unavailable)?;
    let dict_cls = AnyClass::get(c"NSDictionary").ok_or(OsCapabilityError::Unavailable)?;
    let color_space = NSString::from_str("NSCalibratedRGBColorSpace");

    let alloc: *mut AnyObject = unsafe { msg_send![rep_cls, alloc] };
    let bytes_per_row = (img.width as isize)
        .checked_mul(4)
        .ok_or(OsCapabilityError::InvalidInput)?;
    let rep_raw: *mut AnyObject = unsafe {
        msg_send![
            alloc,
            initWithBitmapDataPlanes: ptr::null_mut::<*mut u8>(),
            pixelsWide: img.width as isize,
            pixelsHigh: img.height as isize,
            bitsPerSample: 8isize,
            samplesPerPixel: 4isize,
            hasAlpha: Bool::YES,
            isPlanar: Bool::NO,
            colorSpaceName: &*color_space,
            bytesPerRow: bytes_per_row,
            bitsPerPixel: 32isize
        ]
    };
    if rep_raw.is_null() {
        return Err(OsCapabilityError::Unavailable);
    }
    let rep = ObjcOwned(rep_raw);
    let dst: *mut u8 = unsafe { msg_send![rep.0, bitmapData] };
    if dst.is_null() {
        return Err(OsCapabilityError::Unavailable);
    }
    unsafe {
        ptr::copy_nonoverlapping(img.rgba.as_ptr(), dst, img.rgba.len());
    }
    let empty_dict: *mut AnyObject = unsafe { msg_send![dict_cls, dictionary] };
    let png_data: *mut AnyObject = unsafe {
        msg_send![
            rep.0,
            representationUsingType: NS_BITMAP_IMAGE_FILE_TYPE_PNG,
            properties: empty_dict
        ]
    };
    if png_data.is_null() {
        return Err(OsCapabilityError::Unavailable);
    }
    let png_type = NSString::from_str(PASTEBOARD_TYPE_PNG);
    let ok: Bool = unsafe { msg_send![pb, setData: png_data, forType: &*png_type] };
    if ok.as_bool() {
        Ok(())
    } else {
        Err(OsCapabilityError::Unavailable)
    }
}

unsafe fn write_files(pb: *mut AnyObject, paths: &[String]) -> OsCapabilityResult<()> {
    let arr_cls = AnyClass::get(c"NSMutableArray").ok_or(OsCapabilityError::Unavailable)?;
    let url_cls = AnyClass::get(c"NSURL").ok_or(OsCapabilityError::Unavailable)?;
    let urls: *mut AnyObject = unsafe { msg_send![arr_cls, array] };
    if urls.is_null() {
        return Err(OsCapabilityError::Unavailable);
    }
    for path in paths {
        let ns_path = NSString::from_str(path);
        let ns_url: *mut AnyObject = unsafe { msg_send![url_cls, fileURLWithPath: &*ns_path] };
        if !ns_url.is_null() {
            let _: () = unsafe { msg_send![urls, addObject: ns_url] };
        }
    }
    let ok: Bool = unsafe { msg_send![pb, writeObjects: urls] };
    if ok.as_bool() {
        Ok(())
    } else {
        Err(OsCapabilityError::Unavailable)
    }
}
