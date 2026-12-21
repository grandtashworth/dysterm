//! Drawing a frame on the GPU.
//!
//! Four steps, each only run when something it depends on has changed:
//! quads to a flat `picture`; `picture` into the phosphor's `memory`; `memory`
//! blurred into a `halo`; and all three put behind the glass.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::config::Tube;
use crate::font::{ATLAS, Upload};
use crate::glitch::{Glitch, MAX_SPECKS, MAX_TEARS};
use crate::layout::{Layout, Rect};
use crate::scene::Quad;

const PICTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Console {
    size: [f32; 4],
    glass: [f32; 4],
    status: [f32; 4],
    plant: [f32; 4],
    tube: [f32; 4],
    light: [f32; 4],
    room: [f32; 4],
    tears: [[f32; 4]; MAX_TEARS],
    specks: [[f32; 4]; MAX_SPECKS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Fade {
    keep: [f32; 4],
    step: [f32; 4],
}

/// Everything about a frame that is not in the quads.
pub struct Frame<'a> {
    pub layout: &'a Layout,
    pub tube: &'a Tube,
    pub glitch: &'a Glitch,
    /// Seconds since the window opened.
    pub now: f64,
    /// Seconds since the last frame.
    pub dt: f32,
    pub still: bool,
    pub focused: bool,
    /// 0 to 1, fading after the bell.
    pub alarm: f32,
    /// New quads, if the picture has changed.
    pub quads: Option<&'a [Quad]>,
    pub background: [f32; 3],
}

/// Pipelines and sizes that do not change with the window.
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    quads: wgpu::RenderPipeline,
    afterglow: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    console: wgpu::RenderPipeline,
    quad_layout: wgpu::BindGroupLayout,
    light_layout: wgpu::BindGroupLayout,
    console_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    atlas: wgpu::Texture,
    instances: wgpu::Buffer,
    page: wgpu::Buffer,
    console_data: wgpu::Buffer,
    fades: [wgpu::Buffer; 3],
    targets: Option<Targets>,
    /// Which of the two `memory` textures holds the last frame.
    latest: usize,
}

/// Textures the size of the window, and what reads them.
struct Targets {
    size: (u32, u32),
    supersample: u32,
    picture: wgpu::TextureView,
    memory: [wgpu::TextureView; 2],
    halo: [wgpu::TextureView; 2],
    quads: wgpu::BindGroup,
    afterglow: [wgpu::BindGroup; 2],
    blur_x: [wgpu::BindGroup; 2],
    blur_y: wgpu::BindGroup,
    console: [wgpu::BindGroup; 2],
    fresh: bool,
}

pub fn instance() -> wgpu::Instance {
    wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::VULKAN | wgpu::Backends::GL),
        ..Default::default()
    })
}

pub struct Gpu {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

pub fn connect(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Result<Gpu, String> {
    pollster::block_on(async {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                // Take the card the system puts first, which on Linux is the
                // one the display runs on. Asking for the integrated card
                // instead breaks a desktop whose screen is on another card:
                // the frames cannot cross to it, and X fails with BadMatch.
                // DRI_PRIME and MESA_VK_DEVICE_SELECT can still choose.
                power_preference: wgpu::PowerPreference::None,
                compatible_surface: surface,
                force_fallback_adapter: false,
            })
            .await
            .map_err(|e| format!("no usable graphics device: {e}"))?;
        log::info!("drawing with {:?}", adapter.get_info());
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: None,
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .map_err(|e| format!("could not open the graphics device: {e}"))?;
        Ok(Gpu { adapter, device, queue })
    })
}

impl Renderer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, output: wgpu::TextureFormat) -> Self {
        let shader = |name: &str, source: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(name),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let quad_shader = shader("quads", include_str!("quads.wgsl"));
        let light_shader = shader("phosphor", include_str!("phosphor.wgsl"));
        let console_shader = shader("console", include_str!("console.wgsl"));

        let quad_layout = bind_layout(&device, "quads", 1);
        let light_layout = bind_layout(&device, "phosphor", 2);
        let console_layout = bind_layout(&device, "console", 3);

