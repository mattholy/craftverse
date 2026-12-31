//! Renderer-only side/top/bottom layers. A missing layer uses the palette color.
use craftverse_engine::texture::{Texture as Pixels, mip_chain};
use wgpu::*;

pub(super) fn bind(
    device: &Device,
    queue: &Queue,
    pipeline: &RenderPipeline,
    rgba: &[u8],
) -> BindGroup {
    let size = Extent3d {
        width: 16,
        height: 16,
        depth_or_array_layers: (rgba.len() / 1024) as u32,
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
    for (z, chunk) in rgba.as_chunks::<1024>().0.iter().enumerate() {
        let base = Pixels::new(16, 16, chunk.to_vec()).unwrap();
        for (level, pixels) in mip_chain(&base).into_iter().enumerate() {
            queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &tiles,
                    mip_level: level as u32,
                    origin: Origin3d {
                        z: z as u32,
                        ..Default::default()
                    },
                    aspect: TextureAspect::All,
                },
                &pixels.rgba,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * pixels.width),
                    rows_per_image: Some(pixels.height),
                },
                Extent3d {
                    width: pixels.width,
                    height: pixels.height,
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
        ],
    })
}
