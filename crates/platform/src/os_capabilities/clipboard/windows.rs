//! Windows zero-subprocess Win32 `OpenClipboard` multimodal clipboard (`CF_UNICODETEXT`,
//! `HTML Format`, `CF_DIB` 32bpp RGBA/BGRA, and `CF_HDROP`) plus cross-platform testable codecs.

#[cfg(all(target_os = "windows", not(feature = "desktop-clipboard")))]
use std::ffi::c_void;
#[cfg(all(target_os = "windows", not(feature = "desktop-clipboard")))]
use std::ptr;

#[cfg(all(target_os = "windows", not(feature = "desktop-clipboard")))]
use ironside_core::os_capabilities::{ClipboardFormat, ClipboardPayload};
use ironside_core::os_capabilities::{
    ClipboardImagePayload, OsCapabilityError, OsCapabilityResult,
};

const BITMAPINFOHEADER_SIZE: usize = 40;
const DROPFILES_HEADER_SIZE: usize = 20;

/// Encodes HTML markup into the Windows `HTML Format` (`CF_HTML`) clipboard byte payload.
pub fn encode_windows_cf_html(html: &str) -> Vec<u8> {
    const PREFIX: &str = "<html>\r\n<body>\r\n<!--StartFragment-->";
    const SUFFIX: &str = "<!--EndFragment-->\r\n</body>\r\n</html>";
    // Fixed 10-digit byte offsets matching Microsoft CF_HTML specification.
    let header_len = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n".len();
    let start_html = header_len;
    let start_frag = start_html + PREFIX.len();
    let end_frag = start_frag + html.len();
    let end_html = end_frag + SUFFIX.len();

    let mut out = format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_frag:010}\r\nEndFragment:{end_frag:010}\r\n{PREFIX}{html}{SUFFIX}\0"
    )
    .into_bytes();
    if out.last() != Some(&0) {
        out.push(0);
    }
    out
}

/// Decodes HTML fragment or body content from a Windows `CF_HTML` clipboard payload.
pub fn decode_windows_cf_html(raw: &[u8]) -> Option<String> {
    let trimmed = match raw.iter().position(|&b| b == 0) {
        Some(pos) => &raw[..pos],
        None => raw,
    };
    let text = std::str::from_utf8(trimmed).ok()?;
    let parse_offset = |label: &str| -> Option<usize> {
        text.lines()
            .find_map(|line| line.strip_prefix(label))
            .and_then(|val| val.trim().parse::<usize>().ok())
    };
    if let (Some(sf), Some(ef)) = (parse_offset("StartFragment:"), parse_offset("EndFragment:"))
        && sf <= ef
        && ef <= trimmed.len()
    {
        return std::str::from_utf8(&trimmed[sf..ef])
            .ok()
            .map(str::to_string);
    }
    if let (Some(sh), Some(eh)) = (parse_offset("StartHTML:"), parse_offset("EndHTML:"))
        && sh <= eh
        && eh <= trimmed.len()
    {
        return std::str::from_utf8(&trimmed[sh..eh])
            .ok()
            .map(str::to_string);
    }
    Some(text.to_string())
}

/// Encodes a top-down RGBA8 image into a Win32 `CF_DIB` (`BITMAPINFOHEADER` + 32bpp bottom-up
/// BGRA) payload.
pub fn encode_dib_from_rgba(img: &ClipboardImagePayload) -> OsCapabilityResult<Vec<u8>> {
    if !img.is_valid() {
        return Err(OsCapabilityError::InvalidInput);
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let pixel_bytes = img.rgba.len();
    let mut out = Vec::with_capacity(BITMAPINFOHEADER_SIZE + pixel_bytes);
    out.extend_from_slice(&(BITMAPINFOHEADER_SIZE as u32).to_le_bytes()); // biSize
    out.extend_from_slice(&(img.width as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&(img.height as i32).to_le_bytes()); // biHeight (positive = bottom-up)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes()); // biSizeImage
    out.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    out.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    let row_bytes = w * 4;
    for y in (0..h).rev() {
        let row = &img.rgba[y * row_bytes..(y + 1) * row_bytes];
        for px in row.chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0], px[3]]); // BGRA
        }
    }
    Ok(out)
}

