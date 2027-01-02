//! Native CoreText + CoreGraphics glyph rasterizer fallback for Apple `hvgl` system fonts
//! (such as iOS 18+/27 `PingFangUI.ttc`), where `swash` cannot decode proprietary variable glyph
//! tables even though `cosmic-text` shapes and measures `cmap`/`hmtx` cleanly.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr;

use cosmic_text::fontdb::{ID as FontId, Source};
use cosmic_text::{CacheKey, FontSystem};

/// Rasterized alpha-mask glyph placement and RGBA8 pixel buffer ready for `GlyphAtlas`.
pub(super) struct AppleRasterizedGlyph {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) rgba: Vec<u8>,
}

type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFURLRef = *const c_void;
type CFDataRef = *const c_void;
type CFArrayRef = *const c_void;
type CTFontDescriptorRef = *const c_void;
type CTFontRef = *const c_void;
type CGContextRef = *mut c_void;
type CGColorSpaceRef = *const c_void;
type CGFloat = f64;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGPoint {
    x: CGFloat,
    y: CGFloat,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGSize {
    width: CGFloat,
    height: CGFloat,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CFRange {
    location: isize,
    length: isize,
}

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CT_FONT_ORIENTATION_DEFAULT: u32 = 0;
const K_CT_FONT_UI_TYPE_SYSTEM: u32 = 2;
const K_CG_IMAGE_ALPHA_ONLY: u32 = 7;

#[link(name = "CoreFoundation", kind = "framework")]
#[allow(unsafe_code)]
unsafe extern "C" {
    fn CFStringCreateWithBytes(
        alloc: CFTypeRef,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external_representation: bool,
    ) -> CFStringRef;
    fn CFStringGetLength(the_string: CFStringRef) -> isize;
    fn CFURLCreateFromFileSystemRepresentation(
        allocator: CFTypeRef,
        buffer: *const u8,
        buf_len: isize,
        is_directory: bool,
    ) -> CFURLRef;
    fn CFURLGetFileSystemRepresentation(
        url: CFURLRef,
        resolve_against_base: bool,
        buffer: *mut u8,
        max_buf_len: isize,
    ) -> bool;
    fn CFDataCreate(allocator: CFTypeRef, bytes: *const u8, length: isize) -> CFDataRef;
    fn CFArrayGetCount(the_array: CFArrayRef) -> isize;
    fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: isize) -> *const c_void;
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
}

#[link(name = "CoreText", kind = "framework")]
#[allow(unsafe_code)]
unsafe extern "C" {
    static kCTFontURLAttribute: CFStringRef;
    fn CTFontManagerCreateFontDescriptorsFromURL(file_url: CFURLRef) -> CFArrayRef;
    fn CTFontManagerCreateFontDescriptorsFromData(data: CFDataRef) -> CFArrayRef;
    fn CTFontCreateWithFontDescriptor(
        descriptor: CTFontDescriptorRef,
        size: CGFloat,
        matrix: *const c_void,
    ) -> CTFontRef;
    fn CTFontCreateWithName(name: CFStringRef, size: CGFloat, matrix: *const c_void) -> CTFontRef;
    fn CTFontCreateUIFontForLanguage(
        ui_type: u32,
        size: CGFloat,
        language: CFStringRef,
    ) -> CTFontRef;
    fn CTFontCreateForString(
        current_font: CTFontRef,
        string: CFStringRef,
        range: CFRange,
    ) -> CTFontRef;
    fn CTFontCopyAttribute(font: CTFontRef, attribute: CFStringRef) -> CFTypeRef;
    fn CTFontGetBoundingRectsForGlyphs(
        font: CTFontRef,
        orientation: u32,
        glyphs: *const u16,
        bounding_rects: *mut CGRect,
        count: isize,
    ) -> CGRect;
    fn CTFontDrawGlyphs(
        font: CTFontRef,
        glyphs: *const u16,
        positions: *const CGPoint,
        count: usize,
        context: CGContextRef,
    );
}

#[link(name = "CoreGraphics", kind = "framework")]
#[allow(unsafe_code)]
unsafe extern "C" {
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: CGColorSpaceRef,
        bitmap_info: u32,
    ) -> CGContextRef;
    fn CGContextSetShouldAntialias(c: CGContextRef, should_antialias: bool);
    fn CGContextSetShouldSmoothFonts(c: CGContextRef, should_smooth: bool);
    fn CGContextSetAllowsFontSubpixelPositioning(c: CGContextRef, allows: bool);
    fn CGContextSetAllowsFontSubpixelQuantization(c: CGContextRef, allows: bool);
    fn CGContextSetAlpha(c: CGContextRef, alpha: CGFloat);
    fn CGContextRelease(c: CGContextRef);
}

struct OwnedCf(CFTypeRef);

