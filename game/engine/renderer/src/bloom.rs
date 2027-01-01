use crate::graph::Pass;
use wasm_bindgen::prelude::*;
use wgpu::*;

#[wasm_bindgen]
pub struct Bloom {
    pub(crate) plan: Vec<Pass>,
    pub(crate) view: TextureView,
    pub(crate) device: Device,
    texture: Texture,
    pipeline: RenderPipeline,
    group: BindGroup,
}

impl Bloom {
    pub fn prepare(
        device: &Device,
        config: &SurfaceConfiguration,
        plan: Vec<Pass>,
        strength: f64,
    ) -> js_sys::Promise {
        let memory = device.push_error_scope(ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(ErrorFilter::Internal);
        let validation = device.push_error_scope(ErrorFilter::Validation);
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("bloom input"),
            size: Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: config.format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let shader = device.create_shader_module(include_wgsl!("bloom.wgsl"));
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("bloom"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                targets: &[Some(config.format.into())],
                compilation_options: PipelineCompilationOptions {
                    constants: &[("strength", strength)],
                    ..Default::default()
                },
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("bloom"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&view),
            }],
        });
        let candidate = Self {
            device: device.clone(),
            texture,
            view,
            pipeline,
            group,
            plan,
        };
        let checks = [validation.pop(), internal.pop(), memory.pop()];
        wasm_bindgen_futures::future_to_promise(async move {
            for check in checks {
                if let Some(error) = check.await {
                    return Err(format!("cv:bloom:{error}").into());
                }
            }
            Ok(candidate.into())
        })
    }

    pub fn fits(&self, width: u32, height: u32) -> bool {
        self.texture.width() == width && self.texture.height() == height
    }

    pub fn draw(&self, encoder: &mut CommandEncoder, display: &TextureView) {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("bloom"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: display,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl Drop for Bloom {
    fn drop(&mut self) {
        self.texture.destroy();
    }
}
