use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;
use wgpu::*;

#[wasm_bindgen]
pub struct Scene {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    pipeline: RenderPipeline,
}

#[wasm_bindgen]
pub async fn open_scene(canvas: HtmlCanvasElement) -> Result<Scene, JsValue> {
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
        .get_default_config(&adapter, 960, 480)
        .ok_or("画布没有兼容的颜色格式")?;
    let (device, queue) = adapter
        .request_device(&DeviceDescriptor::default())
        .await
        .map_err(|e| format!("无法创建设备：{e}"))?;
    let scope = device.push_error_scope(ErrorFilter::Validation);
    surface.configure(&device, &config);
    let shader = device.create_shader_module(include_wgsl!("scene.wgsl"));
    let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("lab geometry"),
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
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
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
    })
}

#[wasm_bindgen]
impl Scene {
    pub fn draw(&self) -> Result<(), JsValue> {
        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) | CurrentSurfaceTexture::Suboptimal(frame) => {
                frame
            }
            issue => return Err(format!("无法获取画面：{issue:?}").into()),
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("lab frame"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color {
                            r: 0.14,
                            g: 0.23,
                            b: 0.34,
                            a: 1.0,
                        }),
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
        Ok(())
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        self.device.destroy();
    }
}
