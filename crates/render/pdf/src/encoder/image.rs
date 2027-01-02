//! PDF 1.4 `/XObject /Image` + `/SMask` encoding with optional pure-Rust zlib Flate framing.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ironside_core::geometry::Rect;
use ironside_core::scene::ImageId;

use super::geometry::pdf_y_rect;

/// Stream compression mode for embedded PDF `/XObject /Image` objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PdfImageEncoding {
    /// Uncompressed raw RGB / Grayscale bytes.
    #[default]
    Raw,
    /// RFC 1950 zlib / RFC 1951 DEFLATE framed stream (`/Filter /FlateDecode`).
    Flate,
}

/// RGBA8 raster image payload supplied by a [`PdfImageProvider`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfImageData {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl PdfImageData {
    /// Validates dimensions and constructs an RGBA8 image payload.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("PDF image dimensions must be non-zero".to_string());
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| "PDF image dimensions overflow usize".to_string())?;
        if rgba.len() != expected {
            return Err(format!(
                "PDF image RGBA buffer length mismatch: expected {expected} bytes for {width}x{height}, got {}",
                rgba.len()
            ));
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// Returns `true` when any pixel has a non-opaque alpha value (`a < 255`).
    pub fn has_alpha(&self) -> bool {
        self.rgba.chunks_exact(4).any(|px| px[3] < 255)
    }

    /// Returns `true` when buffer dimensions and RGBA byte length are self-consistent.
    pub(super) fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && (self.width as usize)
                .checked_mul(self.height as usize)
                .and_then(|px| px.checked_mul(4))
                == Some(self.rgba.len())
    }
}

/// Optional host-supplied image resolver mapping [`ImageId`] draw calls to RGBA8 pixel buffers.
pub trait PdfImageProvider {
    fn resolve_image(&self, id: ImageId) -> Option<PdfImageData>;
}

/// Simple in-memory [`PdfImageProvider`] keyed by [`ImageId`].
#[derive(Debug, Default, Clone)]
pub struct MemoryImageProvider {
    images: BTreeMap<u64, PdfImageData>,
}

impl MemoryImageProvider {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, id: ImageId, data: PdfImageData) -> &mut Self {
        self.images.insert(id.0, data);
        self
    }

    pub fn len(&self) -> usize {
        self.images.len()
    }

    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }
}

impl PdfImageProvider for MemoryImageProvider {
    fn resolve_image(&self, id: ImageId) -> Option<PdfImageData> {
        self.images.get(&id.0).cloned()
    }
}

/// Wraps raw bytes in a valid RFC 1950 zlib stream using RFC 1951 stored DEFLATE blocks and
/// an Adler-32 checksum trailer, requiring zero external dependencies.
pub(super) fn zlib_encode_stored(data: &[u8]) -> Vec<u8> {
    const MAX_BLOCK: usize = 65_535;
    let block_count = data.len().div_ceil(MAX_BLOCK).max(1);
    let mut out = Vec::with_capacity(2 + data.len() + block_count * 5 + 4);
    // Zlib header: CM=8 (DEFLATE), CINFO=7 (32K window), FCHECK satisfies (0x7801 % 31 == 0).
    out.push(0x78);
    out.push(0x01);

    if data.is_empty() {
        out.push(0x01);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(!0u16).to_le_bytes());
    } else {
        let mut offset = 0usize;
        while offset < data.len() {
            let end = (offset + MAX_BLOCK).min(data.len());
            let chunk = &data[offset..end];
            let is_final = end == data.len();
            let len = chunk.len() as u16;
            out.push(u8::from(is_final));
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
            offset = end;
        }
    }

    let adler = adler32(data);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65_521;
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &b in data {
        s1 = (s1 + u32::from(b)) % MOD_ADLER;
        s2 = (s2 + s1) % MOD_ADLER;
    }
    (s2 << 16) | s1
}

