//! Renderer-only face layers. A missing layer uses the palette color.
use craftverse_engine::texture::{Texture as Pixels, mip_chain};
use wgpu::util::DeviceExt;
use wgpu::*;

pub(super) fn bind(
    device: &Device,
    queue: &Queue,
    pipeline: &RenderPipeline,
    rgba: &[u8],
    layers: &[[i32; 6]],
) -> BindGroup {
    let size = Extent3d {
        width: 64,
        height: 64,
        depth_or_array_layers: rgba.len().div_ceil(16 * 1024) as u32,
    };
    let tiles = device.create_texture(&TextureDescriptor {
        label: Some("play tiles"),
        size,
        mip_level_count: 5,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: Some(TextureViewDimension::D2Array),
    });
    // A page contains 4x4 faces. Generate each mip per face, never across
    // tile boundaries. At the last mip each face still owns a separate pixel.
    for (z, page) in rgba.chunks(16 * 1024).enumerate() {
        let chains: Vec<_> = page
            .as_chunks::<1024>()
            .0
            .iter()
            .map(|bytes| mip_chain(&Pixels::new(16, 16, bytes.to_vec()).unwrap()))
            .collect();
        for level in 0..5 {
            let side = 16 >> level;
            let width = 4 * side;
            let mut pixels = vec![0; width * width * 4];
            for (i, chain) in chains.iter().enumerate() {
                for (row, line) in chain[level].rgba.chunks_exact(side * 4).enumerate() {
                    let at = ((i / 4 * side + row) * width + i % 4 * side) * 4;
                    pixels[at..at + line.len()].copy_from_slice(line);
                }
            }
            queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &tiles,
                    mip_level: level as u32,
                    origin: Origin3d {
                        x: 0,
                        y: 0,
                        z: z as u32,
                    },
                    aspect: TextureAspect::All,
                },
                &pixels,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some((4 * width) as u32),
                    rows_per_image: Some(width as u32),
                },
                Extent3d {
                    width: width as u32,
                    height: width as u32,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
    let view = tiles.create_view(&TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..Default::default()
    });
    let sampler = device.create_sampler(&SamplerDescriptor {
        address_mode_u: AddressMode::Repeat,
        address_mode_v: AddressMode::Repeat,
        mag_filter: FilterMode::Nearest,
        min_filter: FilterMode::Nearest,
        mipmap_filter: MipmapFilterMode::Linear,
        ..Default::default()
    });
    let faces = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("play tile faces"),
        contents: bytemuck::cast_slice(layers),
        usage: BufferUsages::STORAGE,
    });
    device.create_bind_group(&BindGroupDescriptor {
        label: Some("play tiles"),
        layout: &pipeline.get_bind_group_layout(1),
        entries: &[
            BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&view),
            },
            BindGroupEntry {
                binding: 1,
                resource: BindingResource::Sampler(&sampler),
            },
            BindGroupEntry {
                binding: 2,
                resource: faces.as_entire_binding(),
            },
        ],
    })
}

pub(super) fn sky(
    device: &Device,
    queue: &Queue,
    pipeline: &RenderPipeline,
    terrain: &RenderPipeline,
    rgba: &[u8],
) -> (BindGroup, BindGroup) {
    let width = if rgba.len() == 4 { 1 } else { 32 };
    let texture = device.create_texture_with_data(
        queue,
        &TextureDescriptor {
            label: Some("celestial atlas"),
            size: Extent3d {
                width,
                height: rgba.len() as u32 / (width * 4),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        util::TextureDataOrder::LayerMajor,
        rgba,
    );
    let bind = |pipeline: &RenderPipeline, group| {
        device.create_bind_group(&BindGroupDescriptor {
            label: Some("celestial atlas"),
            layout: &pipeline.get_bind_group_layout(group),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&texture.create_view(&Default::default())),
            }],
        })
    };
    (bind(pipeline, 1), bind(terrain, 2))
}
