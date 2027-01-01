use crate::bloom::Bloom;
use crate::graph::{FRAME, MATERIAL_FRAME, Pass, Stage, schedule};
use crate::island::{Block, Island};
use crate::material::{Kind, Materials, TILE};
use crate::play::{
    Play, TileBinding,
    view::{Key, Patch},
};
use crate::{
    garden::{Garden, Instance as GardenFace},
    lighting::Shading,
};
use craftverse_engine::{benchmark, texture::mip_chain};
use std::collections::BTreeMap;
#[wasm_bindgen]
pub fn workload() -> Vec<u32> {
    vec![
        benchmark::SEED as u32,
        benchmark::FRAMES,
        benchmark::WARMUP_MS,
    ]
}

use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;
use wgpu::{util::DeviceExt, *};
// The horizon shares the play pipeline. Offset its vertex IDs to enable
// the close-up mask and outer sky blend for these draws only.
fn first_vertex(key: Key) -> u32 {
    if matches!(key, Key::Horizon(_)) {
        18
    } else {
        0
    }
}

fn vertex_count(key: Key, patches: &[Patch]) -> u32 {
    match key {
        Key::Far(_) | Key::Horizon(..) => 18,
        Key::Near(_) | Key::Dynamic if patches.iter().any(|p| p[3] >= 16384.) => 18,
        Key::Near(_) | Key::Dynamic => 6,
    }
}

const DEPTH: TextureFormat = TextureFormat::Depth24Plus;

#[wasm_bindgen]
pub struct Scene {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    pipeline: RenderPipeline,
    sky: RenderPipeline,
    effect: Option<Bloom>,
    sunlight: Option<(Buffer, BindGroup)>,
    plan: Vec<Pass>,
    config: SurfaceConfiguration,
    depth: Option<Texture>,
    camera: Buffer,
    bindings: BindGroup,
    play_tiles: Option<BindGroup>,
    celestial: Option<(BindGroup, BindGroup)>,
    blocks: Option<Buffer>,
    parts: BTreeMap<Key, (Buffer, u32, u32)>,
    visible: Vec<Key>,
    path: u32,
    pool: Vec<Buffer>,
    indirect: Option<Buffer>,
    count: u32,
    terrain: Option<(Buffer, u32)>,
    day: f32,
    horizon: [f32; 2],
    perspective: u8,
    avatar: Option<crate::avatar::Model>,
}

#[wasm_bindgen]
pub async fn open_scene(canvas: HtmlCanvasElement) -> Result<Scene, JsValue> {
    open(canvas, false, false).await
}

#[wasm_bindgen]
pub async fn open_garden(canvas: HtmlCanvasElement) -> Result<Scene, JsValue> {
    open(canvas, true, false).await
}

