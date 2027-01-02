use std::path::PathBuf;

/// Result of reading text from a [`Clipboard`] implementation.
///
/// Async clipboard hosts return [`Self::Deferred`] and deliver pasted text shortly afterward
/// via `ImeEventKind::Commit` (ADR-0016 §3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardText {
    Ready(Option<String>),
    Deferred,
}

/// RGBA8 image payload exchanged via a [`Clipboard`] implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl ClipboardImage {
    /// Creates a validated RGBA8 image buffer (`rgba.len() == width * height * 4`).
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if width == 0 || height == 0 || rgba.len() != expected {
            return None;
        }
        Some(Self {
            width,
            height,
            rgba,
        })
    }
}

/// Platform-agnostic multimodal clipboard seam injected by hosts or tests into the runtime.
pub trait Clipboard {
    fn read_text(&self) -> ClipboardText;
    fn write_text(&self, text: &str);

    fn read_image(&self) -> Option<ClipboardImage> {
        None
    }

    fn write_image(&self, _image: &ClipboardImage) {}

    fn read_html(&self) -> Option<String> {
        None
    }

    fn write_html(&self, _html: &str, _alt_text: Option<&str>) {}

    fn read_file_list(&self) -> Option<Vec<PathBuf>> {
        None
    }

    fn write_file_list(&self, _paths: &[PathBuf]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TextOnlyClipboard(Option<String>);

    impl Clipboard for TextOnlyClipboard {
        fn read_text(&self) -> ClipboardText {
            ClipboardText::Ready(self.0.clone())
        }
        fn write_text(&self, _text: &str) {}
    }

    #[test]
    fn clipboard_image_validates_dimensions_and_defaults_keep_backwards_compatibility() {
        assert!(ClipboardImage::new(0, 2, vec![]).is_none());
        assert!(ClipboardImage::new(2, 2, vec![0; 12]).is_none());
        let img = ClipboardImage::new(2, 2, vec![255; 16]).expect("valid 2x2 RGBA8");
        assert_eq!((img.width, img.height, img.rgba.len()), (2, 2, 16));

        let cb = TextOnlyClipboard(Some("ok".into()));
        assert_eq!(cb.read_text(), ClipboardText::Ready(Some("ok".into())));
        assert_eq!(cb.read_image(), None);
        assert_eq!(cb.read_html(), None);
        assert_eq!(cb.read_file_list(), None);
    }
}
