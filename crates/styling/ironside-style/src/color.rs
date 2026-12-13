/// RGBA color with 8-bit channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    /// Creates an opaque RGB color (`a = 255`).
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Creates an RGBA color.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Opaque black (`#000000`).
    pub const fn black() -> Self {
        Self::rgb(0, 0, 0)
    }

    /// Opaque white (`#ffffff`).
    pub const fn white() -> Self {
        Self::rgb(255, 255, 255)
    }

    /// Fully transparent black (`rgba(0, 0, 0, 0)`).
    pub const fn transparent() -> Self {
        Self::rgba(0, 0, 0, 0)
    }
}