#[wasm_bindgen]
pub async fn open_play(canvas: HtmlCanvasElement) -> Result<Scene, JsValue> {
    open(canvas, false, true).await
}
async fn open(canvas: HtmlCanvasElement, garden: bool, play: bool) -> Result<Scene, JsValue> {
    let plan = schedule(&FRAME, &["surface", "blocks", "camera"])?;
    let instance = Instance::default();
    let surface = instance
        .create_surface(SurfaceTarget::Canvas(canvas))
        .map_err(|e| format!("cv:canvas:{e}"))?;
    let adapter = instance
        .request_adapter(&RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .map_err(|e| format!("cv:adapter:{e}"))?;
    let config = surface
        .get_default_config(&adapter, 1, 1)
        .ok_or("cv:format")?;
    let (device, queue) = adapter
        .request_device(&DeviceDescriptor::default())
        .await
        .map_err(|e| format!("cv:device:{e}"))?;
    let scope = device.push_error_scope(ErrorFilter::Validation);

    let pipeline = make_pipeline(&device, config.format, true, garden, play);
    let sky = make_pipeline(&device, config.format, false, garden, play);
    let sunlight = (garden || play).then(|| {
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("daylight"),
            size: if play { 48 } else { 16 },
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("daylight"),
            layout: &sky.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        (buffer, group)
    });
    let camera = device.create_buffer(&BufferDescriptor {
        label: Some("camera"),
        size: 80,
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
        return Err(format!("cv:pipeline:{e}").into());
    }
    let play_tiles =
        play.then(|| crate::play_tiles::bind(&device, &queue, &pipeline, &[255; 1024], &[[-1; 6]]));
    Ok(Scene {
        celestial: play.then(|| crate::play_tiles::sky(&device, &queue, &sky, &pipeline, &[0; 4])),
        play_tiles,
        surface,
        device,
        queue,
        pipeline,
        sky,
        sunlight,
        effect: None,
        plan,
        config,
        depth: None,
        camera,
        bindings,
        blocks: None,
        parts: Default::default(),
        visible: vec![],
        path: 0,
        pool: vec![],
        indirect: None,
        count: 0,
        terrain: None,
        day: 1.,
        horizon: [0.; 2],
        perspective: 0,
        avatar: None,
    })
}

fn make_pipeline(
    device: &Device,
    format: TextureFormat,
    geometry: bool,
    garden: bool,
    play: bool,
) -> RenderPipeline {
    let shader = device.create_shader_module(match (geometry, garden) {
        (true, true) => include_wgsl!("garden.wgsl"),
        (false, true) => include_wgsl!("garden_sky.wgsl"),
        (_, false) if play => ShaderModuleDescriptor {
            label: Some("play"),
            source: ShaderSource::Wgsl(if geometry {
                concat!(
                    include_str!("play.wgsl"),
                    "\n",
                    include_str!("atmosphere.wgsl")
                )
                .into()
            } else {
                concat!(
                    include_str!("day.wgsl"),
                    "\n",
                    include_str!("atmosphere.wgsl")
                )
                .into()
            }),
        },
        (true, false) => include_wgsl!("scene.wgsl"),
        (false, false) => include_wgsl!("sky.wgsl"),
    });
    let layout = [Some(VertexBufferLayout {
        array_stride: if play {
            size_of::<Patch>()
        } else if garden {
            size_of::<GardenFace>()
        } else {
            size_of::<Block>()
        } as u64,
        step_mode: VertexStepMode::Instance,
        attributes: if play {
            &vertex_attr_array![0 => Float32x4, 1 => Float32x3, 2 => Float32x2]
        } else if garden {
            &vertex_attr_array![0 => Float32x4, 1 => Float32x3, 2 => Float32x4]
        } else {
            &vertex_attr_array![0 => Float32x4, 1 => Float32x3]
        },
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
            format: if play {
                TextureFormat::Depth32Float
            } else {
                DEPTH
            },
            depth_write_enabled: Some(true),
            depth_compare: Some(if play {
                CompareFunction::Greater
            } else {
                CompareFunction::Less
            }),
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

    /// Optional local pack. Row zero is the sun, then eight lunar phases.
    pub fn play_sky(&mut self, rgba: &[u8]) -> bool {
        if self.celestial.is_none() || !matches!(rgba.len(), 36864 | 299008) {
            return false;
        }
        self.celestial = Some(crate::play_tiles::sky(
            &self.device,
            &self.queue,
            &self.sky,
            &self.pipeline,
            rgba,
        ));
        true
    }

    /// Bind once before drawing this session's first mesh.
    pub fn play_tiles(&mut self, world: &mut Play, ids: &str, pixels: &[u8]) -> u32 {
        if self.play_tiles.is_none() || !self.parts.is_empty() || ids.len() > 160 * 1024 {
            return 0;
        }
        let Ok(names) = serde_json::from_str::<Vec<TileBinding>>(ids) else {
            return 0;
        };
        if !(1..=1365).contains(&names.len()) || pixels.len() != names.len() * 3072 {
            return 0;
        }
        let Some((matched, layers)) = world.bind_tile_models(&names) else {
            return 0;
        };
        if matched > 0 {
            self.play_tiles = Some(crate::play_tiles::bind(
                &self.device,
                &self.queue,
                &self.pipeline,
                pixels,
                &layers,
            ));
        }
        matched
    }

    pub fn upload(&mut self, world: &Island) -> Result<(), JsValue> {
        if self.sunlight.is_some() {
            return Err("cv:mesh".into());
        }
        self.upload_instances(bytemuck::cast_slice(&world.blocks), world.blocks.len());
        Ok(())
    }

    pub fn shade(
        &mut self,
        garden: &Garden,
        minute: u16,
        daylight_cycle: bool,
        ambient_occlusion: bool,
    ) -> Result<(), JsValue> {
        let (sunlight, _) = self.sunlight.as_ref().ok_or("cv:lighting")?;
        let shading = Shading {
            minute,
            daylight_cycle,
            ambient_occlusion,
        };
        self.day = shading.daylight();
        let faces = garden.instances(shading);
        self.queue.write_buffer(
            sunlight,
            0,
            bytemuck::cast_slice(&[
                shading.daylight(),
                if self.terrain.is_some() { 1. } else { 0. },
                0.,
                0.,
            ]),
        );
        self.upload_instances(bytemuck::cast_slice(&faces), faces.len());
        Ok(())
    }

    fn upload_instances(&mut self, bytes: &[u8], count: usize) {
        self.count = count as u32;
        if let Some(buffer) = &self.blocks {
            if buffer.size() == bytes.len() as u64 {
                self.queue.write_buffer(buffer, 0, bytes);
                return;
            }
            buffer.destroy();
        }
        self.blocks = Some(self.device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("scene instances"),
            contents: bytes,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
        }));
    }

    pub fn clear_effect(&mut self) {
        self.effect = None;
    }

    pub fn prepare_effect(&mut self, json: &str) -> Result<js_sys::Promise, JsValue> {
        self.clear_effect();
        if self.depth.is_none() {
            return Err("cv:draw".into());
        }
        let (plan, strength) = crate::post::configure(json, self.config.width, self.config.height)?;
        Ok(Bloom::prepare(&self.device, &self.config, plan, strength))
    }

    pub fn set_effect(&mut self, effect: Bloom) -> Result<(), JsValue> {
        self.clear_effect();
        if effect.device != self.device || !effect.fits(self.config.width, self.config.height) {
            return Err("cv:target".into());
        }
        self.effect = Some(effect);
        Ok(())
    }

    fn passes(&self) -> &[Pass] {
        self.effect.as_ref().map_or(&self.plan, |e| &e.plan)
    }

    pub fn dependencies(&self) -> String {
        self.passes()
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
        self.render(width, height, degrees, None)
    }

    /// Only selected by the test build, before the first mesh arrives.
    pub fn probe(&mut self, path: u32) {
        if self.parts.is_empty() && path <= 4 {
            self.path = path;
        }
    }
    pub fn avatar(&mut self, faces: &[f32], rgba: &[u8]) -> Result<(), JsValue> {
        if self.play_tiles.is_none() || faces.len() != 36 * 12 || rgba.len() != 64 * 64 * 4 {
            return Err("cv:mesh".into());
        }
        self.avatar = Some(crate::avatar::Model::new(
            &self.device,
            &self.queue,
            self.config.format,
            &self.camera,
            faces,
            rgba,
        ));
        Ok(())
    }
    pub fn perspective(&mut self, view: u8) {
        self.perspective = view % 3;
    }
    pub fn emote(&mut self, index: u8) {
        if let Some(model) = &mut self.avatar {
            model.emote(index);
        }
    }

    pub fn first_person(
        &mut self,
        width: u32,
        height: u32,
        world: &mut Play,
        selection: &[f32],
        yaw: f32,
        pitch: f32,
    ) -> Result<Vec<u32>, JsValue> {
        let &[x, y, z] = world.eye().as_slice() else {
            return Err("cv:scene".into());
        };
        let mut pose = craftverse_engine::mesh::Pose {
            origin: [x, y, z],
            yaw,
            pitch,
            fov_y: 70f32.to_radians(),
            aspect: width as f32 / height as f32,
            near: 0.04,
            far: 4096.,
        };
        if let Some(model) = &mut self.avatar {
            let avatar = if self.perspective == 0 {
                None
            } else {
                world.third_person(&mut pose, self.perspective == 2)
            };
            model.update(&self.queue, avatar, yaw, pitch);
        }
        let [x, y, z] = pose.origin;
        let yaw = pose.yaw;
        let pitch = pose.pitch;
        let sky = world.atmosphere();
        let cloud_delta = world.cloud_height().map_or(0., |h| h as f32 - y);
        let (sunlight, _) = self.sunlight.as_ref().ok_or("cv:scene")?;
        self.queue
            .write_buffer(sunlight, 0, bytemuck::cast_slice(&sky));
        self.queue
            .write_buffer(&self.camera, 64, bytemuck::cast_slice(&sky));
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        self.queue.write_buffer(
            sunlight,
            16,
            bytemuck::cast_slice(&[
                cy,
                sy,
                cp,
                sp,
                width as f32 / height.max(1) as f32,
                x,
                z,
                cloud_delta,
            ]),
        );
        self.queue.write_buffer(
            &self.camera,
            16,
            bytemuck::cast_slice(&[x, y, z, cloud_delta, cy, sy, cp, sp]),
        );
        let highlight = match selection {
            &[x, y, z, ..] => [x, y, z, 1.],
            _ => [0.; 4],
        };
        self.queue
            .write_buffer(&self.camera, 48, bytemuck::cast_slice(&highlight));
        world.probe(self.path);
        let frame = world.frame(pose, height);
        self.parts.retain(|&k, (buffer, ..)| {
            if world.keep(k) {
                true
            } else {
                if self.path == 1 && self.pool.len() < 64 && buffer.size() <= 16384 {
                    self.pool.push(buffer.clone());
                } else {
                    buffer.destroy();
                }
                false
            }
        });
        let mut bytes = 0;
        for (key, patches) in frame.upload {
            let contents = bytemuck::cast_slice(&patches);
            let buffer = if self.path == 1
                && let Some(i) = self
                    .pool
                    .iter()
                    .position(|b| b.size() == contents.len() as u64)
            {
                let b = self.pool.swap_remove(i);
                self.queue.write_buffer(&b, 0, contents);
                b
            } else {
                self.device.create_buffer_init(&util::BufferInitDescriptor {
                    label: Some("play terrain"),
                    contents,
                    usage: if self.path == 1 {
                        BufferUsages::VERTEX | BufferUsages::COPY_DST
                    } else {
                        BufferUsages::VERTEX
                    },
                })
            };
            bytes += buffer.size() as u32;
            if let Some((old, ..)) = self.parts.insert(
                key,
                (buffer, patches.len() as u32, vertex_count(key, &patches)),
            ) {
                old.destroy();
            }
        }
        self.horizon = [frame.horizon_m, frame.mask_chunks];
        self.visible = frame.draw;
        if self.path == 2 && !self.visible.is_empty() {
            let commands: Vec<[u32; 4]> = self
                .visible
                .iter()
                .map(|k| [self.parts[k].2, self.parts[k].1, first_vertex(*k), 0])
                .collect();
            let size = commands.len() as u64 * 16;
            if self.indirect.as_ref().is_none_or(|b| b.size() < size) {
                self.indirect = Some(self.device.create_buffer(&BufferDescriptor {
                    label: Some("indirect"),
                    size: size.next_power_of_two(),
                    usage: BufferUsages::INDIRECT | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
            }
            self.queue.write_buffer(
                self.indirect.as_ref().unwrap(),
                0,
                bytemuck::cast_slice(&commands),
            );
            bytes += size as u32;
        }
        self.render(width, height, 0., None)?;
        let mut stats = vec![
            self.visible.len() as u32,
            bytes,
            frame.missing as u32,
            self.parts
                .values()
                .map(|(b, ..)| b.size() as u32)
                .sum::<u32>()
                + self.pool.iter().map(|b| b.size() as u32).sum::<u32>()
                + self.indirect.as_ref().map_or(0, |b| b.size() as u32),
        ];
        stats.extend(frame.levels.map(|n| n as u32));
        // Dynamic geometry is rebuilt every frame, even when the terrain queue is empty.
        stats.push(
            self.parts
                .get(&Key::Dynamic)
                .map_or(0, |(b, ..)| b.size() as u32),
        );
        Ok(stats)
    }

    pub fn valley(&mut self, radius: u32, lod: bool) -> Result<Vec<u32>, JsValue> {
        if self.sunlight.is_none() {
            return Err("cv:scene".into());
        }
        let mesh = crate::valley::Valley::build(radius, lod)?;
        let count = mesh.patches.len() as u32;
        let buffer = self.device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("valley terrain"),
            contents: bytemuck::cast_slice(&mesh.patches),
            usage: BufferUsages::VERTEX,
        });
        let stats = vec![
            mesh.planned,
            mesh.ready,
            mesh.reach,
            count,
            buffer.size() as u32,
        ];
        if let Some((old, _)) = self.terrain.replace((buffer, count)) {
            old.destroy();
        }
        Ok(stats)
    }

    pub fn capture(&mut self, width: u32, height: u32, frame: u32) -> Result<(), JsValue> {
        if self.sunlight.is_none() {
            return Err("cv:scene".into());
        }
        self.render(width, height, 0., Some(benchmark::camera(frame)))
    }

    pub fn mesh_bytes(&self) -> u32 {
        self.blocks
            .as_ref()
            .map_or(0, |buffer| buffer.size() as u32)
    }

    fn render(
        &mut self,
        width: u32,
        height: u32,
        degrees: f32,
        eye: Option<[f32; 3]>,
    ) -> Result<(), JsValue> {
        if width == 0 || height == 0 {
            return Ok(());
        }

        let limit = self.device.limits().max_texture_dimension_2d;
        let scale = (limit as f32 / width.max(height) as f32).min(1.);
        let width = ((width as f32 * scale).round() as u32).max(1);
        let height = ((height as f32 * scale).round() as u32).max(1);
        if self.depth.is_none() || self.config.width != width || self.config.height != height {
            self.clear_effect();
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
                format: if self.play_tiles.is_some() {
                    TextureFormat::Depth32Float
                } else {
                    DEPTH
                },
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
            bytemuck::cast_slice(&eye.map_or(
                if self.play_tiles.is_some() {
                    [
                        self.horizon[0],
                        self.horizon[1],
                        span / width as f32,
                        span / height as f32,
                    ]
                } else {
                    [cos, sin, span / width as f32, span / height as f32]
                },
                |[x, y, z]| [x, y, z, -1. - self.day],
            )),
        );

        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) | CurrentSurfaceTexture::Suboptimal(frame) => {
                frame
            }
            issue => return Err(format!("cv:frame:{issue:?}").into()),
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let target = self.effect.as_ref().map_or(&view, |e| &e.view);
        for node in self.passes() {
            if node.stage == Stage::Bloom {
                self.effect.as_ref().unwrap().draw(&mut encoder, &view);
                continue;
            }
            if node.stage == Stage::Present {
                self.queue.submit([encoder.finish()]);
                self.queue.present(frame);
                return Ok(());
            }
            let opaque = node.stage != Stage::Sky;
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some(if opaque { "opaque" } else { "sky" }),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: target,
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
                        load: LoadOp::Clear(if self.play_tiles.is_some() { 0. } else { 1. }),
                        store: StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            if opaque {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bindings, &[]);
                if let Some(tiles) = &self.play_tiles {
                    pass.set_bind_group(1, tiles, &[]);
                    if let Some((_, group)) = &self.celestial {
                        pass.set_bind_group(2, group, &[]);
                    }
                }
                if let Some((buffer, count)) = &self.terrain {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..6, 0..*count);
                }
                if let Some(blocks) = &self.blocks {
                    pass.set_vertex_buffer(0, blocks.slice(..));
                    pass.draw(
                        0..if self.sunlight.is_some() { 6 } else { 36 },
                        0..self.count,
                    );
                } else {
                    for (i, k) in self.visible.iter().enumerate() {
                        let (buffer, count, vertices) = self.parts.get(k).ok_or("cv:mesh")?;
                        pass.set_vertex_buffer(0, buffer.slice(..));
                        if let Some(args) = &self.indirect {
                            pass.draw_indirect(args, i as u64 * 16)
                        } else {
                            let start = first_vertex(*k);
                            pass.draw(start..start + *vertices, 0..*count);
                        }
                    }
                }
                if let Some(model) = &self.avatar {
                    model.draw(&mut pass);
                }
            } else {
                pass.set_pipeline(&self.sky);
                if let Some((group, _)) = &self.celestial {
                    pass.set_bind_group(1, group, &[]);
                }
                if let Some((_, group)) = &self.sunlight {
                    pass.set_bind_group(0, group, &[]);
                }
                pass.draw(0..3, 0..1);
            }
        }
        Err("cv:present".into())
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        self.clear_effect();
        if let Some(depth) = self.depth.take() {
            depth.destroy();
        }
        if let Some((buffer, _)) = self.terrain.take() {
            buffer.destroy();
        }
        for (buffer, ..) in self.parts.values() {
            buffer.destroy();
        }
        self.camera.destroy();
        if let Some(blocks) = self.blocks.take() {
            blocks.destroy();
        }
        self.device.destroy();
    }
}

#[wasm_bindgen]
pub struct MaterialScene {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    pipelines: [RenderPipeline; 3],
    sampler: Sampler,
    plan: Vec<Pass>,
    config: SurfaceConfiguration,
    depth: Option<Texture>,
    camera: Buffer,
    bindings: BindGroup,
    tile_layout: BindGroupLayout,
    active: Option<MaterialUpload>,
    instances: [Buffer; 3],
    counts: [u32; 3],
    view: [f32; 6],
}

/// A validated texture array and its bindings have a single lifetime.
/// Rejected, superseded and abandoned uploads all release the array.
#[wasm_bindgen]
pub struct MaterialUpload {
    tiles: Texture,
    bindings: BindGroup,
}

impl Drop for MaterialUpload {
    fn drop(&mut self) {
        self.tiles.destroy();
    }
}

#[wasm_bindgen]
pub fn open_materials(canvas: HtmlCanvasElement, materials: &Materials) -> js_sys::Promise {
    let rows = Kind::ALL.map(|kind| materials.instances(kind));
    wasm_bindgen_futures::future_to_promise(async move {
        open_material_scene(canvas, rows).await.map(Into::into)
    })
}

async fn open_material_scene(
    canvas: HtmlCanvasElement,
    rows: [Vec<[f32; 12]>; 3],
) -> Result<MaterialScene, JsValue> {
    let plan = schedule(
        &MATERIAL_FRAME,
        &["camera", "tiles", "quads", "cutout", "translucent"],
    )?;
    let instance = Instance::default();
    let surface = instance
        .create_surface(SurfaceTarget::Canvas(canvas))
        .map_err(|e| format!("cv:canvas:{e}"))?;
    let adapter = instance
        .request_adapter(&RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .map_err(|e| format!("cv:adapter:{e}"))?;
    let config = surface
        .get_default_config(&adapter, 1, 1)
        .ok_or("cv:format")?;
    let (device, queue) = adapter
        .request_device(&DeviceDescriptor::default())
        .await
        .map_err(|e| format!("cv:device:{e}"))?;
    let scope = device.push_error_scope(ErrorFilter::Validation);

    let (camera_layout, tile_layout) = material_layouts(&device);
    let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("material layout"),
        bind_group_layouts: &[Some(&camera_layout), Some(&tile_layout)],
        immediate_size: 0,
    });
    let pipelines =
        Kind::ALL.map(|kind| make_material_pipeline(&device, config.format, kind, &layout));
    let camera = device.create_buffer(&BufferDescriptor {
        label: Some("material camera"),
        size: 48,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bindings = device.create_bind_group(&BindGroupDescriptor {
        label: Some("camera bindings"),
        layout: &camera_layout,
        entries: &[BindGroupEntry {
            binding: 0,
            resource: camera.as_entire_binding(),
        }],
    });
    // Pixel replacements preserve slots, so instance buffers never change.
    let counts = rows.each_ref().map(|batch| batch.len() as u32);
    let instances = rows.map(|batch| {
        device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("material instances"),
            contents: bytemuck::cast_slice(&batch),
            usage: BufferUsages::VERTEX,
        })
    });
    let sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("tile sampler"),
        mag_filter: FilterMode::Nearest,
        min_filter: FilterMode::Nearest,
        mipmap_filter: MipmapFilterMode::Linear,
        ..Default::default()
    });
    if let Some(e) = scope.pop().await {
        device.destroy();
        return Err(format!("cv:pipeline:{e}").into());
    }
    Ok(MaterialScene {
        surface,
        device,
        queue,
        pipelines,
        sampler,
        plan,
        config,
        depth: None,
        camera,
        bindings,
        tile_layout,
        active: None,
        instances,
        counts,
        view: [25., 32., 3., 6.5, 0., 1.5],
    })
}

