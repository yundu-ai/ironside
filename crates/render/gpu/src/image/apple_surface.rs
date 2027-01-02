#![allow(unsafe_code)]
//! Pure CoreFoundation + `IOSurface.framework` allocation, locking, row-strided pixel upload,
//! inspection, and RAII ownership utilities for macOS / iOS (zero extra third-party crates).

use std::ffi::c_void;
use std::ptr::{self, NonNull};

use ironside_core::types::Error;

/// CoreVideo FourCC `'BGRA'` (`kCVPixelFormatType_32BGRA`).
pub const FOURCC_BGRA8: u32 = u32::from_be_bytes(*b"BGRA");
/// CoreVideo FourCC `'RGBA'` (`kCVPixelFormatType_32RGBA`).
pub const FOURCC_RGBA8: u32 = u32::from_be_bytes(*b"RGBA");
/// CoreVideo FourCC `'420v'` (`kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange`).
pub const FOURCC_NV12_VIDEO: u32 = u32::from_be_bytes(*b"420v");
/// CoreVideo FourCC `'420f'` (`kCVPixelFormatType_420YpCbCr8BiPlanarFullRange`).
pub const FOURCC_NV12_FULL: u32 = u32::from_be_bytes(*b"420f");
/// CoreVideo FourCC `'x420'` (`kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange`).
pub const FOURCC_P010_VIDEO: u32 = u32::from_be_bytes(*b"x420");
/// CoreVideo FourCC `'xf20'` (`kCVPixelFormatType_420YpCbCr10BiPlanarFullRange`).
pub const FOURCC_P010_FULL: u32 = u32::from_be_bytes(*b"xf20");

const K_CF_NUMBER_SINT64_TYPE: isize = 4;
const K_IOSURFACE_SUCCESS: i32 = 0;

