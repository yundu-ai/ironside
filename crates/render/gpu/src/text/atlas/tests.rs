//! Unit tests for Skyline bin packing, 1px zero-border hygiene, physically separated
//! `R8Unorm` / `Rgba8Unorm(Srgb)` dual-channel LRU atlas pools, zero-artifact GPU page recycling,
//! and `< 2.0x` vs `>= 2.0x` subpixel bin caching.

use super::packer::{PagedPool, SkylinePacker, pack_with_zero_border};

#[cfg(not(target_arch = "wasm32"))]
fn create_test_device() -> (wgpu::Device, wgpu::Queue) {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::default(),
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .or_else(|_| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: true,
        }))
    })
    .expect("headless wgpu adapter");
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("atlas-unit-test"),
        required_features: wgpu::Features::empty(),
        required_limits:
            wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
        memory_hints: wgpu::MemoryHints::default(),
        trace: wgpu::Trace::Off,
    }))
    .expect("wgpu device")
}

#[cfg(not(target_arch = "wasm32"))]
fn dummy_key(glyph_id: u16, font_size: f32) -> cosmic_text::CacheKey {
    use cosmic_text::{CacheKey, CacheKeyFlags, SubpixelBin, Weight, fontdb};
    CacheKey {
        font_id: fontdb::ID::dummy(),
        glyph_id,
        font_size_bits: font_size.to_bits(),
        x_bin: SubpixelBin::Zero,
        y_bin: SubpixelBin::Zero,
        font_weight: Weight::NORMAL,
        flags: CacheKeyFlags::empty(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn create_shader_and_clip(
    device: &wgpu::Device,
) -> (wgpu::ShaderModule, wgpu::BindGroupLayout, wgpu::BindGroup) {
    use wgpu::util::DeviceExt;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("atlas-test-shader"),
        source: wgpu::ShaderSource::Wgsl(crate::shader::MAIN_WGSL_SOURCE.into()),
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test-clip-bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(240),
            },
            count: None,
        }],
    });
    let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("test-clip-uniform"),
        contents: &[0u8; 256],
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("test-clip-bg"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buf,
                offset: 0,
                size: wgpu::BufferSize::new(240),
            }),
        }],
    });
    (shader, bgl, bg)
}

#[test]
fn skyline_packer_reserves_1px_border_and_rejects_oversized_glyphs() {
    let mut packer = SkylinePacker::new(32);
    assert_eq!(packer.allocate(14, 14), Some((0, 0)));
    assert_eq!(packer.allocate(14, 14), Some((16, 0)));
    assert_eq!(packer.allocate(14, 14), Some((0, 16)));
    assert_eq!(packer.allocate(14, 14), Some((16, 16)));
    assert_eq!(packer.allocate(1, 1), None);
    assert_eq!(packer.allocate(31, 1), None);

    packer.reset();
    assert_eq!(packer.allocate(30, 30), Some((0, 0)));
}

#[test]
fn zero_border_packer_isolates_r8_and_rgba8_perimeters() {
    let r8 = pack_with_zero_border(2, 2, 1, &[10, 20, 30, 40]);
    assert_eq!(r8, [0, 0, 0, 0, 0, 10, 20, 0, 0, 30, 40, 0, 0, 0, 0, 0]);

    let rgba = pack_with_zero_border(1, 1, 4, &[11, 22, 33, 255]);
    assert_eq!(rgba.len(), 3 * 3 * 4);
    for y in 0..3 {
        for x in 0..3 {
            let off = (y * 3 + x) * 4;
            let expected = if x == 1 && y == 1 {
                [11, 22, 33, 255]
            } else {
                [0, 0, 0, 0]
            };
            assert_eq!(&rgba[off..off + 4], &expected);
        }
    }
}

