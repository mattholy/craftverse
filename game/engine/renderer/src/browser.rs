use crate::graph::{FRAME, Pass, Stage, schedule};
use crate::island::{Block, Island};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;
use wgpu::{util::DeviceExt, *};
const DEPTH: TextureFormat = TextureFormat::Depth24Plus;

#[wasm_bindgen]
pub struct Scene {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    pipeline: RenderPipeline,
    sky: RenderPipeline,
    plan: Vec<Pass>,
    config: SurfaceConfiguration,
    depth: Option<Texture>,
    camera: Buffer,
    bindings: BindGroup,
    blocks: Option<Buffer>,
    count: u32,
}

#[wasm_bindgen]
pub async fn open_scene(canvas: HtmlCanvasElement) -> Result<Scene, JsValue> {
    let plan = schedule(&FRAME, &["surface", "blocks", "camera"])?;
    let instance = Instance::default();
    let surface = instance
        .create_surface(SurfaceTarget::Canvas(canvas))
        .map_err(|e| format!("无法创建 WebGPU 画布：{e}"))?;
    let adapter = instance
        .request_adapter(&RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .map_err(|e| format!("没有可用的 WebGPU 适配器：{e}"))?;
    let config = surface
        .get_default_config(&adapter, 1, 1)
        .ok_or("画布没有兼容的颜色格式")?;
    let (device, queue) = adapter
        .request_device(&DeviceDescriptor::default())
        .await
        .map_err(|e| format!("无法创建设备：{e}"))?;
    let scope = device.push_error_scope(ErrorFilter::Validation);

    let pipeline = make_pipeline(&device, config.format, true);
    let sky = make_pipeline(&device, config.format, false);
    let camera = device.create_buffer(&BufferDescriptor {
        label: Some("orbit camera"),
        size: 16,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bindings = device.create_bind_group(&BindGroupDescriptor {
        label: Some("camera bindings"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[BindGroupEntry {
            binding: 0,
            resource: camera.as_entire_binding(),
        }],
    });
    if let Some(e) = scope.pop().await {
        device.destroy();
        return Err(format!("渲染管线初始化失败：{e}").into());
    }
    Ok(Scene {
        surface,
        device,
        queue,
        pipeline,
        sky,
        plan,
        config,
        depth: None,
        camera,
        bindings,
        blocks: None,
        count: 0,
    })
}

fn make_pipeline(device: &Device, format: TextureFormat, geometry: bool) -> RenderPipeline {
    let shader = device.create_shader_module(if geometry {
        include_wgsl!("scene.wgsl")
    } else {
        include_wgsl!("sky.wgsl")
    });
    let layout = [Some(VertexBufferLayout {
        array_stride: size_of::<Block>() as u64,
        step_mode: VertexStepMode::Instance,
        attributes: &vertex_attr_array![0 => Float32x4, 1 => Float32x3],
    })];
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(if geometry { "opaque" } else { "sky" }),
        layout: None,
        vertex: VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            buffers: if geometry { &layout } else { &[] },
            compilation_options: Default::default(),
        },
        fragment: Some(FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            targets: &[Some(format.into())],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: geometry.then_some(DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            depth_compare: Some(CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

#[wasm_bindgen]
impl Scene {
    pub fn on_lost(&self, notify: js_sys::Function) {
        self.device
            .set_device_lost_callback(move |reason, message| {
                let detail = format!("{reason:?} {message}");
                let _ = notify.call1(&JsValue::UNDEFINED, &detail.into());
            });
    }

    pub fn upload(&mut self, world: &Island) {
        let bytes = bytemuck::cast_slice(&world.blocks);
        if let Some(buffer) = &self.blocks {
            if buffer.size() == bytes.len() as u64 {
                self.queue.write_buffer(buffer, 0, bytes);
                return;
            }
            buffer.destroy();
        }
        self.blocks = Some(self.device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("island instances"),
            contents: bytes,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
        }));
        self.count = world.blocks.len() as u32;
    }

    pub fn dependencies(&self) -> String {
        self.plan
            .iter()
            .map(|pass| {
                format!(
                    "{:?}    {} → {}",
                    pass.stage,
                    pass.reads.join(" + "),
                    pass.writes.join(" + ")
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn draw(&mut self, width: u32, height: u32, degrees: f32) -> Result<(), JsValue> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        let blocks = self.blocks.as_ref().ok_or("场景数据尚未上传")?;
        let limit = self.device.limits().max_texture_dimension_2d;
        let scale = (limit as f32 / width.max(height) as f32).min(1.);
        let width = ((width as f32 * scale).round() as u32).max(1);
        let height = ((height as f32 * scale).round() as u32).max(1);
        if self.depth.is_none() || self.config.width != width || self.config.height != height {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            if let Some(previous) = self.depth.take() {
                previous.destroy();
            }
            self.depth = Some(self.device.create_texture(&TextureDescriptor {
                label: Some("lab depth"),
                size: Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: DEPTH,
                usage: TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }));
        }
        let depth = self
            .depth
            .as_ref()
            .unwrap()
            .create_view(&Default::default());
        let (sin, cos) = degrees.to_radians().sin_cos();
        let span = width.min(height) as f32 / 10.5;
        self.queue.write_buffer(
            &self.camera,
            0,
            bytemuck::cast_slice(&[cos, sin, span / width as f32, span / height as f32]),
        );

        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) | CurrentSurfaceTexture::Suboptimal(frame) => {
                frame
            }
            issue => return Err(format!("无法获取画面：{issue:?}").into()),
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        for node in &self.plan {
            let opaque = match node.stage {
                Stage::Sky => false,
                Stage::Opaque => true,
                Stage::Present => {
                    self.queue.submit([encoder.finish()]);
                    self.queue.present(frame);
                    return Ok(());
                }
            };
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some(if opaque { "opaque" } else { "sky" }),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: if opaque {
                            LoadOp::Load
                        } else {
                            LoadOp::Clear(Color::BLACK)
                        },
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: opaque.then_some(RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            if opaque {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bindings, &[]);
                pass.set_vertex_buffer(0, blocks.slice(..));
                pass.draw(0..36, 0..self.count);
            } else {
                pass.set_pipeline(&self.sky);
                pass.draw(0..3, 0..1);
            }
        }
        Err("渲染计划缺少呈现阶段".into())
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        if let Some(depth) = self.depth.take() {
            depth.destroy();
        }
        self.camera.destroy();
        if let Some(blocks) = self.blocks.take() {
            blocks.destroy();
        }
        self.device.destroy();
    }
}
