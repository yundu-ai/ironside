//! GPU-native vector path gradient fill descriptors (`Linear` / `Radial`, 2..=8 stops)
//! and dynamic uniform buffer pool (`@group(1) @binding(0)` for `vs_vector` / `fs_vector`).

use std::num::NonZeroU64;

use bytemuck::{Pod, Zeroable};
use ironside_core::geometry::{Point, Transform};
use ironside_core::style::Color;

use super::super::color::color_to_f32_with_opacity;

/// Maximum number of color stops supported by a single GPU-native vector gradient uniform.
pub const MAX_VECTOR_GRADIENT_STOPS: usize = 8;

const GRADIENT_MODE_SOLID: u32 = 0;
const GRADIENT_MODE_LINEAR: u32 = 1;
const GRADIENT_MODE_RADIAL: u32 = 2;

/// Single normalized color stop inside a [`VectorGradient`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    /// Normalized stop position in `[0.0, 1.0]`.
    pub offset: f32,
    /// Stop color in sRGB (decoded to linear light on sRGB render targets).
    pub color: Color,
}

impl GradientStop {
    /// Creates a new color stop at normalized position `offset`.
    pub const fn new(offset: f32, color: Color) -> Self {
        Self { offset, color }
    }
}

/// Spread mode controlling gradient sampling outside `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GradientSpread {
    /// Clamp to the first/last stop color outside `[0.0, 1.0]`.
    #[default]
    Clamp,
    /// Repeat the `[0.0, 1.0]` gradient periodically.
    Repeat,
    /// Mirror (ping-pong) the gradient outside `[0.0, 1.0]`.
    Reflect,
}

impl GradientSpread {
    const fn to_u32(self) -> u32 {
        match self {
            Self::Clamp => 0,
            Self::Repeat => 1,
            Self::Reflect => 2,
        }
    }
}

/// GPU-native gradient fill for tessellated vector paths (`Linear` or `Radial`, 2..=8 stops).
#[derive(Debug, Clone, PartialEq)]
pub enum VectorGradient {
    /// Linear gradient between `start` and `end` in logical scene coordinates.
    Linear {
        start: Point<f32>,
        end: Point<f32>,
        stops: Vec<GradientStop>,
        spread: GradientSpread,
    },
    /// Radial gradient centered at `center` with `radius` in logical scene coordinates.
    Radial {
        center: Point<f32>,
        radius: f32,
        stops: Vec<GradientStop>,
        spread: GradientSpread,
    },
}

impl VectorGradient {
    /// Creates a 2-stop linear gradient from `start` to `end`.
    pub fn linear(
        start: Point<f32>,
        end: Point<f32>,
        start_color: Color,
        end_color: Color,
    ) -> Self {
        Self::Linear {
            start,
            end,
            stops: vec![
                GradientStop::new(0.0, start_color),
                GradientStop::new(1.0, end_color),
            ],
            spread: GradientSpread::Clamp,
        }
    }

    /// Creates a multi-stop linear gradient from `start` to `end`.
    pub fn linear_stops(start: Point<f32>, end: Point<f32>, stops: Vec<GradientStop>) -> Self {
        Self::Linear {
            start,
            end,
            stops,
            spread: GradientSpread::Clamp,
        }
    }

    /// Creates a 2-stop radial gradient centered at `center` with `radius`.
    pub fn radial(center: Point<f32>, radius: f32, inner: Color, outer: Color) -> Self {
        Self::Radial {
            center,
            radius,
            stops: vec![GradientStop::new(0.0, inner), GradientStop::new(1.0, outer)],
            spread: GradientSpread::Clamp,
        }
    }

    /// Creates a multi-stop radial gradient centered at `center` with `radius`.
    pub fn radial_stops(center: Point<f32>, radius: f32, stops: Vec<GradientStop>) -> Self {
        Self::Radial {
            center,
            radius,
            stops,
            spread: GradientSpread::Clamp,
        }
    }

    /// Returns a copy of this gradient with the given [`GradientSpread`] mode.
    pub fn with_spread(mut self, spread: GradientSpread) -> Self {
        match &mut self {
            Self::Linear { spread: s, .. } | Self::Radial { spread: s, .. } => *s = spread,
        }
        self
    }

    /// Resolves the gradient override for `call_idx`, if any (last match wins).
    #[inline]
    pub(crate) fn for_call(overrides: &[(usize, Self)], call_idx: usize) -> Option<&Self> {
        if overrides.is_empty() {
            return None;
        }
        overrides
            .iter()
            .rev()
            .find_map(|(idx, grad)| (*idx == call_idx).then_some(grad))
    }

