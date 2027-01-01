//! Local character, drawn into the terrain's depth buffer. Its pose is purely visual.
use crate::play::view::Avatar;
use wgpu::{util::DeviceExt, *};

pub(super) struct Model {
    pipeline: RenderPipeline,
    group: BindGroup,
    pose: Buffer,
    faces: Buffer,
    position: Option<[f32; 3]>,
    cycle: f32,
    gesture: Option<(u8, f64)>,
    visible: bool,
}

impl Model {
    pub fn new(
        device: &Device,
        queue: &Queue,
        format: TextureFormat,
        camera: &Buffer,
        faces: &[f32],
        rgba: &[u8],
    ) -> Self {
        let shader = device.create_shader_module(include_wgsl!("avatar.wgsl"));
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("avatar"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: 48,
                    step_mode: VertexStepMode::Instance,
                    attributes: &vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let skin = device.create_texture_with_data(
            queue,
            &TextureDescriptor {
                label: Some("character skin"),
                size: Extent3d {
                    width: 64,
                    height: 64,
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
        let pose = device.create_buffer(&BufferDescriptor {
            label: Some("avatar pose"),
            size: 48,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("avatar"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: camera.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: pose.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureView(&skin.create_view(&Default::default())),
                },
            ],
        });
        let faces = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("avatar faces"),
            contents: bytemuck::cast_slice(faces),
            usage: BufferUsages::VERTEX,
        });
        Self {
            pipeline,
            group,
            pose,
            faces,
            position: None,
            cycle: 0.,
            gesture: None,
            visible: false,
        }
    }

    pub fn emote(&mut self, index: u8) {
        self.gesture = Some((index, js_sys::Date::now()));
    }
    pub fn update(&mut self, queue: &Queue, model: Option<Avatar>, yaw: f32, pitch: f32) {
        self.visible = model.is_some();
        let Some(model) = model else {
            self.position = None;
            return;
        };
        let [x, y, z] = model.feet;
        let stride = match self.position.replace(model.feet) {
            Some([u, _, v]) if x != u || z != v => {
                self.cycle = (self.cycle + (x - u).hypot(z - v) * 3.2) % std::f32::consts::TAU;
                self.cycle.sin() * 0.52
            }
            _ => 0.,
        };
        let (gesture, progress) = self.gesture.map_or((-1., 0.), |(index, start)| {
            (
                index as f32,
                ((js_sys::Date::now() - start) / 1500.).clamp(0., 1.) as f32,
            )
        });
        let (s, c) = yaw.sin_cos();
        let values = [
            x,
            y,
            z,
            model.standing / 32.,
            s,
            c,
            pitch,
            model.height / model.standing,
            stride,
            gesture,
            progress,
            model.crawling as u8 as f32,
        ];
        queue.write_buffer(&self.pose, 0, bytemuck::cast_slice(&values));
    }
    pub fn draw(&self, pass: &mut RenderPass<'_>) {
        if self.visible {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_vertex_buffer(0, self.faces.slice(..));
            pass.draw(0..6, 0..36);
        }
    }
}
