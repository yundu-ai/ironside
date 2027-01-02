#![allow(unsafe_code)]
//! Verified macOS / iOS `wgpu-hal` Metal zero-copy `IOSurface` hardware texture import
//! (ADR-0031, ADR-0053).
//!
//! **Status: `VerifiedZeroCopy`** — backed by real `IOSurfaceRef` import via
//! `-[MTLDevice newTextureWithDescriptor:iosurface:plane:]`,
//! `wgpu_hal::metal::Device::texture_from_raw`, and `wgpu::Device::create_texture_from_hal` with
//! zero CPU pixel staging or copies, plus Metal GPU pixel readback and exact-once release tests.

use metal::foreign_types::ForeignType as _;
use objc::{msg_send, sel, sel_impl};

pub use super::apple_surface as apple_iosurface;
use super::external::{ExternalTextureFallbackReason, ExternalTexturePlatform};
use super::yuv::{YuvFormat, YuvFrameDescriptor};

/// Imports a single-plane `BGRA8` or `RGBA8` `IOSurface` into `device` via `wgpu-hal` Metal with
/// zero CPU staging or pixel copies.
pub(crate) fn import_rgba_or_bgra_iosurface(
    device: &wgpu::Device,
    native_handle: u64,
    width: u32,
    height: u32,
    use_srgb: bool,
) -> Result<wgpu::Texture, ExternalTextureFallbackReason> {
    if width == 0 || height == 0 {
        return Err(ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::MacOsIosSurface,
        ));
    }
    let Some(surface) = apple_iosurface::validate_iosurface(native_handle) else {
        return Err(ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::MacOsIosSurface,
        ));
    };
    let (sw, sh, bpe, planes, fourcc) = apple_iosurface::surface_info(surface);
    if planes != 0 || bpe != 4 || sw < width || sh < height {
        return Err(ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::MacOsIosSurface,
        ));
    }
    let (mtl_fmt, wgpu_fmt) = match (fourcc, use_srgb) {
        (apple_iosurface::FOURCC_RGBA8, true) => (
            metal::MTLPixelFormat::RGBA8Unorm_sRGB,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ),
        (apple_iosurface::FOURCC_RGBA8, false) => (
            metal::MTLPixelFormat::RGBA8Unorm,
            wgpu::TextureFormat::Rgba8Unorm,
        ),
        (apple_iosurface::FOURCC_BGRA8 | 0, true) => (
            metal::MTLPixelFormat::BGRA8Unorm_sRGB,
            wgpu::TextureFormat::Bgra8UnormSrgb,
        ),
        (apple_iosurface::FOURCC_BGRA8 | 0, false) => (
            metal::MTLPixelFormat::BGRA8Unorm,
            wgpu::TextureFormat::Bgra8Unorm,
        ),
        _ => {
            return Err(ExternalTextureFallbackReason::InvalidNativeHandle(
                ExternalTexturePlatform::MacOsIosSurface,
            ));
        }
    };
    wrap_iosurface_plane(
        device,
        surface,
        0,
        width,
        height,
        mtl_fmt,
        wgpu_fmt,
        "ironside-metal-iosurface-rgba",
    )
    .ok_or(ExternalTextureFallbackReason::UnsupportedGpuBackend(
        ExternalTexturePlatform::MacOsIosSurface,
    ))
}

/// Imports a bi-planar `NV12` or `P010` `IOSurface` into `(y_texture, uv_texture)` via `wgpu-hal`
/// Metal with zero CPU copies for direct binding into [`super::YuvPipelineState`].
pub(crate) fn import_yuv_iosurface(
    device: &wgpu::Device,
    native_handle: u64,
    desc: YuvFrameDescriptor,
) -> Result<(wgpu::Texture, wgpu::Texture), ExternalTextureFallbackReason> {
    if desc.width == 0 || desc.height == 0 {
        return Err(ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::MacOsIosSurface,
        ));
    }
    let Some(surface) = apple_iosurface::validate_iosurface(native_handle) else {
        return Err(ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::MacOsIosSurface,
        ));
    };
    if apple_iosurface::surface_info(surface).3 < 2 {
        return Err(ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::MacOsIosSurface,
        ));
    }
    let (cw, ch) = (desc.width.div_ceil(2), desc.height.div_ceil(2));
    let (yw, yh, ybpe) = apple_iosurface::plane_info(surface, 0);
    let (uvw, uvh, uvbpe) = apple_iosurface::plane_info(surface, 1);

    let (ey, euv, y_mtl, y_wgpu, uv_mtl, uv_wgpu) = match desc.format {
        YuvFormat::Nv12 => (
            1usize,
            2usize,
            metal::MTLPixelFormat::R8Unorm,
            wgpu::TextureFormat::R8Unorm,
            metal::MTLPixelFormat::RG8Unorm,
            wgpu::TextureFormat::Rg8Unorm,
        ),
        // Matches `YuvPipelineState`'s MSB-aligned little-endian 10-bit unpack (`Rg8Unorm` 2 Bpp +
        // `Rgba8Unorm` 4 Bpp) without requiring `wgpu::Features::TEXTURE_FORMAT_16BIT_NORM`.
        YuvFormat::P010 => (
            2usize,
            4usize,
            metal::MTLPixelFormat::RG8Unorm,
            wgpu::TextureFormat::Rg8Unorm,
            metal::MTLPixelFormat::RGBA8Unorm,
            wgpu::TextureFormat::Rgba8Unorm,
        ),
    };
    if ybpe != ey || uvbpe != euv || yw < desc.width || yh < desc.height || uvw < cw || uvh < ch {
        return Err(ExternalTextureFallbackReason::InvalidNativeHandle(
            ExternalTexturePlatform::MacOsIosSurface,
        ));
    }

    let y_tex = wrap_iosurface_plane(
        device,
        surface,
        0,
        desc.width,
        desc.height,
        y_mtl,
        y_wgpu,
        "ironside-metal-iosurface-yuv-y",
    )
    .ok_or(ExternalTextureFallbackReason::UnsupportedGpuBackend(
        ExternalTexturePlatform::MacOsIosSurface,
    ))?;
    let uv_tex = wrap_iosurface_plane(
        device,
        surface,
        1,
        cw,
        ch,
        uv_mtl,
        uv_wgpu,
        "ironside-metal-iosurface-yuv-uv",
    )
    .ok_or(ExternalTextureFallbackReason::UnsupportedGpuBackend(
        ExternalTexturePlatform::MacOsIosSurface,
    ))?;
    Ok((y_tex, uv_tex))
}

