use serde::{Deserialize, Serialize};

/// RGBA color with 8-bit channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn black() -> Self {
        Self::rgb(0, 0, 0)
    }

    pub const fn white() -> Self {
        Self::rgb(255, 255, 255)
    }

    /// Fully transparent black (`rgba(0, 0, 0, 0)`).
    pub const fn transparent() -> Self {
        Self::rgba(0, 0, 0, 0)
    }

    /// Porter-Duff source-over alpha compositing of `self` over `backdrop`.
    pub fn blend_over(self, backdrop: Self) -> Self {
        if self.a == 255 {
            return self;
        }
        if self.a == 0 {
            return backdrop;
        }
        let sa = u32::from(self.a);
        let da = u32::from(backdrop.a);
        let inv_sa = 255 - sa;
        // out_a scaled by 255: sa * 255 + da * (255 - sa)
        let out_a_255 = sa * 255 + da * inv_sa;
        if out_a_255 == 0 {
            return Self::transparent();
        }
        let blend_ch = |sc: u8, dc: u8| -> u8 {
            let num = u32::from(sc) * sa * 255 + u32::from(dc) * da * inv_sa;
            ((num + out_a_255 / 2) / out_a_255).min(255) as u8
        };
        let out_a = ((out_a_255 + 127) / 255).min(255) as u8;
        Self {
            r: blend_ch(self.r, backdrop.r),
            g: blend_ch(self.g, backdrop.g),
            b: blend_ch(self.b, backdrop.b),
            a: out_a,
        }
    }
}