        const ATTRIBUTES: [wgpu::VertexAttribute; 4] =
            wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Uint32];
        let instances = wgpu::VertexBufferLayout {
            array_stride: size_of::<Quad>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRIBUTES,
        };
        let quads = pipeline(
            &device,
            &quad_layout,
            &quad_shader,
            "fs",
            PICTURE,
            &[instances],
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            &[],
        );
        let afterglow = pipeline(&device, &light_layout, &light_shader, "afterglow", LIGHT, &[], None, &[]);
        let blur = pipeline(&device, &light_layout, &light_shader, "blur", LIGHT, &[], None, &[]);
        // An sRGB format encodes light itself; otherwise the shader has to.
        let gamma = [("GAMMA", if output.is_srgb() { 1.0 } else { 2.2 })];
        let console = pipeline(&device, &console_layout, &console_shader, "fs", output, &[], None, &gamma);

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atlas"),
            size: wgpu::Extent3d { width: ATLAS, height: ATLAS, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PICTURE,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let uniform = |size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            page: uniform(16),
            console_data: uniform(size_of::<Console>()),
            fades: std::array::from_fn(|_| uniform(size_of::<Fade>())),
            instances: instance_buffer(&device, &[]),
            device,
            queue,
            quads,
            afterglow,
            blur,
            console,
            quad_layout,
            light_layout,
            console_layout,
            sampler,
            atlas,
            targets: None,
            latest: 0,
        }
    }

    /// How many times finer than the screen to draw characters. Text bent by
    /// the curve is sampled off the pixel grid, and needs detail to spare.
    pub fn supersample(&self, width: u32, height: u32, scale: f32, curvature: f32) -> u32 {
        let most = self.device.limits().max_texture_dimension_2d;
        if curvature > 0.0 && scale < 1.5 && width.max(height) * 2 <= most { 2 } else { 1 }
    }

    pub fn upload(&mut self, glyphs: Vec<Upload>) {
        for Upload { rect: [x, y, width, height], rgba } in glyphs {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.atlas,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &rgba,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None },
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
        }
    }

    /// Make textures for a window this size. Returns whether they are new, in
    /// which case the next frame has to bring its quads.
    pub fn resize(&mut self, width: u32, height: u32, supersample: u32) -> bool {
        let size = (width.max(1), height.max(1));
        if self.targets.as_ref().is_some_and(|t| t.size == size && t.supersample == supersample) {
            return false;
        }
        let texture = |name: &str, width: u32, height: u32, format: wgpu::TextureFormat| {
            self.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(name),
                    size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let (w, h) = size;
        let picture = texture("picture", w * supersample, h * supersample, PICTURE);
        let memory = [0, 1].map(|_| texture("memory", w / 2, h / 2, LIGHT));
        let halo = [0, 1].map(|_| texture("halo", w / 4, h / 4, LIGHT));
        let atlas = self.atlas.create_view(&Default::default());

        let bind = |layout, data, views: &[&wgpu::TextureView]| self.bind(layout, data, views);
        let fades = &self.fades;
        self.targets = Some(Targets {
            size,
            supersample,
            quads: bind(&self.quad_layout, &self.page, &[&atlas]),
            // Read one memory, write the other.
            afterglow: [0, 1].map(|i| bind(&self.light_layout, &fades[0], &[&picture, &memory[1 - i]])),
            blur_x: [0, 1].map(|i| bind(&self.light_layout, &fades[1], &[&memory[i], &memory[1 - i]])),
            blur_y: bind(&self.light_layout, &fades[2], &[&halo[0], &memory[0]]),
            console: [0, 1].map(|i| bind(&self.console_layout, &self.console_data, &[&picture, &memory[i], &halo[1]])),
            picture,
            memory,
            halo,
            fresh: true,
        });
        true
    }

    fn bind(
        &self,
        layout: &wgpu::BindGroupLayout,
        data: &wgpu::Buffer,
        views: &[&wgpu::TextureView],
    ) -> wgpu::BindGroup {
        let mut entries = vec![
            wgpu::BindGroupEntry { binding: 0, resource: data.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(views[0]) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
        ];
        for (i, view) in views.iter().enumerate().skip(1) {
            entries.push(wgpu::BindGroupEntry {
                binding: i as u32 + 2,
                resource: wgpu::BindingResource::TextureView(view),
            });
        }
        self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
    }

    /// Draw a frame. [`Renderer::resize`] has to have been called first.
    pub fn draw(&mut self, frame: &Frame<'_>, output: &wgpu::TextureView) {
        let Some(targets) = &mut self.targets else { return };

        if let Some(quads) = frame.quads {
            if size_of_val(quads) as u64 > self.instances.size() {
                self.instances = instance_buffer(&self.device, quads);
            } else {
                self.queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(quads));
            }
            let s = targets.supersample as f32;
            let page = [targets.size.0 as f32 * s, targets.size.1 as f32 * s, ATLAS as f32, ATLAS as f32];
            self.queue.write_buffer(&self.page, 0, bytemuck::bytes_of(&page));
        }

        // Green lasts longest. A fresh memory holds nothing worth keeping.
        let glow = if frame.still || targets.fresh { 0.0 } else { frame.tube.afterglow };
        let keep = |rate: f32| if glow > 0.0 { (-frame.dt * rate / (0.04 + 0.22 * glow)).exp() } else { 0.0 };
        targets.fresh = false;
        let spread = targets.supersample as f32 * 0.5;
        // The same breadth of glow to the eye on a dense screen as on a coarse one.
        let reach = frame.layout.scale.clamp(0.75, 1.5);
        for (buffer, fade) in self.fades.iter().zip([
            Fade { keep: [keep(1.7), keep(1.0), keep(1.5), 0.0], step: [spread, 0.0, 0.0, 0.0] },
            Fade { keep: [0.0; 4], step: [1.0, 0.0, 5.0 * reach, 0.0] },
            Fade { keep: [0.0; 4], step: [0.0, 1.0, 2.5 * reach, 0.0] },
        ]) {
            self.queue.write_buffer(buffer, 0, bytemuck::bytes_of(&fade));
        }
        self.queue.write_buffer(&self.console_data, 0, bytemuck::bytes_of(&console(frame)));

        let mut encoder = self.device.create_command_encoder(&Default::default());
        if let Some(quads) = frame.quads {
            let [r, g, b] = frame.background.map(f64::from);
            let clear = wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 });
            let mut pass = begin(&mut encoder, &targets.picture, clear);
            pass.set_pipeline(&self.quads);
            pass.set_bind_group(0, &targets.quads, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, 0..quads.len() as u32);
        }
        let next = 1 - self.latest;
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        for (pipeline, group, target) in [
            (&self.afterglow, &targets.afterglow[next], &targets.memory[next]),
            (&self.blur, &targets.blur_x[next], &targets.halo[0]),
            (&self.blur, &targets.blur_y, &targets.halo[1]),
            (&self.console, &targets.console[next], output),
        ] {
            let mut pass = begin(&mut encoder, target, clear);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.latest = next;
        self.queue.submit([encoder.finish()]);
    }
}