impl Drop for OwnedCf {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

thread_local! {
    static DESCRIPTOR_CACHE: RefCell<HashMap<FontId, Option<OwnedCf>>> = RefCell::new(HashMap::new());
    static CT_FONT_CACHE: RefCell<HashMap<(FontId, u32), OwnedCf>> = RefCell::new(HashMap::new());
}

#[allow(unsafe_code)]
fn resolve_descriptor(font_system: &FontSystem, font_id: FontId) -> Option<CTFontDescriptorRef> {
    DESCRIPTOR_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(entry) = map.get(&font_id) {
            return entry.as_ref().map(|o| o.0);
        }
        let face = font_system.db().face(font_id)?;
        let array = match &face.source {
            Source::File(path) | Source::SharedFile(path, _) => {
                let path_str = path.to_str()?;
                let url = unsafe {
                    CFURLCreateFromFileSystemRepresentation(
                        ptr::null(),
                        path_str.as_ptr(),
                        path_str.len() as isize,
                        false,
                    )
                };
                if url.is_null() {
                    ptr::null()
                } else {
                    let arr = unsafe { CTFontManagerCreateFontDescriptorsFromURL(url) };
                    unsafe { CFRelease(url) };
                    arr
                }
            }
            Source::Binary(data) => {
                let bytes = data.as_ref().as_ref();
                let cf_data =
                    unsafe { CFDataCreate(ptr::null(), bytes.as_ptr(), bytes.len() as isize) };
                if cf_data.is_null() {
                    ptr::null()
                } else {
                    let arr = unsafe { CTFontManagerCreateFontDescriptorsFromData(cf_data) };
                    unsafe { CFRelease(cf_data) };
                    arr
                }
            }
        };
        let owned = if !array.is_null() {
            let count = unsafe { CFArrayGetCount(array) };
            let idx = face.index as isize;
            let desc = if idx >= 0 && idx < count {
                let raw = unsafe { CFArrayGetValueAtIndex(array, idx) };
                if !raw.is_null() {
                    unsafe { CFRetain(raw) };
                    Some(OwnedCf(raw))
                } else {
                    None
                }
            } else {
                None
            };
            unsafe { CFRelease(array) };
            desc
        } else {
            None
        };
        let ptr_out = owned.as_ref().map(|o| o.0);
        map.insert(font_id, owned);
        ptr_out
    })
}

#[allow(unsafe_code)]
fn get_or_create_ct_font(
    font_system: &FontSystem,
    font_id: FontId,
    font_size: f32,
) -> Option<CTFontRef> {
    let size_bits = font_size.to_bits();
    CT_FONT_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(found) = map.get(&(font_id, size_bits)) {
            return Some(found.0);
        }
        let ct_font = if let Some(desc) = resolve_descriptor(font_system, font_id) {
            unsafe { CTFontCreateWithFontDescriptor(desc, f64::from(font_size), ptr::null()) }
        } else {
            let face = font_system.db().face(font_id)?;
            let ps = &face.post_script_name;
            let cf_name = unsafe {
                CFStringCreateWithBytes(
                    ptr::null(),
                    ps.as_ptr(),
                    ps.len() as isize,
                    K_CF_STRING_ENCODING_UTF8,
                    false,
                )
            };
            if cf_name.is_null() {
                ptr::null()
            } else {
                let f = unsafe { CTFontCreateWithName(cf_name, f64::from(font_size), ptr::null()) };
                unsafe { CFRelease(cf_name) };
                f
            }
        };
        if ct_font.is_null() {
            return None;
        }
        if map.len() >= 256 {
            map.clear();
        }
        map.insert((font_id, size_bits), OwnedCf(ct_font));
        Some(ct_font)
    })
}

