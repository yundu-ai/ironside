//! Linear sRGB color conversion, surface format preference, and MSAA capability negotiation.

use ironside_core::style::Color;
use ironside_core::types::Error;

/// Exact IEC 61966-2-1 sRGB EOTF converting normalized sRGB `[0.0, 1.0]` to linear light.
pub(crate) fn srgb_to_linear(channel: f32) -> f32 {
    let c = channel.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Converts an 8-bit sRGB channel to linear light `[0.0, 1.0]`.
pub(crate) fn srgb_u8_to_linear(value: u8) -> f32 {
    srgb_to_linear(f32::from(value) / 255.0)
}

/// Converts an 8-bit sRGB [`Color`] to shader RGBA floats.
///
/// When rendering to an `is_srgb()` target, RGB channels are decoded to linear light so hardware
/// alpha blending, gradients, shadows, blur, and anti-aliasing operate in linear light before the
/// hardware encodes back to sRGB on store. Alpha is always linear. For non-sRGB fallback targets,
/// RGB remains normalized without decoding to avoid double-gamma darkening.
pub(crate) fn color_to_f32(color: Color, is_srgb_target: bool) -> [f32; 4] {
    if is_srgb_target {
        [
            srgb_u8_to_linear(color.r),
            srgb_u8_to_linear(color.g),
            srgb_u8_to_linear(color.b),
            f32::from(color.a) / 255.0,
        ]
    } else {
        [
            f32::from(color.r) / 255.0,
            f32::from(color.g) / 255.0,
            f32::from(color.b) / 255.0,
            f32::from(color.a) / 255.0,
        ]
    }
}

pub(crate) fn color_to_f32_with_opacity(
    color: Color,
    opacity: f32,
    is_srgb_target: bool,
) -> [f32; 4] {
    let mut c = color_to_f32(color, is_srgb_target);
    c[3] *= opacity.clamp(0.0, 1.0);
    c
}

/// Selects the preferred surface texture format: prefers hardware sRGB formats (`is_srgb()`),
/// falling back to the first supported format only when no sRGB format is advertised.
pub(super) fn select_surface_format(
    formats: &[wgpu::TextureFormat],
) -> Option<wgpu::TextureFormat> {
    formats
        .iter()
        .copied()
        .find(|fmt| fmt.is_srgb())
        .or_else(|| formats.first().copied())
}

/// Validates and negotiates the requested MSAA sample count (`1` or `4`) against the adapter's
/// format capabilities. Requests for `4` gracefully fall back to `1` if the adapter does not
/// advertise `MULTISAMPLE_X4` for the chosen target format.
pub(super) fn negotiate_sample_count(
    requested: u32,
    format_flags: wgpu::TextureFormatFeatureFlags,
) -> Result<u32, Error> {
    match requested {
        1 => Ok(1),
        4 => {
            if format_flags.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4) {
                Ok(4)
            } else {
                Ok(1)
            }
        }
        other => Err(Error::RenderError(format!(
            "unsupported MSAA sample_count {other}; expected 1 or 4"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_to_linear_matches_iec_61966_2_1_reference_points() {
        assert_eq!(srgb_to_linear(0.0), 0.0);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        // sRGB 0.5 corresponds to ~0.214041 in linear light.
        assert!((srgb_to_linear(0.5) - 0.214_041_14).abs() < 1e-5);
        // Linear segment below 0.04045.
        assert!((srgb_to_linear(0.04045) - (0.04045 / 12.92)).abs() < 1e-6);
    }

    #[test]
    fn color_to_f32_linearizes_rgb_for_srgb_targets_and_preserves_alpha() {
        let mid = Color::rgba(128, 128, 128, 128);
        let lin = color_to_f32(mid, true);
        let non_srgb = color_to_f32(mid, false);

        assert!((lin[0] - srgb_u8_to_linear(128)).abs() < 1e-6);
        assert!(lin[0] < 0.25, "sRGB 128 in linear light must be ~0.216");
        assert!(
            (lin[3] - (128.0 / 255.0)).abs() < 1e-6,
            "alpha must stay linear"
        );
        assert!((non_srgb[0] - (128.0 / 255.0)).abs() < 1e-6);
        assert!((non_srgb[3] - lin[3]).abs() < 1e-6);
    }

    #[test]
    fn select_surface_format_prefers_srgb_with_non_srgb_fallback() {
        let mixed = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Bgra8UnormSrgb,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ];
        assert_eq!(
            select_surface_format(&mixed),
            Some(wgpu::TextureFormat::Bgra8UnormSrgb)
        );

        let linear_only = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Rgba8Unorm,
        ];
        assert_eq!(
            select_surface_format(&linear_only),
            Some(wgpu::TextureFormat::Bgra8Unorm)
        );
        assert_eq!(select_surface_format(&[]), None);
    }

    #[test]
    fn negotiate_sample_count_respects_capabilities_and_rejects_invalid_values() {
        let with_4x = wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4;
        let without_4x = wgpu::TextureFormatFeatureFlags::empty();

        assert_eq!(negotiate_sample_count(1, with_4x).unwrap(), 1);
        assert_eq!(negotiate_sample_count(1, without_4x).unwrap(), 1);
        assert_eq!(negotiate_sample_count(4, with_4x).unwrap(), 4);
        assert_eq!(negotiate_sample_count(4, without_4x).unwrap(), 1);
        assert!(negotiate_sample_count(2, with_4x).is_err());
        assert!(negotiate_sample_count(8, with_4x).is_err());
    }
}