/// Imports a bi-planar `P010` `IOSurface` as native 16-bit normalized `(R16Unorm, Rg16Unorm)`
/// Metal textures when `device` has [`wgpu::Features::TEXTURE_FORMAT_16BIT_NORM`] enabled.
#[cfg(test)]
pub(crate) fn import_p010_iosurface_unorm16(
    device: &wgpu::Device,
    native_handle: u64,
    width: u32,
    height: u32,
) -> Option<(wgpu::Texture, wgpu::Texture)> {
    if width == 0
        || height == 0
        || !device
            .features()
            .contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM)
    {
        return None;
    }
    let surface = apple_iosurface::validate_iosurface(native_handle)?;
    if apple_iosurface::surface_info(surface).3 < 2 {
        return None;
    }
    let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
    let (yw, yh, ybpe) = apple_iosurface::plane_info(surface, 0);
    let (uvw, uvh, uvbpe) = apple_iosurface::plane_info(surface, 1);
    if ybpe != 2 || uvbpe != 4 || yw < width || yh < height || uvw < cw || uvh < ch {
        return None;
    }
    let y_tex = wrap_iosurface_plane(
        device,
        surface,
        0,
        width,
        height,
        metal::MTLPixelFormat::R16Unorm,
        wgpu::TextureFormat::R16Unorm,
        "ironside-metal-iosurface-p010-y16",
    )?;
    let uv_tex = wrap_iosurface_plane(
        device,
        surface,
        1,
        cw,
        ch,
        metal::MTLPixelFormat::RG16Unorm,
        wgpu::TextureFormat::Rg16Unorm,
        "ironside-metal-iosurface-p010-uv16",
    )?;
    Some((y_tex, uv_tex))
}

#[allow(clippy::too_many_arguments, unexpected_cfgs)]
fn wrap_iosurface_plane(
    device: &wgpu::Device,
    surface: apple_iosurface::IOSurfaceRef,
    plane: usize,
    width: u32,
    height: u32,
    mtl_format: metal::MTLPixelFormat,
    wgpu_format: wgpu::TextureFormat,
    label: &str,
) -> Option<wgpu::Texture> {
    // Drop `as_hal` guard before `create_texture_from_hal` to avoid re-entrant `wgpu-core` locks.
    let mtl_tex = unsafe {
        device.as_hal::<wgpu_hal::api::Metal>().and_then(|hal_dev| {
            objc::rc::autoreleasepool(|| {
                let raw_dev = hal_dev.raw_device().lock();
                #[cfg(target_os = "macos")]
                let storage_mode = if raw_dev.has_unified_memory() {
                    metal::MTLStorageMode::Shared
                } else {
                    metal::MTLStorageMode::Managed
                };
                #[cfg(target_os = "ios")]
                let storage_mode = metal::MTLStorageMode::Shared;

                let desc = metal::TextureDescriptor::new();
                desc.set_texture_type(metal::MTLTextureType::D2);
                desc.set_pixel_format(mtl_format);
                desc.set_width(u64::from(width));
                desc.set_height(u64::from(height));
                desc.set_depth(1);
                desc.set_mipmap_level_count(1);
                desc.set_sample_count(1);
                desc.set_array_length(1);
                desc.set_usage(metal::MTLTextureUsage::ShaderRead);
                desc.set_storage_mode(storage_mode);

                let dev_ptr: *mut objc::runtime::Object = raw_dev.as_ptr().cast();
                let desc_ptr: *mut objc::runtime::Object = desc.as_ptr().cast();
                let raw_tex: *mut metal::MTLTexture = msg_send![
                    dev_ptr,
                    newTextureWithDescriptor: desc_ptr
                    iosurface: surface
                    plane: plane as metal::NSUInteger
                ];
                drop(raw_dev);
                if raw_tex.is_null() {
                    return None;
                }
                // `newTextureWithDescriptor:iosurface:plane:` returns a +1 retained `MTLTexture`
                // that also internally retains `surface` until deallocated.
                let tex = metal::Texture::from_ptr(raw_tex);
                tex.set_label(label);
                Some(tex)
            })
        })
    }?;

    let extent = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let hal_tex = unsafe {
        wgpu_hal::metal::Device::texture_from_raw(
            mtl_tex,
            wgpu_format,
            metal::MTLTextureType::D2,
            1,
            1,
            wgpu_hal::CopyExtent::from(extent),
        )
    };
    let wgpu_desc = wgpu::TextureDescriptor {
        label: Some(label),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu_format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    };
    Some(unsafe { device.create_texture_from_hal::<wgpu_hal::api::Metal>(hal_tex, &wgpu_desc) })
}
