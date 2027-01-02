//! Persistent frame-cursor vertex/instance buffer pool eliminating per-batch `wgpu::Buffer`
//! allocation and destruction on steady-state frames (ADR-0021 §1).

use bytemuck::Pod;

const MIN_BUFFER_BYTES: u64 = 4096;
const SLICE_ALIGN: u64 = 16;

/// Dynamically growing GPU vertex buffer reset at the start of each frame.
pub(super) struct DynamicVertexBuffer {
    label: &'static str,
    buffer: Option<wgpu::Buffer>,
    capacity: u64,
    cursor: u64,
    alloc_count: u64,
}

impl DynamicVertexBuffer {
    pub(super) fn new(label: &'static str) -> Self {
        Self {
            label,
            buffer: None,
            capacity: 0,
            cursor: 0,
            alloc_count: 0,
        }
    }

    pub(super) fn begin_frame(&mut self) {
        self.cursor = 0;
    }

    pub(super) fn alloc_count(&self) -> u64 {
        self.alloc_count
    }

    pub(super) fn buffer(&self) -> Option<&wgpu::Buffer> {
        self.buffer.as_ref()
    }

    /// Appends `items` into the persistent buffer at the current frame cursor, growing
    /// exponentially only when required. Returns `(buffer, byte_offset, byte_len)`.
    pub(super) fn write<T: Pod>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        items: &[T],
    ) -> Option<(&wgpu::Buffer, u64, u64)> {
        if items.is_empty() {
            return None;
        }
        let raw = bytemuck::cast_slice(items);
        let len = raw.len() as u64;
        let offset = align_up(self.cursor, SLICE_ALIGN);
        let required = offset + len;

        if self.buffer.is_none() || required > self.capacity {
            let new_cap = required
                .max(self.capacity.saturating_mul(2))
                .max(MIN_BUFFER_BYTES)
                .next_power_of_two();
            let buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: new_cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.buffer = Some(buf);
            self.capacity = new_cap;
            self.cursor = 0;
            self.alloc_count += 1;
            let buf_ref = self.buffer.as_ref().expect("buffer allocated");
            queue.write_buffer(buf_ref, 0, raw);
            self.cursor = len;
            return Some((buf_ref, 0, len));
        }

        let buf_ref = self.buffer.as_ref().expect("buffer exists");
        queue.write_buffer(buf_ref, offset, raw);
        self.cursor = required;
        Some((buf_ref, offset, len))
    }
}

fn align_up(value: u64, align: u64) -> u64 {
    debug_assert!(align.is_power_of_two());
    (value + align - 1) & !(align - 1)
}

/// Per-renderer pool of persistent instance buffers categorized by draw primitive.
pub(super) struct InstanceBufferPool {
    pub(super) rects: DynamicVertexBuffer,
    pub(super) glyphs: DynamicVertexBuffer,
    pub(super) images: DynamicVertexBuffer,
    pub(super) yuv_images: DynamicVertexBuffer,
    pub(super) vectors: DynamicVertexBuffer,
    pub(super) layers: DynamicVertexBuffer,
}

impl InstanceBufferPool {
    pub(super) fn new() -> Self {
        Self {
            rects: DynamicVertexBuffer::new("ironside-rect-pool"),
            glyphs: DynamicVertexBuffer::new("ironside-glyph-pool"),
            images: DynamicVertexBuffer::new("ironside-image-pool"),
            yuv_images: DynamicVertexBuffer::new("ironside-yuv-image-pool"),
            vectors: DynamicVertexBuffer::new("ironside-vector-pool"),
            layers: DynamicVertexBuffer::new("ironside-layer-pool"),
        }
    }

    pub(super) fn begin_frame(&mut self) {
        self.rects.begin_frame();
        self.glyphs.begin_frame();
        self.images.begin_frame();
        self.yuv_images.begin_frame();
        self.vectors.begin_frame();
        self.layers.begin_frame();
    }

    pub(super) fn total_alloc_count(&self) -> u64 {
        self.rects.alloc_count()
            + self.glyphs.alloc_count()
            + self.images.alloc_count()
            + self.yuv_images.alloc_count()
            + self.vectors.alloc_count()
            + self.layers.alloc_count()
    }
}