/// Builds the main RGB `/XObject /Image` object and optional grayscale `/SMask` object.
pub(super) fn build_image_objects(
    data: &PdfImageData,
    encoding: PdfImageEncoding,
    smask_obj_id: Option<usize>,
) -> (Vec<u8>, Option<Vec<u8>>) {
    let px_count = (data.width as usize) * (data.height as usize);
    let mut rgb = Vec::with_capacity(px_count * 3);
    let mut alpha = smask_obj_id.map(|_| Vec::with_capacity(px_count));

    for px in data.rgba.chunks_exact(4) {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
        if let Some(a_buf) = alpha.as_mut() {
            a_buf.push(px[3]);
        }
    }

    let (rgb_stream, filter_clause) = encode_stream(&rgb, encoding);
    let smask_clause = smask_obj_id
        .map(|id| format!(" /SMask {id} 0 R"))
        .unwrap_or_default();
    let img_header = format!(
        "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8{filter_clause}{smask_clause} /Length {} >>\nstream\n",
        data.width,
        data.height,
        rgb_stream.len()
    );
    let mut img_obj = Vec::with_capacity(img_header.len() + rgb_stream.len() + 12);
    img_obj.extend_from_slice(img_header.as_bytes());
    img_obj.extend_from_slice(&rgb_stream);
    img_obj.extend_from_slice(b"\nendstream");

    let smask_obj = alpha.map(|a_bytes| {
        let (a_stream, a_filter) = encode_stream(&a_bytes, encoding);
        let hdr = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8{a_filter} /Length {} >>\nstream\n",
            data.width,
            data.height,
            a_stream.len()
        );
        let mut obj = Vec::with_capacity(hdr.len() + a_stream.len() + 12);
        obj.extend_from_slice(hdr.as_bytes());
        obj.extend_from_slice(&a_stream);
        obj.extend_from_slice(b"\nendstream");
        obj
    });

    (img_obj, smask_obj)
}

fn encode_stream(raw: &[u8], encoding: PdfImageEncoding) -> (Vec<u8>, &'static str) {
    match encoding {
        PdfImageEncoding::Raw => (raw.to_vec(), ""),
        PdfImageEncoding::Flate => (zlib_encode_stored(raw), " /Filter /FlateDecode"),
    }
}

/// Emits PDF `cm` + `Do` operators to draw an `/XObject /Image` (with optional UV subrect clip).
pub(super) fn write_image_draw(
    out: &mut String,
    page_h: f32,
    rect: Rect<f32>,
    im_name: &str,
    uv: [f32; 4],
    gs: Option<&str>,
) {
    let pdf_y = pdf_y_rect(page_h, rect);
    let [u0, v0, u1, v1] = uv;
    let is_subrect =
        u0.abs() > 1e-4 || v0.abs() > 1e-4 || (u1 - 1.0).abs() > 1e-4 || (v1 - 1.0).abs() > 1e-4;

    let _ = writeln!(out, "q");
    if let Some(name) = gs {
        let _ = writeln!(out, "{name} gs");
    }
    if is_subrect {
        let _ = writeln!(
            out,
            "{:.2} {:.2} {:.2} {:.2} re W n",
            rect.x, pdf_y, rect.width, rect.height
        );
        let du = (u1 - u0).abs().max(1e-4);
        let dv = (v1 - v0).abs().max(1e-4);
        let full_w = rect.width / du;
        let full_h = rect.height / dv;
        let tx = rect.x - u0 * full_w;
        let ty = pdf_y - (1.0 - v1) * full_h;
        let _ = writeln!(
            out,
            "{full_w:.2} 0 0 {full_h:.2} {tx:.2} {ty:.2} cm {im_name} Do Q"
        );
    } else {
        let _ = writeln!(
            out,
            "{:.2} 0 0 {:.2} {:.2} {:.2} cm {im_name} Do Q",
            rect.width, rect.height, rect.x, pdf_y
        );
    }
}
