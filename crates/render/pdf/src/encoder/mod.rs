//! Pure-Rust vector PDF 1.4 encoder translating paginated [`RenderScene`] frames into valid,
//! searchable vector PDF documents without external heavy PDF dependencies (ADR-0039 §3).

mod font;
mod geometry;
mod image;
mod ops;
mod shading;
mod svg_path;
mod text;
mod vector;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ironside_core::scene::RenderScene;

pub use image::{MemoryImageProvider, PdfImageData, PdfImageEncoding, PdfImageProvider};

/// Single paginated page submitted to [`PdfRenderer`].
#[derive(Debug, Clone)]
pub struct PdfPageSpec<'a> {
    pub width_pt: f32,
    pub height_pt: f32,
    pub scene: &'a RenderScene,
}

impl<'a> PdfPageSpec<'a> {
    /// Standard ISO A4 portrait page (`595.28 × 841.89 pt`).
    pub const fn a4_portrait(scene: &'a RenderScene) -> Self {
        Self {
            width_pt: 595.28,
            height_pt: 841.89,
            scene,
        }
    }

    /// Standard US Letter portrait page (`612 × 792 pt`).
    pub const fn letter_portrait(scene: &'a RenderScene) -> Self {
        Self {
            width_pt: 612.0,
            height_pt: 792.0,
            scene,
        }
    }

    pub fn custom(width_pt: f32, height_pt: f32, scene: &'a RenderScene) -> Self {
        Self {
            width_pt: width_pt.max(1.0),
            height_pt: height_pt.max(1.0),
            scene,
        }
    }
}

/// Document metadata embedded in the PDF `/Info` dictionary.
#[derive(Debug, Clone, Default)]
pub struct PdfDocumentMeta {
    pub title: Option<String>,
    pub author: Option<String>,
    pub creator: Option<String>,
}

/// Rendered searchable vector PDF output.
#[derive(Debug, Clone)]
pub struct PdfDocumentBytes {
    pub bytes: Vec<u8>,
    pub page_count: usize,
}

/// Layer-4 backend rendering paginated [`RenderScene`] pages to searchable vector PDF 1.4 bytes.
#[derive(Debug, Default, Clone)]
pub struct PdfRenderer {
    meta: PdfDocumentMeta,
    image_encoding: PdfImageEncoding,
}