    /// Encodes this gradient into a GPU-ready [`VectorGradientUniform`] in physical pixel space.
    pub(crate) fn to_uniform(
        &self,
        transform: Option<Transform>,
        opacity: f32,
        is_srgb: bool,
        scale: f32,
    ) -> Option<VectorGradientUniform> {
        let (mode, geom, raw_stops, spread) = match self {
            Self::Linear {
                start,
                end,
                stops,
                spread,
            } => {
                let p0 = map_point(*start, transform, scale);
                let p1 = map_point(*end, transform, scale);
                if !p0[0].is_finite()
                    || !p0[1].is_finite()
                    || !p1[0].is_finite()
                    || !p1[1].is_finite()
                {
                    return None;
                }
                (
                    GRADIENT_MODE_LINEAR,
                    [p0[0], p0[1], p1[0], p1[1]],
                    stops,
                    *spread,
                )
            }
            Self::Radial {
                center,
                radius,
                stops,
                spread,
            } => {
                let c = map_point(*center, transform, scale);
                let eff_scale = transform_scale(transform) * scale;
                let r = (*radius * eff_scale).max(1e-4);
                if !c[0].is_finite() || !c[1].is_finite() || !r.is_finite() {
                    return None;
                }
                (GRADIENT_MODE_RADIAL, [c[0], c[1], r, 0.0], stops, *spread)
            }
        };

        let mut normalized: Vec<GradientStop> = raw_stops
            .iter()
            .copied()
            .filter(|s| s.offset.is_finite())
            .map(|s| GradientStop::new(s.offset.clamp(0.0, 1.0), s.color))
            .collect();
        if normalized.is_empty() {
            return None;
        }
        normalized.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        if normalized.len() == 1 {
            let only = normalized[0];
            normalized.push(GradientStop::new(1.0, only.color));
        }
        if normalized.len() > MAX_VECTOR_GRADIENT_STOPS {
            // Preserve endpoints and sample evenly across intermediate stops.
            let last_idx = normalized.len() - 1;
            let mut reduced = Vec::with_capacity(MAX_VECTOR_GRADIENT_STOPS);
            for i in 0..MAX_VECTOR_GRADIENT_STOPS {
                let idx = (i * last_idx) / (MAX_VECTOR_GRADIENT_STOPS - 1);
                reduced.push(normalized[idx]);
            }
            normalized = reduced;
        }

        let mut stop_colors = [[0.0f32; 4]; MAX_VECTOR_GRADIENT_STOPS];
        let mut stop_offsets = [[1.0f32; 4]; 2];
        for (i, stop) in normalized.iter().enumerate() {
            stop_colors[i] = color_to_f32_with_opacity(stop.color, opacity, is_srgb);
            stop_offsets[i >> 2][i & 3] = stop.offset;
        }

        Some(VectorGradientUniform {
            header: [mode, normalized.len() as u32, spread.to_u32(), 0],
            geom,
            stop_colors,
            stop_offsets,
        })
    }
}

fn map_point(p: Point<f32>, transform: Option<Transform>, scale: f32) -> [f32; 2] {
    let pt = match transform {
        Some(t) => t.transform_point(p),
        None => p,
    };
    [pt.x * scale, pt.y * scale]
}