/// Rasterizes a shaped glyph directly via Apple CoreText + CoreGraphics into an RGBA8 alpha mask.
#[allow(unsafe_code)]
pub(super) fn rasterize_glyph(
    font_system: &FontSystem,
    key: CacheKey,
) -> Option<AppleRasterizedGlyph> {
    let font_size = f32::from_bits(key.font_size_bits);
    if !font_size.is_finite() || font_size <= 0.0 || key.glyph_id == 0 {
        return None;
    }

    let ct_font = get_or_create_ct_font(font_system, key.font_id, font_size)?;
    let glyph = key.glyph_id;
    let mut bbox = CGRect::default();
    unsafe {
        CTFontGetBoundingRectsForGlyphs(
            ct_font,
            K_CT_FONT_ORIENTATION_DEFAULT,
            &glyph,
            &mut bbox,
            1,
        );
    }
    if bbox.size.width <= 0.0 || bbox.size.height <= 0.0 {
        return None;
    }

    let pad = 1i32;
    let min_x = bbox.origin.x.floor() as i32 - pad;
    let min_y = bbox.origin.y.floor() as i32 - pad;
    let max_x = (bbox.origin.x + bbox.size.width).ceil() as i32 + pad;
    let max_y = (bbox.origin.y + bbox.size.height).ceil() as i32 + pad;
    let width = u32::try_from(max_x - min_x).ok()?;
    let height = u32::try_from(max_y - min_y).ok()?;
    if width == 0 || height == 0 || width > 512 || height > 512 {
        return None;
    }

    let mut alpha = vec![0u8; (width as usize) * (height as usize)];
    let ctx = unsafe {
        CGBitmapContextCreate(
            alpha.as_mut_ptr().cast::<c_void>(),
            width as usize,
            height as usize,
            8,
            width as usize,
            ptr::null(),
            K_CG_IMAGE_ALPHA_ONLY,
        )
    };
    if ctx.is_null() {
        return None;
    }

    let pos = CGPoint {
        x: f64::from(-min_x),
        y: f64::from(-min_y),
    };
    unsafe {
        CGContextSetShouldAntialias(ctx, true);
        CGContextSetShouldSmoothFonts(ctx, false);
        CGContextSetAllowsFontSubpixelPositioning(ctx, true);
        CGContextSetAllowsFontSubpixelQuantization(ctx, true);
        CGContextSetAlpha(ctx, 1.0);
        CTFontDrawGlyphs(ct_font, &glyph, &pos, 1, ctx);
        CGContextRelease(ctx);
    }

    if !alpha.iter().any(|&a| a > 0) {
        return None;
    }

    let mut rgba = Vec::with_capacity(alpha.len() * 4);
    for a in alpha {
        rgba.extend_from_slice(&[255, 255, 255, a]);
    }
    Some(AppleRasterizedGlyph {
        width,
        height,
        left: min_x,
        top: max_y,
        rgba,
    })
}

#[allow(unsafe_code)]
fn cf_string(s: &str) -> Option<OwnedCf> {
    let raw = unsafe {
        CFStringCreateWithBytes(
            ptr::null(),
            s.as_ptr(),
            s.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            false,
        )
    };
    (!raw.is_null()).then_some(OwnedCf(raw))
}

#[allow(unsafe_code)]
fn font_file_path(font: CTFontRef) -> Option<PathBuf> {
    if font.is_null() {
        return None;
    }
    let url = unsafe { CTFontCopyAttribute(font, kCTFontURLAttribute) };
    if url.is_null() {
        return None;
    }
    let _owned_url = OwnedCf(url);
    let mut buf = [0u8; 1024];
    let ok = unsafe {
        CFURLGetFileSystemRepresentation(url, true, buf.as_mut_ptr(), buf.len() as isize)
    };
    if !ok {
        return None;
    }
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let s = std::str::from_utf8(&buf[..len]).ok()?;
    let path = PathBuf::from(s);
    path.exists().then_some(path)
}

/// Resolves real on-disk font file paths (works identically inside iOS Simulator runtime roots
/// and physical iOS devices) using CoreText, prioritizing Latin UI + PingFang Simplified Chinese.
#[allow(unsafe_code)]
pub(super) fn resolve_ios_system_font_paths() -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut push_font = |font: CTFontRef| {
        if let Some(path) = font_file_path(font)
            && seen.insert(path.clone())
        {
            out.push(path);
        }
    };

    const NAMES: &[&str] = &[
        "HelveticaNeue",
        "PingFangSC-Regular",
        "PingFangSC-Medium",
        "PingFangSC-Semibold",
        "AppleSymbols",
        "Menlo-Regular",
        "Courier",
    ];
    for name in NAMES {
        if let Some(cf) = cf_string(name) {
            let font = unsafe { CTFontCreateWithName(cf.0, 16.0, ptr::null()) };
            if !font.is_null() {
                push_font(font);
                unsafe { CFRelease(font) };
            }
        }
    }

    let zh_lang = cf_string("zh-Hans");
    let sys_font = unsafe {
        CTFontCreateUIFontForLanguage(
            K_CT_FONT_UI_TYPE_SYSTEM,
            16.0,
            zh_lang.as_ref().map_or(ptr::null(), |c| c.0),
        )
    };
    if !sys_font.is_null() {
        push_font(sys_font);
        for sample in ["协同待办输入测试审批流程删", "Hello 123", "❯✓☐☑×•"]
        {
            if let Some(cf_sample) = cf_string(sample) {
                let len = unsafe { CFStringGetLength(cf_sample.0) };
                let resolved = unsafe {
                    CTFontCreateForString(
                        sys_font,
                        cf_sample.0,
                        CFRange {
                            location: 0,
                            length: len,
                        },
                    )
                };
                if !resolved.is_null() {
                    push_font(resolved);
                    unsafe { CFRelease(resolved) };
                }
            }
        }
        unsafe { CFRelease(sys_font) };
    }

    out
}