fn console(frame: &Frame<'_>) -> Console {
    let l = frame.layout;
    let rect = |r: &Rect| [r.x, r.y, r.w, r.h];
    let on = |v: bool| if v { 1.0 } else { 0.0 };
    let t = frame.tube;
    let mut tears = [[0.0; 4]; MAX_TEARS];
    let mut specks = [[0.0; 4]; MAX_SPECKS];
    for (slot, f) in tears.iter_mut().zip(&frame.glitch.tears) {
        *slot = [f.y, f.height, f.strength, f.hue];
    }
    for (slot, f) in specks.iter_mut().zip(&frame.glitch.specks) {
        *slot = [f.x, f.y, f.size, 1.0];
    }
    Console {
        // Wrapped, because a float counting seconds for weeks loses its fractions.
        size: [l.width, l.height, if frame.still { 0.0 } else { (frame.now % 1000.0) as f32 }, l.scale],
        glass: rect(&l.glass),
        status: rect(&l.status),
        plant: rect(&l.plant),
        tube: [l.bow, t.scanlines, t.bloom, t.convergence],
        light: [
            if frame.still { 0.0 } else { t.grain },
            frame.glitch.flicker(frame.now),
            t.vignette,
            if frame.still { 0.0 } else { t.afterglow },
        ],
        room: [l.hazard, l.bezel, on(frame.focused), frame.alarm],
        tears,
        specks,
    }
}

fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    })
}

fn instance_buffer(device: &wgpu::Device, quads: &[Quad]) -> wgpu::Buffer {
    // Room to grow, so typing does not make a new buffer for every line.
    let mut room = quads.to_vec();
    room.resize((quads.len() * 3 / 2).max(4096), Quad::zeroed());
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("quads"),
        contents: bytemuck::cast_slice(&room),
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
    })
}

/// Data at 0, a texture at 1, the sampler at 2, further textures from 3.
fn bind_layout(device: &wgpu::Device, label: &str, textures: u32) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty,
        count: None,
    };
    let texture = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let mut entries = vec![
        entry(
            0,
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        ),
        entry(1, texture),
        entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
    ];
    entries.extend((1..textures).map(|i| entry(i + 2, texture)));
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries: &entries })
}

#[allow(clippy::too_many_arguments)]
fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
    fragment: &str,
    format: wgpu::TextureFormat,
    buffers: &[wgpu::VertexBufferLayout<'_>],
    blend: Option<wgpu::BlendState>,
    constants: &[(&str, f64)],
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[layout],
        push_constant_ranges: &[],
    });
    let topology =
        if buffers.is_empty() { wgpu::PrimitiveTopology::TriangleList } else { wgpu::PrimitiveTopology::TriangleStrip };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fragment),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState { topology, ..Default::default() },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: wgpu::PipelineCompilationOptions { constants, ..Default::default() },
            targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview: None,
        cache: None,
    })
}