type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
pub(crate) type IOSurfaceRef = *mut c_void;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFTypeArrayCallBacks: c_void;
    fn CFRelease(cf: CFTypeRef);
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFNumberCreate(alloc: CFTypeRef, kind: isize, val: *const c_void) -> CFTypeRef;
    fn CFDictionaryCreateMutable(
        alloc: CFTypeRef,
        cap: isize,
        kcb: *const c_void,
        vcb: *const c_void,
    ) -> *mut c_void;
    fn CFDictionarySetValue(dict: *mut c_void, key: *const c_void, val: *const c_void);
    fn CFArrayCreate(
        alloc: CFTypeRef,
        vals: *const *const c_void,
        len: isize,
        cb: *const c_void,
    ) -> CFTypeRef;
}

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    static kIOSurfaceAllocSize: CFStringRef;
    static kIOSurfaceWidth: CFStringRef;
    static kIOSurfaceHeight: CFStringRef;
    static kIOSurfaceBytesPerElement: CFStringRef;
    static kIOSurfaceBytesPerRow: CFStringRef;
    static kIOSurfacePixelFormat: CFStringRef;
    static kIOSurfacePlaneInfo: CFStringRef;
    static kIOSurfacePlaneWidth: CFStringRef;
    static kIOSurfacePlaneHeight: CFStringRef;
    static kIOSurfacePlaneBytesPerElement: CFStringRef;
    static kIOSurfacePlaneBytesPerRow: CFStringRef;
    static kIOSurfacePlaneOffset: CFStringRef;
    static kIOSurfacePlaneSize: CFStringRef;
    fn IOSurfaceGetTypeID() -> usize;
    fn IOSurfaceCreate(properties: CFTypeRef) -> IOSurfaceRef;
    fn IOSurfaceLock(buffer: IOSurfaceRef, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(buffer: IOSurfaceRef, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceAlignProperty(property: CFStringRef, value: usize) -> usize;
    fn IOSurfaceGetWidth(buffer: IOSurfaceRef) -> usize;
    fn IOSurfaceGetHeight(buffer: IOSurfaceRef) -> usize;
    fn IOSurfaceGetBytesPerElement(buffer: IOSurfaceRef) -> usize;
    fn IOSurfaceGetBytesPerRow(buffer: IOSurfaceRef) -> usize;
    fn IOSurfaceGetBaseAddress(buffer: IOSurfaceRef) -> *mut c_void;
    fn IOSurfaceGetPixelFormat(buffer: IOSurfaceRef) -> u32;
    fn IOSurfaceGetPlaneCount(buffer: IOSurfaceRef) -> usize;
    fn IOSurfaceGetWidthOfPlane(buffer: IOSurfaceRef, plane: usize) -> usize;
    fn IOSurfaceGetHeightOfPlane(buffer: IOSurfaceRef, plane: usize) -> usize;
    fn IOSurfaceGetBytesPerElementOfPlane(buffer: IOSurfaceRef, plane: usize) -> usize;
    fn IOSurfaceGetBytesPerRowOfPlane(buffer: IOSurfaceRef, plane: usize) -> usize;
    fn IOSurfaceGetBaseAddressOfPlane(buffer: IOSurfaceRef, plane: usize) -> *mut c_void;
}

struct CfOwned(CFTypeRef);

impl CfOwned {
    fn new(ptr: CFTypeRef) -> Result<Self, Error> {
        (!ptr.is_null())
            .then_some(Self(ptr))
            .ok_or_else(|| Error::RenderError("CoreFoundation allocation failed".into()))
    }
}

impl Drop for CfOwned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn cf_dict(entries: &[(CFStringRef, usize)], extra_cap: isize) -> Result<CfOwned, Error> {
    let dict = CfOwned::new(unsafe {
        CFDictionaryCreateMutable(
            ptr::null(),
            entries.len() as isize + extra_cap,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
            (&raw const kCFTypeDictionaryValueCallBacks).cast(),
        )
        .cast()
    })?;
    for &(key, val) in entries {
        let v64 = i64::try_from(val)
            .map_err(|_| Error::RenderError(format!("IOSurface property overflow: {val}")))?;
        let num = CfOwned::new(unsafe {
            CFNumberCreate(
                ptr::null(),
                K_CF_NUMBER_SINT64_TYPE,
                (&raw const v64).cast(),
            )
        })?;
        unsafe { CFDictionarySetValue(dict.0.cast_mut(), key, num.0) };
    }
    Ok(dict)
}

fn plane_dict(
    w: usize,
    h: usize,
    bpe: usize,
    bpr: usize,
    off: usize,
    size: usize,
) -> Result<CfOwned, Error> {
    unsafe {
        cf_dict(
            &[
                (kIOSurfacePlaneWidth, w),
                (kIOSurfacePlaneHeight, h),
                (kIOSurfacePlaneBytesPerElement, bpe),
                (kIOSurfacePlaneBytesPerRow, bpr),
                (kIOSurfacePlaneOffset, off),
                (kIOSurfacePlaneSize, size),
            ],
            0,
        )
    }
}

fn align_prop(property: CFStringRef, value: usize) -> usize {
    unsafe { IOSurfaceAlignProperty(property, value) }.max(value)
}

/// RAII owner of a CoreFoundation-retained `IOSurfaceRef`.
pub struct OwnedIoSurface {
    ptr: NonNull<c_void>,
}

// SAFETY: `IOSurfaceRef` is a thread-safe kernel-backed CoreFoundation surface handle.
unsafe impl Send for OwnedIoSurface {}
unsafe impl Sync for OwnedIoSurface {}

impl OwnedIoSurface {
    pub fn create_single_plane_4bpp(w: u32, h: u32, fourcc: u32) -> Result<Self, Error> {
        if w == 0 || h == 0 {
            return Err(Error::RenderError(format!(
                "invalid IOSurface size: {w}x{h}"
            )));
        }
        let (wu, hu) = (w as usize, h as usize);
        let bpr = align_prop(unsafe { kIOSurfaceBytesPerRow }, wu * 4);
        let alloc = bpr
            .checked_mul(hu)
            .ok_or_else(|| Error::RenderError("IOSurface size overflow".into()))?;
        let dict = unsafe {
            cf_dict(
                &[
                    (kIOSurfaceWidth, wu),
                    (kIOSurfaceHeight, hu),
                    (kIOSurfaceBytesPerElement, 4),
                    (kIOSurfaceBytesPerRow, bpr),
                    (kIOSurfaceAllocSize, alloc),
                    (kIOSurfacePixelFormat, fourcc as usize),
                ],
                0,
            )?
        };
        let ptr = NonNull::new(unsafe { IOSurfaceCreate(dict.0) })
            .ok_or_else(|| Error::RenderError("IOSurfaceCreate returned null".into()))?;
        Ok(Self { ptr })
    }

    pub fn create_biplanar_420(
        w: u32,
        h: u32,
        y_bpe: usize,
        uv_bpe: usize,
        fourcc: u32,
    ) -> Result<Self, Error> {
        if w == 0 || h == 0 {
            return Err(Error::RenderError(format!(
                "invalid planar IOSurface size: {w}x{h}"
            )));
        }
        let (yw, yh) = (w as usize, h as usize);
        let (cw, ch) = (w.div_ceil(2) as usize, h.div_ceil(2) as usize);
        let y_bpr = align_prop(unsafe { kIOSurfacePlaneBytesPerRow }, yw * y_bpe);
        let y_sz = align_prop(unsafe { kIOSurfacePlaneSize }, y_bpr * yh);
        let uv_off = align_prop(unsafe { kIOSurfacePlaneOffset }, y_sz);
        let uv_bpr = align_prop(unsafe { kIOSurfacePlaneBytesPerRow }, cw * uv_bpe);
        let uv_sz = align_prop(unsafe { kIOSurfacePlaneSize }, uv_bpr * ch);
        let alloc = uv_off
            .checked_add(uv_sz)
            .ok_or_else(|| Error::RenderError("IOSurface planar size overflow".into()))?;

        let p0 = plane_dict(yw, yh, y_bpe, y_bpr, 0, y_sz)?;
        let p1 = plane_dict(cw, ch, uv_bpe, uv_bpr, uv_off, uv_sz)?;
        let planes = [p0.0, p1.0];
        let arr = CfOwned::new(unsafe {
            CFArrayCreate(
                ptr::null(),
                planes.as_ptr(),
                2,
                (&raw const kCFTypeArrayCallBacks).cast(),
            )
        })?;
        let dict = unsafe {
            cf_dict(
                &[
                    (kIOSurfaceWidth, yw),
                    (kIOSurfaceHeight, yh),
                    (kIOSurfacePixelFormat, fourcc as usize),
                    (kIOSurfaceAllocSize, alloc),
                ],
                1,
            )?
        };
        unsafe { CFDictionarySetValue(dict.0.cast_mut(), kIOSurfacePlaneInfo, arr.0) };
        let ptr = NonNull::new(unsafe { IOSurfaceCreate(dict.0) })
            .ok_or_else(|| Error::RenderError("bi-planar IOSurfaceCreate returned null".into()))?;
        Ok(Self { ptr })
    }

    pub fn write_single_plane(&self, pixels: &[u8], row_bytes: usize) -> Result<(), Error> {
        let surf = self.ptr.as_ptr();
        let h = unsafe { IOSurfaceGetHeight(surf) };
        if row_bytes.checked_mul(h) != Some(pixels.len()) {
            return Err(Error::RenderError(
                "IOSurface buffer length mismatch".into(),
            ));
        }
        with_locked_surface(surf, || {
            copy_rows(
                unsafe { IOSurfaceGetBaseAddress(surf) }.cast::<u8>(),
                unsafe { IOSurfaceGetBytesPerRow(surf) },
                pixels,
                row_bytes,
                h,
            )
        })
    }

    pub fn write_biplanar(
        &self,
        y: &[u8],
        y_row: usize,
        uv: &[u8],
        uv_row: usize,
    ) -> Result<(), Error> {
        let surf = self.ptr.as_ptr();
        if unsafe { IOSurfaceGetPlaneCount(surf) } < 2 {
            return Err(Error::RenderError(
                "IOSurface has fewer than 2 planes".into(),
            ));
        }
        let (yh, uvh) = unsafe {
            (
                IOSurfaceGetHeightOfPlane(surf, 0),
                IOSurfaceGetHeightOfPlane(surf, 1),
            )
        };
        if y_row * yh != y.len() || uv_row * uvh != uv.len() {
            return Err(Error::RenderError(
                "bi-planar IOSurface plane length mismatch".into(),
            ));
        }
        with_locked_surface(surf, || {
            copy_rows(
                unsafe { IOSurfaceGetBaseAddressOfPlane(surf, 0) }.cast::<u8>(),
                unsafe { IOSurfaceGetBytesPerRowOfPlane(surf, 0) },
                y,
                y_row,
                yh,
            )?;
            copy_rows(
                unsafe { IOSurfaceGetBaseAddressOfPlane(surf, 1) }.cast::<u8>(),
                unsafe { IOSurfaceGetBytesPerRowOfPlane(surf, 1) },
                uv,
                uv_row,
                uvh,
            )
        })
    }

    #[cfg(test)]
    pub(crate) fn as_raw_handle(&self) -> u64 {
        self.ptr.as_ptr() as usize as u64
    }

    /// Transfers ownership of the retained `IOSurfaceRef` to a raw `u64` handle; caller must
    /// release it exact-once via [`release_raw`].
    pub fn into_raw_handle(self) -> u64 {
        let raw = self.ptr.as_ptr() as usize as u64;
        std::mem::forget(self);
        raw
    }
}

impl Drop for OwnedIoSurface {
    fn drop(&mut self) {
        unsafe { CFRelease(self.ptr.as_ptr().cast()) };
    }
}

fn with_locked_surface<F: FnOnce() -> Result<(), Error>>(
    surf: IOSurfaceRef,
    f: F,
) -> Result<(), Error> {
    let rc = unsafe { IOSurfaceLock(surf, 0, ptr::null_mut()) };
    if rc != K_IOSURFACE_SUCCESS {
        return Err(Error::RenderError(format!("IOSurfaceLock failed ({rc})")));
    }
    let res = f();
    let _ = unsafe { IOSurfaceUnlock(surf, 0, ptr::null_mut()) };
    res
}

fn copy_rows(
    base: *mut u8,
    stride: usize,
    src: &[u8],
    row_bytes: usize,
    h: usize,
) -> Result<(), Error> {
    if base.is_null() || stride < row_bytes {
        return Err(Error::RenderError(
            "IOSurface base null or stride smaller than row".into(),
        ));
    }
    for row in 0..h {
        let slice = &src[row * row_bytes..(row + 1) * row_bytes];
        unsafe { ptr::copy_nonoverlapping(slice.as_ptr(), base.add(row * stride), row_bytes) };
    }
    Ok(())
}

pub fn create_raw_bgra8(w: u32, h: u32, bgra: &[u8]) -> Result<u64, Error> {
    let surf = OwnedIoSurface::create_single_plane_4bpp(w, h, FOURCC_BGRA8)?;
    surf.write_single_plane(bgra, (w as usize) * 4)?;
    Ok(surf.into_raw_handle())
}

pub fn create_raw_rgba8(w: u32, h: u32, rgba: &[u8]) -> Result<u64, Error> {
    let surf = OwnedIoSurface::create_single_plane_4bpp(w, h, FOURCC_RGBA8)?;
    surf.write_single_plane(rgba, (w as usize) * 4)?;
    Ok(surf.into_raw_handle())
}

pub fn create_raw_nv12(w: u32, h: u32, full: bool, y: &[u8], uv: &[u8]) -> Result<u64, Error> {
    let fourcc = if full {
        FOURCC_NV12_FULL
    } else {
        FOURCC_NV12_VIDEO
    };
    let surf = OwnedIoSurface::create_biplanar_420(w, h, 1, 2, fourcc)?;
    surf.write_biplanar(y, w as usize, uv, (w.div_ceil(2) as usize) * 2)?;
    Ok(surf.into_raw_handle())
}

pub fn create_raw_p010(w: u32, h: u32, full: bool, y: &[u8], uv: &[u8]) -> Result<u64, Error> {
    let fourcc = if full {
        FOURCC_P010_FULL
    } else {
        FOURCC_P010_VIDEO
    };
    let surf = OwnedIoSurface::create_biplanar_420(w, h, 2, 4, fourcc)?;
    surf.write_biplanar(y, (w as usize) * 2, uv, (w.div_ceil(2) as usize) * 4)?;
    Ok(surf.into_raw_handle())
}

pub fn release_raw(native_handle: u64) {
    let ptr = native_handle as usize as CFTypeRef;
    if !ptr.is_null() {
        unsafe { CFRelease(ptr) };
    }
}

pub(crate) fn validate_iosurface(native_handle: u64) -> Option<IOSurfaceRef> {
    let ptr = native_handle as usize as IOSurfaceRef;
    (!ptr.is_null() && unsafe { CFGetTypeID(ptr.cast()) == IOSurfaceGetTypeID() }).then_some(ptr)
}

pub(crate) fn surface_info(surface: IOSurfaceRef) -> (u32, u32, usize, usize, u32) {
    unsafe {
        (
            IOSurfaceGetWidth(surface) as u32,
            IOSurfaceGetHeight(surface) as u32,
            IOSurfaceGetBytesPerElement(surface),
            IOSurfaceGetPlaneCount(surface),
            IOSurfaceGetPixelFormat(surface),
        )
    }
}

pub(crate) fn plane_info(surface: IOSurfaceRef, plane: usize) -> (u32, u32, usize) {
    unsafe {
        (
            IOSurfaceGetWidthOfPlane(surface, plane) as u32,
            IOSurfaceGetHeightOfPlane(surface, plane) as u32,
            IOSurfaceGetBytesPerElementOfPlane(surface, plane),
        )
    }
}
