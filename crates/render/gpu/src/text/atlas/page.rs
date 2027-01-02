//! GPU glyph atlas page backing storage with frame-coalesced dirty-band texture uploads.

pub(super) struct GpuAtlasPage {
    pub(super) texture: wgpu::Texture,
    pub(super) bind_group: wgpu::BindGroup,
    size: u32,
    bpp: usize,
    cpu_pixels: Vec<u8>,
    /// Inclusive-exclusive dirty row range `(y0, y1)` staged for the next single-call upload.
    dirty_rows: Option<(u32, u32)>,
}

impl GpuAtlasPage {
    pub(super) fn create(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        format: wgpu::TextureFormat,
        size: u32,
        bpp: usize,
        label: &str,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        Self {
            texture,
            bind_group,
            size,
            bpp,
            cpu_pixels: vec![0u8; (size as usize) * (size as usize) * bpp],
            dirty_rows: None,
        }
    }

    /// Clears the CPU backing store when a recycled page's packer resets.
    pub(super) fn clear_backing(&mut self) {
        self.cpu_pixels.fill(0);
        self.dirty_rows = None;
    }

    /// Stages a `width x height` bitmap into `(x, y)` with a 1px zeroed perimeter border
    /// directly inside the CPU page buffer without issuing a per-glyph GPU syscall.
    pub(super) fn stage_glyph(&mut self, x: u32, y: u32, width: u32, height: u32, src: &[u8]) {
        let page_stride = (self.size as usize) * self.bpp;
        let padded_w_bytes = ((width as usize) + 2) * self.bpp;
        let padded_h = (height as usize) + 2;
        let row_bytes = (width as usize) * self.bpp;
        let x_off = (x as usize) * self.bpp;

        for dy in 0..padded_h {
            let dst_row = ((y as usize) + dy) * page_stride + x_off;
            self.cpu_pixels[dst_row..dst_row + padded_w_bytes].fill(0);
        }
        for row in 0..(height as usize) {
            let src_start = row * row_bytes;
            let src_end = src_start + row_bytes;
            if src_end > src.len() {
                break;
            }
            let dst_start = ((y as usize) + row + 1) * page_stride + x_off + self.bpp;
            self.cpu_pixels[dst_start..dst_start + row_bytes]
                .copy_from_slice(&src[src_start..src_end]);
        }

        let y0 = y;
        let y1 = (y + height + 2).min(self.size);
        self.dirty_rows = Some(match self.dirty_rows {
            Some((cur0, cur1)) => (cur0.min(y0), cur1.max(y1)),
            None => (y0, y1),
        });
    }

    /// Flushes all staged glyphs on this page in a single `queue.write_texture` call.
    pub(super) fn flush_dirty(&mut self, queue: &wgpu::Queue) {
        let Some((y0, y1)) = self.dirty_rows.take() else {
            return;
        };
        if y1 <= y0 {
            return;
        }
        let rows = y1 - y0;
        let row_stride = self.size * (self.bpp as u32);
        let start = (y0 as usize) * (row_stride as usize);
        let end = (y1 as usize) * (row_stride as usize);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: y0, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &self.cpu_pixels[start..end],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row_stride),
                rows_per_image: Some(rows),
            },
            wgpu::Extent3d {
                width: self.size,
                height: rows,
                depth_or_array_layers: 1,
            },
        );
    }
}