fn transform_scale(transform: Option<Transform>) -> f32 {
    let Some(t) = transform else {
        return 1.0;
    };
    let sx = (t.a * t.a + t.b * t.b).sqrt();
    let sy = (t.c * t.c + t.d * t.d).sqrt();
    sx.max(sy).max(1e-3)
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct VectorGradientUniform {
    pub(crate) header: [u32; 4],
    pub(crate) geom: [f32; 4],
    pub(crate) stop_colors: [[f32; 4]; MAX_VECTOR_GRADIENT_STOPS],
    pub(crate) stop_offsets: [[f32; 4]; 2],
}

impl VectorGradientUniform {
    pub(crate) fn solid() -> Self {
        let mut u = Self::zeroed();
        u.header[0] = GRADIENT_MODE_SOLID;
        u
    }
}

/// Dynamic uniform buffer pool storing per-frame vector gradient descriptors (slot 0 = solid).
pub(crate) struct VectorGradientPool {
    bind_group_layout: wgpu::BindGroupLayout,
    stride: u32,
    capacity: usize,
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    frame_slots: Vec<VectorGradientUniform>,
    uploaded_count: usize,
    staging: Vec<u8>,
}

impl VectorGradientPool {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let min_binding_size = NonZeroU64::new(std::mem::size_of::<VectorGradientUniform>() as u64)
            .expect("VectorGradientUniform is non-zero sized");
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ironside-vector-gradient-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: Some(min_binding_size),
                },
                count: None,
            }],
        });

        let align = device.limits().min_uniform_buffer_offset_alignment.max(1);
        let raw_size = std::mem::size_of::<VectorGradientUniform>() as u32;
        let stride = raw_size.div_ceil(align) * align;
        let capacity = 16usize;
        let (buffer, bind_group) =
            create_grad_buffer_and_bg(device, &bind_group_layout, capacity, stride);

        Self {
            bind_group_layout,
            stride,
            capacity,
            buffer,
            bind_group,
            frame_slots: vec![VectorGradientUniform::solid()],
            uploaded_count: 0,
            staging: Vec::new(),
        }
    }

    pub(crate) fn bind_group_layout(&self) -> &wgpu::BindGroupLayout {
        &self.bind_group_layout
    }

    pub(crate) fn begin_frame(&mut self) {
        self.frame_slots.clear();
        self.frame_slots.push(VectorGradientUniform::solid());
        self.uploaded_count = 0;
    }

    pub(crate) fn intern(&mut self, uniform: VectorGradientUniform) -> u32 {
        if uniform.header[0] == GRADIENT_MODE_SOLID {
            return 0;
        }
        let needle = bytemuck::bytes_of(&uniform);
        if let Some(pos) = self
            .frame_slots
            .iter()
            .position(|existing| bytemuck::bytes_of(existing) == needle)
        {
            return pos as u32;
        }
        let slot = self.frame_slots.len() as u32;
        self.frame_slots.push(uniform);
        slot
    }

    pub(crate) fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let needed = self.frame_slots.len();
        if needed <= self.uploaded_count {
            return;
        }
        let stride = self.stride as usize;
        let raw_size = std::mem::size_of::<VectorGradientUniform>();
        if needed > self.capacity {
            self.capacity = needed.next_power_of_two().max(16);
            let (buffer, bind_group) = create_grad_buffer_and_bg(
                device,
                &self.bind_group_layout,
                self.capacity,
                self.stride,
            );
            self.buffer = buffer;
            self.bind_group = bind_group;
            self.uploaded_count = 0;
        }

        let start = self.uploaded_count;
        let count = needed - start;
        let byte_len = count * stride;
        if self.staging.len() < byte_len {
            self.staging.resize(byte_len, 0);
        }
        for (i, slot) in self.frame_slots[start..needed].iter().enumerate() {
            let off = i * stride;
            self.staging[off..off + raw_size].copy_from_slice(bytemuck::bytes_of(slot));
        }
        queue.write_buffer(
            &self.buffer,
            (start * stride) as u64,
            &self.staging[..byte_len],
        );
        self.uploaded_count = needed;
    }

    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    pub(crate) fn dynamic_offset(&self, slot: u32) -> u32 {
        slot * self.stride
    }
}

fn create_grad_buffer_and_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    capacity: usize,
    stride: u32,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ironside-vector-gradient-buffer"),
        size: (capacity as u64) * u64::from(stride),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let binding_size = NonZeroU64::new(std::mem::size_of::<VectorGradientUniform>() as u64)
        .expect("VectorGradientUniform is non-zero sized");
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ironside-vector-gradient-bg"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: Some(binding_size),
            }),
        }],
    });
    (buffer, bind_group)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_gradient_uniform_layout_fits_256b_dynamic_stride() {
        assert_eq!(std::mem::size_of::<VectorGradientUniform>(), 192);
        assert!(std::mem::size_of::<VectorGradientUniform>() <= 256);
        assert_eq!(VectorGradientUniform::solid().header[0], 0);
    }

    #[test]
    fn vector_gradient_encodes_linear_and_radial_stops_with_sorting() {
        let lin = VectorGradient::linear_stops(
            Point::new(10.0, 20.0),
            Point::new(110.0, 20.0),
            vec![
                GradientStop::new(1.0, Color::rgb(0, 0, 255)),
                GradientStop::new(0.0, Color::rgb(255, 0, 0)),
                GradientStop::new(0.5, Color::rgb(0, 255, 0)),
            ],
        )
        .with_spread(GradientSpread::Reflect);

        let u = lin
            .to_uniform(None, 0.5, false, 2.0)
            .expect("valid linear gradient");
        assert_eq!(u.header, [1, 3, 2, 0]);
        assert_eq!(u.geom, [20.0, 40.0, 220.0, 40.0]);
        assert!((u.stop_offsets[0][0] - 0.0).abs() < 1e-6);
        assert!((u.stop_offsets[0][1] - 0.5).abs() < 1e-6);
        assert!((u.stop_offsets[0][2] - 1.0).abs() < 1e-6);
        assert!((u.stop_colors[0][0] - 1.0).abs() < 1e-6);
        assert!((u.stop_colors[0][3] - 0.5).abs() < 1e-6);

        let rad = VectorGradient::radial(
            Point::new(50.0, 50.0),
            40.0,
            Color::rgb(255, 255, 255),
            Color::rgb(0, 0, 0),
        );
        let ur = rad
            .to_uniform(Some(Transform::translate(10.0, 5.0)), 1.0, false, 1.0)
            .expect("valid radial gradient");
        assert_eq!(ur.header, [2, 2, 0, 0]);
        assert_eq!(ur.geom, [60.0, 55.0, 40.0, 0.0]);
    }
}
