//! Nested rounded-rect clip stack uniform buffer pool shared across all fragment shaders.

use std::num::NonZeroU64;

use bytemuck::{Pod, Zeroable};

/// Maximum number of active rounded-corner clips intersected simultaneously in fragment shaders.
///
/// Rectangular (`radii == [0; 4]`) clips are enforced exclusively by hardware scissor rects and do
/// not consume a rounded clip slot. Seven slots plus the 16-byte header occupy 240 bytes, fitting
/// cleanly inside a single 256-byte hardware dynamic-uniform alignment stride.
pub(super) const MAX_ROUNDED_CLIPS: usize = 7;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(super) struct RoundedClip {
    /// Physical-pixel bounding rectangle `[x, y, width, height]`.
    pub(super) rect: [f32; 4],
    /// Independent physical-pixel corner radii `[top_left, top_right, bottom_right, bottom_left]`.
    pub(super) radii: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(super) struct ClipUniform {
    /// `count[0]` stores the number of active rounded clips (`0..=MAX_ROUNDED_CLIPS`).
    pub(super) count: [u32; 4],
    pub(super) clips: [RoundedClip; MAX_ROUNDED_CLIPS],
}

impl ClipUniform {
    pub(super) fn empty() -> Self {
        Self::zeroed()
    }

    /// Returns a new clip stack intersecting `self` with an additional clip rectangle and 4-corner
    /// radii. Purely rectangular clips (`radii` all zero) inherit parent rounded clips unchanged
    /// because their edges are already enforced by hardware scissor intersection.
    pub(super) fn with_pushed(mut self, rect: [f32; 4], radii: [f32; 4]) -> Self {
        if !radii.iter().any(|&r| r > 0.0) {
            return self;
        }
        let next = RoundedClip { rect, radii };
        let active = self.count[0] as usize;
        if active < MAX_ROUNDED_CLIPS {
            self.clips[active] = next;
            self.count[0] = (active + 1) as u32;
        } else {
            // Preserve the outermost rounded clip (`clips[0]`) and retain the most recent inner clips.
            self.clips.copy_within(2..MAX_ROUNDED_CLIPS, 1);
            self.clips[MAX_ROUNDED_CLIPS - 1] = next;
        }
        self
    }
}

pub(super) struct ClipUniformPool {
    bind_group_layout: wgpu::BindGroupLayout,
    stride: u32,
    capacity: usize,
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    frame_slots: Vec<ClipUniform>,
    uploaded_count: usize,
    staging: Vec<u8>,
}

impl ClipUniformPool {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let min_binding_size = NonZeroU64::new(std::mem::size_of::<ClipUniform>() as u64)
            .expect("ClipUniform is non-zero sized");
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ironside-clip-uniform-bgl"),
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
        let raw_size = std::mem::size_of::<ClipUniform>() as u32;
        let stride = raw_size.div_ceil(align) * align;
        let capacity = 16usize;
        let (buffer, bind_group) =
            create_clip_buffer_and_bg(device, &bind_group_layout, capacity, stride);

        Self {
            bind_group_layout,
            stride,
            capacity,
            buffer,
            bind_group,
            frame_slots: vec![ClipUniform::empty()],
            uploaded_count: 0,
            staging: Vec::new(),
        }
    }

    pub(super) fn bind_group_layout(&self) -> &wgpu::BindGroupLayout {
        &self.bind_group_layout
    }

    pub(super) fn begin_frame(&mut self) {
        self.frame_slots.clear();
        self.frame_slots.push(ClipUniform::empty());
        self.uploaded_count = 0;
    }

    pub(super) fn intern(&mut self, uniform: ClipUniform) -> u32 {
        if uniform.count[0] == 0 {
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

    pub(super) fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let needed = self.frame_slots.len();
        if needed <= self.uploaded_count {
            return;
        }
        let stride = self.stride as usize;
        let raw_size = std::mem::size_of::<ClipUniform>();
        if needed > self.capacity {
            self.capacity = needed.next_power_of_two().max(16);
            let (buffer, bind_group) = create_clip_buffer_and_bg(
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

    pub(super) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    pub(super) fn dynamic_offset(&self, slot: u32) -> u32 {
        slot * self.stride
    }
}

fn create_clip_buffer_and_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    capacity: usize,
    stride: u32,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ironside-clip-uniform-buffer"),
        size: (capacity as u64) * u64::from(stride),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let binding_size = NonZeroU64::new(std::mem::size_of::<ClipUniform>() as u64)
        .expect("ClipUniform is non-zero sized");
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ironside-clip-uniform-bg"),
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
    fn clip_uniform_layout_matches_wgsl_alignment_and_256b_stride() {
        assert_eq!(std::mem::size_of::<RoundedClip>(), 32);
        assert_eq!(
            std::mem::size_of::<ClipUniform>(),
            16 + MAX_ROUNDED_CLIPS * 32
        );
        assert!(std::mem::size_of::<ClipUniform>() <= 256);
    }

    #[test]
    fn clip_uniform_stacks_nested_rounded_clips_and_inherits_on_rectangular_push() {
        let outer =
            ClipUniform::empty().with_pushed([0.0, 0.0, 100.0, 100.0], [16.0, 0.0, 8.0, 0.0]);
        assert_eq!(outer.count[0], 1);
        assert_eq!(outer.clips[0].radii, [16.0, 0.0, 8.0, 0.0]);

        // Rectangular child inherits parent rounded clip without consuming a slot.
        let rect_child = outer.with_pushed([10.0, 10.0, 80.0, 80.0], [0.0; 4]);
        assert_eq!(rect_child, outer);

        let inner = rect_child.with_pushed([10.0, 10.0, 80.0, 80.0], [0.0, 12.0, 0.0, 20.0]);
        assert_eq!(inner.count[0], 2);
        assert_eq!(inner.clips[0].radii, [16.0, 0.0, 8.0, 0.0]);
        assert_eq!(inner.clips[1].radii, [0.0, 12.0, 0.0, 20.0]);
    }

    #[test]
    fn clip_uniform_overflow_retains_outermost_and_latest_inner_clips() {
        let mut stack = ClipUniform::empty();
        for i in 0..(MAX_ROUNDED_CLIPS + 2) {
            let r = (i + 1) as f32;
            stack = stack.with_pushed([r, r, 100.0, 100.0], [r; 4]);
        }
        assert_eq!(stack.count[0] as usize, MAX_ROUNDED_CLIPS);
        assert_eq!(stack.clips[0].radii, [1.0; 4]);
        assert_eq!(
            stack.clips[MAX_ROUNDED_CLIPS - 1].radii,
            [(MAX_ROUNDED_CLIPS + 2) as f32; 4]
        );
    }
}
