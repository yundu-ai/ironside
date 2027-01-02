use std::io::Cursor;

use image::{ImageFormat, ImageReader, Limits};

use super::{BitmapDecodeOptions, BitmapError, DecodedBitmap};

/// Decodes PNG or JPEG bytes into tightly packed RGBA8 pixels using default resource limits.
pub fn decode_bitmap(bytes: &[u8]) -> Result<DecodedBitmap, BitmapError> {
    decode_bitmap_with_options(bytes, &BitmapDecodeOptions::default())
}

/// Decodes PNG or JPEG bytes into tightly packed RGBA8 pixels with explicit size and pixel limits.
pub fn decode_bitmap_with_options(
    bytes: &[u8],
    options: &BitmapDecodeOptions,
) -> Result<DecodedBitmap, BitmapError> {
    if bytes.len() > options.max_bytes {
        return Err(BitmapError::InputTooLarge {
            len: bytes.len(),
            max_bytes: options.max_bytes,
        });
    }

    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|err| BitmapError::Decode(err.to_string()))?;

    let format = reader
        .format()
        .ok_or_else(|| BitmapError::Decode("unrecognized image format".into()))?;
    match format {
        ImageFormat::Png | ImageFormat::Jpeg => {}
        other => {
            return Err(BitmapError::UnsupportedFormat(format!("{other:?}")));
        }
    }

    let dim_reader = ImageReader::with_format(Cursor::new(bytes), format);
    let (width, height) = dim_reader
        .into_dimensions()
        .map_err(|err| BitmapError::Decode(err.to_string()))?;

    if width == 0 || height == 0 {
        return Err(BitmapError::InvalidDimensions { width, height });
    }
    let pixels = u64::from(width) * u64::from(height);
    if width > options.max_dimension
        || height > options.max_dimension
        || pixels > options.max_pixels
    {
        return Err(BitmapError::ImageTooLarge {
            width,
            height,
            max_dimension: options.max_dimension,
            max_pixels: options.max_pixels,
        });
    }

    let mut decode_reader = ImageReader::with_format(Cursor::new(bytes), format);
    decode_reader.limits(build_limits(options));
    let dynamic = decode_reader
        .decode()
        .map_err(|err| BitmapError::Decode(err.to_string()))?;
    let rgba = dynamic.into_rgba8();
    let (actual_w, actual_h) = rgba.dimensions();
    DecodedBitmap::from_rgba(actual_w, actual_h, rgba.into_raw())
}

fn build_limits(options: &BitmapDecodeOptions) -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(options.max_dimension);
    limits.max_image_height = Some(options.max_dimension);
    // Allow codec scratch buffers (e.g. PNG deflate window) even for small pixel limits.
    limits.max_alloc = Some(options.max_pixels.saturating_mul(8).max(256 * 1024));
    limits
}