#[test]
fn paged_pool_evicts_lru_page_and_reclaims_same_frame_overflow() {
    let mut next_id = 0usize;
    let mut pool = PagedPool::new(32, 2);
    let mut alloc = |frame: u64| {
        pool.allocate_slot(30, 30, frame, || {
            let id = next_id;
            next_id += 1;
            id
        })
        .unwrap()
    };

    // Frame 1: fill page 0 and page 1, then overflow into temporary page 2 within same frame.
    let (a, b, c) = (alloc(1), alloc(1), alloc(1));
    assert_eq!((a.page_index, b.page_index, c.page_index), (0, 1, 2));
    assert_eq!((pool.page_count(), pool.evictions()), (3, 0));

    // Touch page 0 and page 2 on frame 2 so page 1 is strictly the LRU victim.
    pool.touch(0, 2);
    pool.touch(2, 2);
    let events = pool.reclaim_overflow();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].evicted_page, 1);
    assert_eq!(events[0].remapped, Some((2, 1)));
    assert_eq!((pool.page_count(), pool.evictions()), (2, 1));
    assert_eq!((pool.get(0), pool.get(1)), (Some(&0), Some(&2)));

    // Frame 3: touch page 1 so page 0 becomes the LRU victim on next allocation.
    pool.touch(1, 3);
    let d = pool.allocate_slot(30, 30, 3, || 99).unwrap();
    assert_eq!(
        (d.page_index, d.evicted_page, pool.evictions()),
        (0, Some(0), 2)
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn gpu_dual_channel_atlas_separates_r8_and_rgba8_formats_and_evicts_independently() {
    use super::{GlyphAtlas, GlyphChannel};

    let (device, queue) = create_test_device();
    let mut atlas = GlyphAtlas::with_limits(&device, true, 32, 2);
    assert_eq!(atlas.channel_stats(), (0, 0, 0, 0));

    let color_key = dummy_key(100, 16.0);
    let color_px = [20u8, 220, 80, 255].repeat(30 * 30);
    let color_reg = atlas
        .insert_synthetic(
            &device,
            &queue,
            color_key,
            GlyphChannel::Color,
            30,
            30,
            &color_px,
        )
        .expect("upload color glyph");
    assert_eq!(color_reg.page.channel, GlyphChannel::Color);
    assert_eq!(
        atlas.page_texture_format(color_reg.page),
        Some(wgpu::TextureFormat::Rgba8UnormSrgb)
    );

    let mask_px = [200u8; 30 * 30];
    let m0 = atlas
        .insert_synthetic(
            &device,
            &queue,
            dummy_key(1, 16.0),
            GlyphChannel::Mask,
            30,
            30,
            &mask_px,
        )
        .expect("mask 0");
    assert_eq!(m0.page.channel, GlyphChannel::Mask);
    assert_eq!(
        atlas.page_texture_format(m0.page),
        Some(wgpu::TextureFormat::R8Unorm)
    );

    atlas.begin_frame();
    atlas
        .insert_synthetic(
            &device,
            &queue,
            dummy_key(2, 16.0),
            GlyphChannel::Mask,
            30,
            30,
            &mask_px,
        )
        .expect("mask 1");
    atlas.begin_frame();
    let m2 = atlas
        .insert_synthetic(
            &device,
            &queue,
            dummy_key(3, 16.0),
            GlyphChannel::Mask,
            30,
            30,
            &mask_px,
        )
        .expect("mask 2");
    assert_eq!(m2.page.index, 0);
    assert_eq!(atlas.channel_stats(), (2, 1, 2, 1));
    assert_eq!(atlas.eviction_counts(), (1, 0));
    assert!(!atlas.glyph_cache.contains_key(&dummy_key(1, 16.0)));
    assert!(atlas.glyph_cache.contains_key(&color_key));

    // Overflow the color pool independently and confirm mask glyphs stay intact.
    atlas.begin_frame();
    atlas
        .insert_synthetic(
            &device,
            &queue,
            dummy_key(101, 16.0),
            GlyphChannel::Color,
            30,
            30,
            &color_px,
        )
        .expect("color 1");
    atlas.begin_frame();
    atlas
        .insert_synthetic(
            &device,
            &queue,
            dummy_key(102, 16.0),
            GlyphChannel::Color,
            30,
            30,
            &color_px,
        )
        .expect("color 2");

    assert_eq!(atlas.eviction_counts(), (1, 1));
    assert_eq!(atlas.channel_stats(), (2, 2, 2, 2));
    assert!(!atlas.glyph_cache.contains_key(&color_key));
    assert!(atlas.glyph_cache.contains_key(&dummy_key(2, 16.0)));
    assert!(atlas.glyph_cache.contains_key(&dummy_key(3, 16.0)));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn gpu_lru_eviction_renders_recycled_page_without_stale_pixel_artifacts() {
    use wgpu::util::DeviceExt;

    use super::{GlyphAtlas, GlyphChannel};
    use crate::text::GlyphInstance;

    let (device, queue) = create_test_device();
    let target_format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let (shader, clip_bgl, clip_bg) = create_shader_and_clip(&device);

    // Constrain color pool to 1 retained 32x32 page to force immediate LRU recycling.
    let mut atlas = GlyphAtlas::with_limits(&device, true, 32, 1);
    let magenta = [255u8, 0, 255, 255].repeat(30 * 30);
    let old_reg = atlas
        .insert_synthetic(
            &device,
            &queue,
            dummy_key(1, 24.0),
            GlyphChannel::Color,
            30,
            30,
            &magenta,
        )
        .expect("upload magenta");
    assert_eq!(old_reg.page.index, 0);

    // Frame 2: evict page 0 and upload a smaller 10x10 bright green glyph.
    atlas.begin_frame();
    let green = [0u8, 255, 0, 255].repeat(10 * 10);
    let new_reg = atlas
        .insert_synthetic(
            &device,
            &queue,
            dummy_key(2, 24.0),
            GlyphChannel::Color,
            10,
            10,
            &green,
        )
        .expect("upload green after LRU eviction");
    assert_eq!((new_reg.page.index, atlas.eviction_counts()), (0, (0, 1)));
    assert!(!atlas.glyph_cache.contains_key(&dummy_key(1, 24.0)));

    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("eviction-test-layout"),
        bind_group_layouts: &[&clip_bgl, atlas.bind_group_layout()],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("eviction-test-color-pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_glyph"),
            buffers: &[GlyphInstance::layout()],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_glyph_color"),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });

    let dim = 64u32;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("eviction-test-target"),
        size: wgpu::Extent3d {
            width: dim,
            height: dim,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    // Draw magnified 20x20 quad at fractional offset to exercise bilinear edge sampling.
    let instance = GlyphInstance {
        rect: [12.5, 12.5, 20.0, 20.0],
        uv: new_reg.uv,
        color: [1.0, 0.0, 0.0, 1.0], // red foreground must NOT tint color glyph
        params: [dim as f32, dim as f32, 0.0, 0.0],
        affine: [1.0, 0.0, 0.0, 1.0],
    };
    let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("eviction-test-vbuf"),
        contents: bytemuck::bytes_of(&instance),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("eviction-test-readback"),
        size: u64::from(dim * dim * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("eviction-test-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &clip_bg, &[0]);
        pass.set_bind_group(1, atlas.bind_group_for_page(new_reg.page).unwrap(), &[]);
        pass.set_vertex_buffer(0, vbuf.slice(..));
        pass.draw(0..6, 0..1);
    }
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(dim * 4),
                rows_per_image: Some(dim),
            },
        },
        wgpu::Extent3d {
            width: dim,
            height: dim,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);

    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::Wait);
    let bytes = slice.get_mapped_range();

    let mut green_pixels = 0usize;
    let mut stale_magenta_pixels = 0usize;
    for px in bytes.chunks_exact(4) {
        if px[1] > 200 && px[0] < 10 && px[2] < 10 {
            green_pixels += 1;
        }
        if px[0] > 5 || px[2] > 5 {
            stale_magenta_pixels += 1;
        }
    }
    assert!(
        green_pixels >= 300,
        "expected solid green glyph pixels, got {green_pixels}"
    );
    assert_eq!(
        stale_magenta_pixels, 0,
        "recycled LRU page leaked stale magenta pixels"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn subpixel_bin_policy_caches_four_bins_below_2x_and_collapses_at_hidpi() {
    use ironside_core::geometry::Point;
    use ironside_core::style::{Color, TextModifiers};

    use crate::text::TextPipelineState;

    let (device, queue) = create_test_device();
    let (shader, clip_bgl, _clip_bg) = create_shader_and_clip(&device);
    let viewport = [256.0, 128.0];

    for (scale, expected_bins) in [(1.0_f32, 4), (1.5_f32, 4), (2.0_f32, 1), (3.0_f32, 1)] {
        let mut state = TextPipelineState::new(
            &device,
            &shader,
            &clip_bgl,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            1,
            None,
        );
        for q in 0..4 {
            let x = 10.0 + (q as f32 * 0.25) / scale;
            state.prepare_text_styled(
                &device,
                &queue,
                Point::new(x, 10.0),
                "H",
                Color::white(),
                18.0,
                TextModifiers::NONE,
                None,
                1.0,
                scale,
                viewport,
                None,
                crate::text::TextAffine::IDENTITY,
            );
        }
        let (_, _, mask_glyphs, _) = state.atlas_channel_stats();
        assert_eq!(
            mask_glyphs, expected_bins,
            "scale {scale}: expected {expected_bins} cached mask bins, got {mask_glyphs}"
        );
    }
}