/// Decodes a Win32 `CF_DIB` 32bpp/24bpp `BI_RGB` payload back into a top-down RGBA8 image.
pub fn decode_rgba_from_dib(dib: &[u8]) -> Option<ClipboardImagePayload> {
    if dib.len() < BITMAPINFOHEADER_SIZE {
        return None;
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().ok()?) as usize;
    if header_size < BITMAPINFOHEADER_SIZE || header_size > dib.len() {
        return None;
    }
    let width_i32 = i32::from_le_bytes(dib[4..8].try_into().ok()?);
    let height_i32 = i32::from_le_bytes(dib[8..12].try_into().ok()?);
    let bit_count = u16::from_le_bytes(dib[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(dib[16..20].try_into().ok()?);
    if width_i32 <= 0 || height_i32 == 0 || (compression != 0 && compression != 3) {
        return None;
    }
    if bit_count != 32 && bit_count != 24 {
        return None;
    }

    let width = usize::try_from(width_i32).ok()?;
    let top_down = height_i32 < 0;
    let height = usize::try_from(height_i32.unsigned_abs()).ok()?;
    let bpp = usize::from(bit_count / 8);
    let row_stride = (width.checked_mul(bpp)?.checked_add(3)?) & !3;
    let pixels_start = if compression == 3 && header_size == BITMAPINFOHEADER_SIZE {
        header_size + 12 // BI_BITFIELDS masks
    } else {
        header_size
    };
    let needed = pixels_start.checked_add(row_stride.checked_mul(height)?)?;
    if dib.len() < needed {
        return None;
    }

    let mut rgba = Vec::with_capacity(width.checked_mul(height)?.checked_mul(4)?);
    for dst_y in 0..height {
        let src_y = if top_down { dst_y } else { height - 1 - dst_y };
        let row = &dib[pixels_start + src_y * row_stride..pixels_start + (src_y + 1) * row_stride];
        for x in 0..width {
            let off = x * bpp;
            let b = row[off];
            let g = row[off + 1];
            let r = row[off + 2];
            let a = if bpp == 4 { row[off + 3] } else { 255 };
            rgba.extend_from_slice(&[r, g, b, a]);
        }
    }
    Some(ClipboardImagePayload {
        width: u32::try_from(width).ok()?,
        height: u32::try_from(height).ok()?,
        rgba,
    })
}

/// Encodes file paths into a Win32 `CF_HDROP` (`DROPFILES` + wide double-NUL list) buffer.
pub fn encode_hdrop_paths(paths: &[String]) -> Vec<u8> {
    let mut out = Vec::with_capacity(DROPFILES_HEADER_SIZE + 64);
    out.extend_from_slice(&(DROPFILES_HEADER_SIZE as u32).to_le_bytes()); // pFiles
    out.extend_from_slice(&0i32.to_le_bytes()); // pt.x
    out.extend_from_slice(&0i32.to_le_bytes()); // pt.y
    out.extend_from_slice(&0u32.to_le_bytes()); // fNC
    out.extend_from_slice(&1u32.to_le_bytes()); // fWide = TRUE
    for path in paths {
        for unit in path.encode_utf16() {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(&0u16.to_le_bytes()); // double-NUL terminator
    out
}

/// Decodes a Win32 `CF_HDROP` (`DROPFILES`) buffer into UTF-8 path strings.
pub fn decode_hdrop_paths(raw: &[u8]) -> Vec<String> {
    if raw.len() < DROPFILES_HEADER_SIZE {
        return Vec::new();
    }
    let offset = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
    let is_wide = u32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]) != 0;
    if offset >= raw.len() {
        return Vec::new();
    }
    let payload = &raw[offset..];
    let mut paths = Vec::new();
    if is_wide {
        let units: Vec<u16> = payload
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        for slice in units.split(|&u| u == 0) {
            if slice.is_empty() {
                break;
            }
            paths.push(String::from_utf16_lossy(slice));
        }
    } else {
        for slice in payload.split(|&b| b == 0) {
            if slice.is_empty() {
                break;
            }
            paths.push(String::from_utf8_lossy(slice).into_owned());
        }
    }
    paths
}

#[cfg(all(target_os = "windows", not(feature = "desktop-clipboard")))]
#[allow(unsafe_code)]
mod native {
    use super::*;

    const CF_DIB: u32 = 8;
    const CF_UNICODETEXT: u32 = 13;
    const CF_HDROP: u32 = 15;
    const GMEM_MOVEABLE: u32 = 0x0002;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hwnd_new_owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(u_format: u32) -> *mut c_void;
        fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
        fn RegisterClipboardFormatW(lpsz_format: *const u16) -> u32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
        fn GlobalFree(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(h_mem: *mut c_void) -> i32;
        fn GlobalSize(h_mem: *mut c_void) -> usize;
    }

    struct ClipboardGuard;

    impl ClipboardGuard {
        fn open() -> OsCapabilityResult<Self> {
            let ok = unsafe { OpenClipboard(ptr::null_mut()) };
            if ok == 0 {
                Err(OsCapabilityError::Unavailable)
            } else {
                Ok(Self)
            }
        }
    }

    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    fn html_format_id() -> u32 {
        let name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
        unsafe { RegisterClipboardFormatW(name.as_ptr()) }
    }

    fn read_global_bytes(format: u32) -> Option<Vec<u8>> {
        let handle = unsafe { GetClipboardData(format) };
        if handle.is_null() {
            return None;
        }
        let size = unsafe { GlobalSize(handle) };
        if size == 0 {
            return None;
        }
        let ptr = unsafe { GlobalLock(handle) };
        if ptr.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), size) }.to_vec();
        unsafe {
            let _ = GlobalUnlock(handle);
        }
        Some(bytes)
    }

    fn set_global_bytes(format: u32, bytes: &[u8]) -> OsCapabilityResult<()> {
        let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
        if hmem.is_null() {
            return Err(OsCapabilityError::Unavailable);
        }
        let dst = unsafe { GlobalLock(hmem) };
        if dst.is_null() {
            unsafe {
                let _ = GlobalFree(hmem);
            }
            return Err(OsCapabilityError::Unavailable);
        }
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(hmem);
        }
        let res = unsafe { SetClipboardData(format, hmem) };
        if res.is_null() {
            unsafe {
                let _ = GlobalFree(hmem);
            }
            Err(OsCapabilityError::Unavailable)
        } else {
            Ok(())
        }
    }

    fn decode_utf16_nul(bytes: &[u8]) -> String {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        String::from_utf16_lossy(&units)
    }

    fn encode_utf16_nul_bytes(s: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity((s.len() + 1) * 2);
        for unit in s.encode_utf16() {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    pub fn read(format: ClipboardFormat) -> OsCapabilityResult<Option<ClipboardPayload>> {
        let _guard = ClipboardGuard::open()?;
        match format {
            ClipboardFormat::Text => {
                Ok(
                    read_global_bytes(CF_UNICODETEXT).map(|raw| ClipboardPayload::Text {
                        text: decode_utf16_nul(&raw),
                    }),
                )
            }
            ClipboardFormat::Html => {
                let fmt = html_format_id();
                if fmt == 0 {
                    return Ok(None);
                }
                let alt_text = read_global_bytes(CF_UNICODETEXT).map(|b| decode_utf16_nul(&b));
                Ok(read_global_bytes(fmt)
                    .and_then(|raw| decode_windows_cf_html(&raw))
                    .map(|html| ClipboardPayload::Html { html, alt_text }))
            }
            ClipboardFormat::ImageRgba => Ok(read_global_bytes(CF_DIB)
                .and_then(|raw| decode_rgba_from_dib(&raw))
                .map(ClipboardPayload::Image)),
            ClipboardFormat::Files => Ok(read_global_bytes(CF_HDROP)
                .map(|raw| decode_hdrop_paths(&raw))
                .filter(|paths| !paths.is_empty())
                .map(|paths| ClipboardPayload::Files { paths })),
        }
    }

    pub fn write(payload: &ClipboardPayload) -> OsCapabilityResult<()> {
        let _guard = ClipboardGuard::open()?;
        if unsafe { EmptyClipboard() } == 0 {
            return Err(OsCapabilityError::Unavailable);
        }
        match payload {
            ClipboardPayload::Text { text } => {
                set_global_bytes(CF_UNICODETEXT, &encode_utf16_nul_bytes(text))
            }
            ClipboardPayload::Html { html, alt_text } => {
                let fmt = html_format_id();
                if fmt == 0 {
                    return Err(OsCapabilityError::Unavailable);
                }
                set_global_bytes(fmt, &encode_windows_cf_html(html))?;
                if let Some(alt) = alt_text {
                    set_global_bytes(CF_UNICODETEXT, &encode_utf16_nul_bytes(alt))?;
                }
                Ok(())
            }
            ClipboardPayload::Image(img) => {
                let dib = encode_dib_from_rgba(img)?;
                set_global_bytes(CF_DIB, &dib)
            }
            ClipboardPayload::Files { paths } => {
                let hdrop = encode_hdrop_paths(paths);
                set_global_bytes(CF_HDROP, &hdrop)
            }
        }
    }
}

#[cfg(all(target_os = "windows", not(feature = "desktop-clipboard")))]
pub fn read(format: ClipboardFormat) -> OsCapabilityResult<Option<ClipboardPayload>> {
    native::read(format)
}

#[cfg(all(target_os = "windows", not(feature = "desktop-clipboard")))]
pub fn write(payload: &ClipboardPayload) -> OsCapabilityResult<()> {
    native::write(payload)
}