fn material_layouts(device: &Device) -> (BindGroupLayout, BindGroupLayout) {
    let camera = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("camera layout"),
        entries: &[BindGroupLayoutEntry {
            binding: 0,
            visibility: ShaderStages::VERTEX,
            ty: BindingType::Buffer {
                ty: BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let tiles = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("tile layout"),
        entries: &[
            BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: true },
                    view_dimension: TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            BindGroupLayoutEntry {
                binding: 1,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Sampler(SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    (camera, tiles)
}

fn make_material_pipeline(
    device: &Device,
    format: TextureFormat,
    kind: Kind,
    layout: &PipelineLayout,
) -> RenderPipeline {
    let shader = device.create_shader_module(include_wgsl!("material.wgsl"));
    let buffers = [Some(VertexBufferLayout {
        array_stride: 48,
        step_mode: VertexStepMode::Instance,
        attributes: &vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
    })];
    let translucent = kind == Kind::Translucent;
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(match kind {
            Kind::Opaque => "material opaque",
            Kind::Cutout => "material cutout",
            Kind::Translucent => "material translucent",
        }),
        layout: Some(layout),
        vertex: VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            buffers: &buffers,
            compilation_options: Default::default(),
        },
        fragment: Some(FragmentState {
            module: &shader,
            entry_point: Some(if kind == Kind::Cutout {
                "fragment_cutout"
            } else {
                "fragment"
            }),
            targets: &[Some(ColorTargetState {
                format,
                blend: translucent.then_some(BlendState::ALPHA_BLENDING),
                write_mask: ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: PrimitiveState {
            cull_mode: translucent.then_some(Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(!translucent),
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
impl MaterialScene {
    pub fn on_lost(&self, notify: js_sys::Function) {
        self.device
            .set_device_lost_callback(move |reason, message| {
                let detail = format!("{reason:?} {message}");
                let _ = notify.call1(&JsValue::UNDEFINED, &detail.into());
            });
    }

    /// Orbit camera: yaw in degrees, tilt in degrees, visible extent along the
    /// shorter canvas side in blocks, and the world point at the centre.
    pub fn view(&mut self, degrees: f32, tilt: f32, extent: f32, x: f32, y: f32, z: f32) {
        self.view = [degrees, tilt, extent, x, y, z];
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

    /// Start all writes synchronously. Only the candidate and error futures
    /// cross the await boundary, so drawing and teardown remain safe.
    pub fn prepare(&self, materials: &Materials) -> Result<js_sys::Promise, JsValue> {
        for tile in materials.index.layers() {
            if tile.width != TILE || tile.height != TILE {
                return Err(format!("cv:textureSize:{TILE}").into());
            }
        }
        let layers: Vec<Vec<_>> = materials.index.layers().iter().map(mip_chain).collect();
        let levels = layers[0].len() as u32;
        let memory = self.device.push_error_scope(ErrorFilter::OutOfMemory);
        let internal = self.device.push_error_scope(ErrorFilter::Internal);
        let validation = self.device.push_error_scope(ErrorFilter::Validation);
        let tiles = self.device.create_texture(&TextureDescriptor {
            label: Some("material tiles"),
            size: Extent3d {
                width: TILE,
                height: TILE,
                depth_or_array_layers: layers.len() as u32,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: Some(TextureViewDimension::D2Array),
        });
        for (layer, chain) in layers.iter().enumerate() {
            for (mip, level) in chain.iter().enumerate() {
                self.queue.write_texture(
                    TexelCopyTextureInfo {
                        texture: &tiles,
                        mip_level: mip as u32,
                        origin: Origin3d {
                            z: layer as u32,
                            ..Default::default()
                        },
                        aspect: TextureAspect::All,
                    },
                    &level.rgba,
                    TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4 * level.width),
                        rows_per_image: Some(level.height),
                    },
                    Extent3d {
                        width: level.width,
                        height: level.height,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        let view = tiles.create_view(&TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..Default::default()
        });
        let tile_bindings = self.device.create_bind_group(&BindGroupDescriptor {
            label: Some("tile bindings"),
            layout: &self.tile_layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&view),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let candidate = MaterialUpload {
            tiles,
            bindings: tile_bindings,
        };
        // Pop all scopes before yielding so unrelated draws cannot enter them.
        let checks = [validation.pop(), internal.pop(), memory.pop()];
        Ok(wasm_bindgen_futures::future_to_promise(async move {
            for check in checks {
                if let Some(error) = check.await {
                    return Err(format!("cv:upload:{error}").into());
                }
            }
            Ok(candidate.into())
        }))
    }

    pub fn commit(&mut self, upload: MaterialUpload) {
        self.active = Some(upload);
    }

    pub fn draw(&mut self, width: u32, height: u32) -> Result<(), JsValue> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        let tiles = &self.active.as_ref().ok_or("cv:scene")?.bindings;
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
                label: Some("material depth"),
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
        let [degrees, tilt, extent, fx, fy, fz] = self.view;
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (tsin, tcos) = tilt.to_radians().sin_cos();
        let pixels = width.min(height) as f32 / extent.max(0.1);
        self.queue.write_buffer(
            &self.camera,
            0,
            bytemuck::cast_slice(&[
                cos,
                sin,
                pixels / width as f32,
                pixels / height as f32,
                tsin,
                tcos,
                0.,
                0.,
                fx,
                fy,
                fz,
                0.,
            ]),
        );

        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) | CurrentSurfaceTexture::Suboptimal(frame) => {
                frame
            }
            issue => return Err(format!("cv:frame:{issue:?}").into()),
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        for node in &self.plan {
            if node.stage == Stage::Present {
                self.queue.submit([encoder.finish()]);
                self.queue.present(frame);
                return Ok(());
            }
            let queue = match node.stage {
                Stage::Opaque => 0,
                Stage::Cutout => 1,
                Stage::Translucent => 2,
                Stage::Sky | Stage::Bloom | Stage::Present => continue,
            };
            let instances = &self.instances[queue];
            let first = queue == 0;
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some(match node.stage {
                    Stage::Opaque => "material opaque",
                    Stage::Cutout => "material cutout",
                    Stage::Translucent => "material translucent",
                    Stage::Sky | Stage::Bloom | Stage::Present => unreachable!(),
                }),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: if first {
                            LoadOp::Clear(Color {
                                r: 0.125,
                                g: 0.188,
                                b: 0.282,
                                a: 1.,
                            })
                        } else {
                            LoadOp::Load
                        },
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(Operations {
                        load: if first {
                            LoadOp::Clear(1.)
                        } else {
                            LoadOp::Load
                        },
                        store: if queue == 2 {
                            StoreOp::Discard
                        } else {
                            StoreOp::Store
                        },
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipelines[queue]);
            pass.set_bind_group(0, &self.bindings, &[]);
            pass.set_bind_group(1, tiles, &[]);
            pass.set_vertex_buffer(0, instances.slice(..));
            pass.draw(0..36, 0..self.counts[queue]);
        }
        Err("cv:present".into())
    }
}

impl Drop for MaterialScene {
    fn drop(&mut self) {
        if let Some(depth) = self.depth.take() {
            depth.destroy();
        }
        self.camera.destroy();
        for instances in &self.instances {
            instances.destroy();
        }
        self.active.take();
        self.device.destroy();
    }
}