impl PdfRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_meta(mut self, meta: PdfDocumentMeta) -> Self {
        self.meta = meta;
        self
    }

    /// Selects raw or zlib Flate (`/Filter /FlateDecode`) encoding for embedded image streams.
    pub fn with_image_encoding(mut self, encoding: PdfImageEncoding) -> Self {
        self.image_encoding = encoding;
        self
    }

    /// Encodes one or more [`PdfPageSpec`] pages into a complete PDF 1.4 byte buffer with valid
    /// header, object table, searchable ASCII/CJK text streams, vector graphics operators,
    /// `ExtGState` transparency, PDF Shading gradients, `xref`, and `%%EOF`.
    pub fn render_document(&self, pages: &[PdfPageSpec<'_>]) -> Result<PdfDocumentBytes, String> {
        self.render_inner(pages, None)
    }

    /// Encodes one or more [`PdfPageSpec`] pages while embedding `/XObject /Image` (plus `/SMask`
    /// alpha channel) resolved via `images`.
    pub fn render_document_with_images(
        &self,
        pages: &[PdfPageSpec<'_>],
        images: &dyn PdfImageProvider,
    ) -> Result<PdfDocumentBytes, String> {
        self.render_inner(pages, Some(images))
    }

    fn render_inner(
        &self,
        pages: &[PdfPageSpec<'_>],
        images: Option<&dyn PdfImageProvider>,
    ) -> Result<PdfDocumentBytes, String> {
        if pages.is_empty() {
            return Err("cannot render a PDF document with zero pages".to_string());
        }

        let encoded_pages: Vec<ops::EncodedPage> = pages
            .iter()
            .map(|page| ops::encode_page(page, images))
            .collect();
        let any_cjk = encoded_pages.iter().any(|p| p.resources.used_cjk);

        let mut table = PdfObjectTable::new();
        let catalog_id = table.reserve();
        let pages_id = table.reserve();
        let f1_id = table.push(
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
                .to_vec(),
        );
        let f2_id = table.push(
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>"
                .to_vec(),
        );
        let info_id = table.push(self.build_info_dict());

        let f3_id = if any_cjk {
            let desc_id = table.push(font::cjk_font_descriptor_dict());
            let cid_id = table.push(font::cid_font_dict(desc_id));
            Some(table.push(font::type0_font_dict(cid_id)))
        } else {
            None
        };

        // Deduplicate ExtGState objects across all pages.
        let mut gs_obj_ids: BTreeMap<(u16, u16), usize> = BTreeMap::new();
        for ep in &encoded_pages {
            for &key in &ep.resources.ext_gstates {
                gs_obj_ids.entry(key).or_insert_with(|| {
                    let ca = f32::from(key.0) / 1000.0;
                    let ca_stroke = f32::from(key.1) / 1000.0;
                    table.push(
                        format!("<< /Type /ExtGState /ca {ca:.3} /CA {ca_stroke:.3} >>")
                            .into_bytes(),
                    )
                });
            }
        }

        // Deduplicate XObject Image + optional SMask objects across all pages by ImageId.
        let mut image_obj_ids: BTreeMap<u64, usize> = BTreeMap::new();
        if let Some(provider) = images {
            for ep in &encoded_pages {
                for &(img_id, _) in &ep.resources.image_refs {
                    if image_obj_ids.contains_key(&img_id.0) {
                        continue;
                    }
                    if let Some(data) = provider.resolve_image(img_id)
                        && data.is_valid()
                    {
                        let smask_id = data.has_alpha().then(|| table.reserve());
                        let (img_body, smask_body) =
                            image::build_image_objects(&data, self.image_encoding, smask_id);
                        if let (Some(sid), Some(body)) = (smask_id, smask_body) {
                            table.set(sid, body);
                        }
                        let obj_id = table.push(img_body);
                        image_obj_ids.insert(img_id.0, obj_id);
                    }
                }
            }
        }

        let mut page_obj_ids = Vec::with_capacity(pages.len());
        for (page, ep) in pages.iter().zip(encoded_pages.iter()) {
            let shading_ids: Vec<usize> = ep
                .resources
                .shadings
                .iter()
                .map(|body| table.push(body.clone()))
                .collect();

            let stream_bytes = ep.stream.as_bytes();
            let mut content_obj = Vec::with_capacity(stream_bytes.len() + 64);
            let header = format!("<< /Length {} >>\nstream\n", stream_bytes.len());
            content_obj.extend_from_slice(header.as_bytes());
            content_obj.extend_from_slice(stream_bytes);
            content_obj.extend_from_slice(b"\nendstream");
            let content_id = table.push(content_obj);

            let resources = build_page_resources(
                f1_id,
                f2_id,
                f3_id,
                &ep.resources,
                &gs_obj_ids,
                &shading_ids,
                &image_obj_ids,
            );
            let page_dict = format!(
                "<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources {resources} /Contents {content_id} 0 R >>",
                page.width_pt, page.height_pt
            );
            page_obj_ids.push(table.push(page_dict.into_bytes()));
        }

        table.set(
            catalog_id,
            format!("<< /Type /Catalog /Pages {pages_id} 0 R >>").into_bytes(),
        );
        let kids = page_obj_ids
            .iter()
            .map(|id| format!("{id} 0 R"))
            .collect::<Vec<_>>()
            .join(" ");
        table.set(
            pages_id,
            format!("<< /Type /Pages /Kids [ {kids} ] /Count {} >>", pages.len()).into_bytes(),
        );

        let bytes = table.serialize(catalog_id, info_id);
        Ok(PdfDocumentBytes {
            bytes,
            page_count: pages.len(),
        })
    }

    fn build_info_dict(&self) -> Vec<u8> {
        let title = self.meta.title.as_deref().unwrap_or("Ironside Document");
        let creator = self
            .meta
            .creator
            .as_deref()
            .unwrap_or("Ironside RenderScene Vector PDF");
        let mut info = format!(
            "<< /Title {} /Creator {}",
            font::encode_pdf_info_string(title),
            font::encode_pdf_info_string(creator)
        );
        if let Some(author) = &self.meta.author {
            let _ = write!(info, " /Author {}", font::encode_pdf_info_string(author));
        }
        info.push_str(" >>");
        info.into_bytes()
    }
}

fn build_page_resources(
    f1_id: usize,
    f2_id: usize,
    f3_id: Option<usize>,
    res: &ops::PageResources,
    gs_obj_ids: &BTreeMap<(u16, u16), usize>,
    shading_ids: &[usize],
    image_obj_ids: &BTreeMap<u64, usize>,
) -> String {
    let mut out = format!("<< /Font << /F1 {f1_id} 0 R /F2 {f2_id} 0 R");
    if let Some(f3) = f3_id
        && res.used_cjk
    {
        let _ = write!(out, " /F3 {f3} 0 R");
    }
    out.push_str(" >>");

    if !res.ext_gstates.is_empty() {
        out.push_str(" /ExtGState <<");
        for (idx, key) in res.ext_gstates.iter().enumerate() {
            if let Some(&obj_id) = gs_obj_ids.get(key) {
                let _ = write!(out, " /GS{} {obj_id} 0 R", idx + 1);
            }
        }
        out.push_str(" >>");
    }

    if !shading_ids.is_empty() {
        out.push_str(" /Shading <<");
        for (idx, &obj_id) in shading_ids.iter().enumerate() {
            let _ = write!(out, " /Sh{} {obj_id} 0 R", idx + 1);
        }
        out.push_str(" >>");
    }

    if !res.image_refs.is_empty() {
        out.push_str(" /XObject <<");
        for (img_id, name) in &res.image_refs {
            if let Some(&obj_id) = image_obj_ids.get(&img_id.0) {
                let _ = write!(out, " {name} {obj_id} 0 R");
            }
        }
        out.push_str(" >>");
    }

    out.push_str(" >>");
    out
}

struct PdfObjectTable {
    objects: Vec<Vec<u8>>,
}

impl PdfObjectTable {
    fn new() -> Self {
        Self {
            objects: Vec::with_capacity(16),
        }
    }

    fn reserve(&mut self) -> usize {
        self.objects.push(Vec::new());
        self.objects.len()
    }

    fn push(&mut self, body: Vec<u8>) -> usize {
        self.objects.push(body);
        self.objects.len()
    }

    fn set(&mut self, obj_id: usize, body: Vec<u8>) {
        self.objects[obj_id - 1] = body;
    }

    fn serialize(&self, catalog_id: usize, info_id: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(4096);
        out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

        let mut offsets = Vec::with_capacity(self.objects.len() + 1);
        offsets.push(0usize);
        for (idx, body) in self.objects.iter().enumerate() {
            let obj_num = idx + 1;
            offsets.push(out.len());
            let _ = writeln!(ByteWriter(&mut out), "{obj_num} 0 obj");
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }

        let xref_offset = out.len();
        let total = self.objects.len() + 1;
        let _ = write!(
            ByteWriter(&mut out),
            "xref\n0 {total}\n0000000000 65535 f \n"
        );
        for &off in &offsets[1..] {
            let _ = writeln!(ByteWriter(&mut out), "{off:010} 00000 n ");
        }
        let _ = write!(
            ByteWriter(&mut out),
            "trailer\n<< /Size {total} /Root {catalog_id} 0 R /Info {info_id} 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
        );
        out
    }
}

struct ByteWriter<'a>(&'a mut Vec<u8>);

impl std::fmt::Write for ByteWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}
