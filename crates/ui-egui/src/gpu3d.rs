//! perso-3d (FORK-3D.md): the realistic style drawn by the graphics card, into a texture egui shows. What is drawn is laid out by
//! `cadcraft_3d_render::card`; picking, the other styles, the command line and agents keep the software renderer, and so does the
//! window where the card cannot take a scene.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use cadcraft_3d_render::card::{Card, FACE_STRIDE, LINE_STRIDE, VIEW_LEN};
use cadcraft_3d_render::{Camera, Scene, quality};
use cadcraft_doc::Handle;
use egui::mutex::RwLock;
use egui_wgpu::wgpu;

const SAMPLES: u32 = 4;
const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The window's device, as the app handed it over ([`crate::CadApp::set_wgpu`]), and how many times it did.
#[derive(Clone)]
struct Device {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Arc<RwLock<egui_wgpu::Renderer>>,
    number: u64,
    /// The processor imitates a card: slower than drawing without one.
    imitated: bool,
}

/// What draws the realistic style and how much of it, as chosen in the options and kept in the user profile
/// ([`crate::CadApp::profile_json`]): a place in [`ENGINES`] and in [`QUALITIES`].
static ENGINE: AtomicU8 = AtomicU8::new(0);
static QUALITY: AtomicU8 = AtomicU8::new(0);

/// The choices: the name agents and the profile use, and the one shown.
pub(crate) const ENGINES: [(&str, &str); 3] = [("auto", "Automatic"), ("gpu", "Graphics Card"), ("cpu", "Processor")];
pub(crate) const QUALITIES: [(&str, &str); 4] = [("auto", "Automatic"), ("low", "Performance"), ("balanced", "Balanced"), ("best", "Best")];

pub(crate) fn engine() -> &'static str {
    ENGINES.get(usize::from(ENGINE.load(Ordering::Relaxed))).map_or("auto", |e| e.0)
}

pub(crate) fn quality_key() -> &'static str {
    QUALITIES.get(usize::from(QUALITY.load(Ordering::Relaxed))).map_or("auto", |q| q.0)
}

/// False for a name that is none of [`ENGINES`].
pub(crate) fn set_engine(name: &str) -> bool {
    let at = ENGINES.iter().position(|e| e.0 == name);
    at.inspect(|at| ENGINE.store(*at as u8, Ordering::Relaxed)).is_some()
}

pub(crate) fn set_quality(name: &str) -> bool {
    let at = QUALITIES.iter().position(|q| q.0 == name);
    at.inspect(|at| QUALITY.store(*at as u8, Ordering::Relaxed)).is_some()
}

/// Whether the processor draws: chosen, or left to the app where the "card" is the processor imitating one.
pub(crate) fn by_processor() -> bool {
    match engine() {
        "cpu" => true,
        "gpu" => false,
        _ => DEVICE.lock().is_ok_and(|d| d.as_ref().is_some_and(|d| d.imitated)),
    }
}

/// Hands the renderer the quality that applies now, and returns it: left to the app, the best on a card, else balanced.
pub(crate) fn apply_quality() -> u8 {
    let level = match quality_key() {
        "low" => quality::LOW,
        "balanced" => quality::BALANCED,
        "best" => quality::BEST,
        _ if available() && !by_processor() => quality::BEST,
        _ => quality::BALANCED,
    };
    quality::set(level);
    level
}

/// The 3D section of the Options (Display). Each choice takes effect at once.
pub(crate) fn options(ui: &mut egui::Ui) {
    ui.add_space(8.0);
    ui.strong(crate::tl!("3D Realistic Rendering"));
    let row = |ui: &mut egui::Ui, label: &str, choices: &[(&str, &str)], now: &str, set: fn(&str) -> bool| {
        ui.horizontal(|ui| {
            let caption = ui.label(label);
            let shown = choices.iter().find(|c| c.0 == now).map_or("", |c| c.1);
            egui::ComboBox::from_id_salt(("perso3d", label))
                .selected_text(crate::i18n::t(shown))
                .show_ui(ui, |ui| {
                    for (key, name) in choices {
                        if ui.selectable_label(*key == now, crate::i18n::t(name)).clicked() {
                            set(key);
                        }
                    }
                })
                .response
                .labelled_by(caption.id);
        });
    };
    row(ui, crate::tl!("Rendering Engine"), &ENGINES, engine(), set_engine);
    row(ui, crate::tl!("Quality"), &QUALITIES, quality_key(), set_quality);
    ui.weak(crate::tl!("Performance draws no shadows and leaves coverings flat; Best makes the shadows finer."));
}

static DEVICE: Mutex<Option<Device>> = Mutex::new(None);

pub(crate) fn install(rs: &egui_wgpu::RenderState) {
    if let Ok(mut d) = DEVICE.lock() {
        let number = d.as_ref().map_or(1, |d| d.number + 1);
        *d = Some(Device { device: rs.device.clone(), queue: rs.queue.clone(), renderer: rs.renderer.clone(), number, imitated: rs.adapter.get_info().device_type == wgpu::DeviceType::Cpu });
    }
}

/// Whether the window has a device to draw with.
pub(crate) fn available() -> bool {
    DEVICE.lock().is_ok_and(|d| d.is_some())
}

struct Pipes {
    layout: wgpu::BindGroupLayout,
    sun_layout: wgpu::BindGroupLayout,
    sky: wgpu::RenderPipeline,
    land: wgpu::RenderPipeline,
    faces: wgpu::RenderPipeline,
    edges: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    under_layout: wgpu::BindGroupLayout,
    ink: wgpu::RenderPipeline,
    chosen: wgpu::RenderPipeline,
    chosen_lines: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
}

/// What a pipeline does with the depth and with what is already there.
#[derive(Clone, Copy, PartialEq)]
enum Pass {
    /// Behind everything.
    Back,
    Solid,
    Edge,
    Over,
    Sun,
}

fn pipes(device: &wgpu::Device) -> Pipes {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(include_str!("gpu3d.wgsl").into()) });
    let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: both, ty, count: None };
    let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
    let depth = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
    let array = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2Array,
        multisampled: false,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("3d"),
        entries: &[
            entry(0, uniform),
            entry(1, depth),
            entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
            entry(3, array),
            entry(4, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
        ],
    });
    // Seen from the sun, the shadow map is what is written: it is not bound.
    let sun_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("3d sun"), entries: &[entry(0, uniform)] });
    let flat = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let under_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("3d under"), entries: &[entry(0, flat)] });
    let face = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Float32x2, 4 => Sint16x4];
    let line = wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
    let pipe = |vs: &str, fs: &str, pass: Pass, topology: Option<wgpu::PrimitiveTopology>| {
        let sun = pass == Pass::Sun;
        let one = [Some(if sun { &sun_layout } else { &layout })];
        let two = [Some(&layout), Some(&under_layout)];
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: if fs == "fs_ink" { &two } else { &one },
            immediate_size: 0,
        });
        let lines = topology == Some(wgpu::PrimitiveTopology::LineList);
        let buffer = wgpu::VertexBufferLayout {
            array_stride: if lines { LINE_STRIDE } else { FACE_STRIDE },
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: if lines { &line } else { &face },
        };
        let buffers = [Some(buffer)];
        let blend = match pass {
            Pass::Edge => {
                let c = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::Src, operation: wgpu::BlendOperation::Add };
                Some(wgpu::BlendState { color: c, alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, ..c } })
            }
            // What is behind shows through, and the picture stays opaque.
            Pass::Over | Pass::Back => Some(wgpu::BlendState {
                color: wgpu::BlendState::ALPHA_BLENDING.color,
                alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            }),
            Pass::Solid | Pass::Sun => None,
        };
        let targets = [Some(wgpu::ColorTargetState { format: COLOUR, blend, write_mask: wgpu::ColorWrites::ALL })];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fs),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: if topology.is_some() { &buffers } else { &[] },
            },
            primitive: wgpu::PrimitiveState { topology: topology.unwrap_or_default(), ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(matches!(pass, Pass::Solid | Pass::Sun)),
                // The camera's depth grows towards the eye, the sun's away from it.
                depth_compare: Some(match pass {
                    Pass::Back => wgpu::CompareFunction::Always,
                    Pass::Sun => wgpu::CompareFunction::LessEqual,
                    _ => wgpu::CompareFunction::GreaterEqual,
                }),
                stencil: Default::default(),
                bias: if sun { wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 } } else { Default::default() },
            }),
            multisample: wgpu::MultisampleState { count: if sun { 1 } else { SAMPLES }, mask: !0, alpha_to_coverage_enabled: pass == Pass::Solid && fs == "fs" },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: if sun { &[] } else { &targets } }),
            multiview_mask: None,
            cache: None,
        })
    };
    let tris = Some(wgpu::PrimitiveTopology::TriangleList);
    let strokes = Some(wgpu::PrimitiveTopology::LineList);
    Pipes {
        sky: pipe("vs_sky", "fs_sky", Pass::Back, None),
        land: pipe("vs_land", "fs_land", Pass::Back, None),
        faces: pipe("vs", "fs", Pass::Solid, tris),
        edges: pipe("vs_line", "fs_edge", Pass::Edge, strokes),
        lines: pipe("vs_line", "fs_line", Pass::Solid, strokes),
        ink: pipe("vs_line", "fs_ink", Pass::Solid, strokes),
        chosen: pipe("vs", "fs_chosen", Pass::Over, tris),
        chosen_lines: pipe("vs_line", "fs_line_chosen", Pass::Over, strokes),
        glass: pipe("vs", "fs", Pass::Over, tris),
        shadow: pipe("vs_shadow", "fs_shadow", Pass::Sun, tris),
        layout,
        sun_layout,
        under_layout,
    }
}

fn texture(device: &wgpu::Device, (w, h): (u32, u32), format: wgpu::TextureFormat, samples: u32, usage: wgpu::TextureUsages) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("3d"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn buffer(d: &Device, bytes: &[u8], usage: wgpu::BufferUsages) -> Result<wgpu::Buffer, String> {
    let size = (bytes.len() as u64).next_multiple_of(4).max(4);
    if size > d.device.limits().max_buffer_size {
        return Err(format!("The model is too large for the graphics card ({} MB in one piece).", size / 1_000_000));
    }
    let b = d.device.create_buffer(&wgpu::BufferDescriptor { label: Some("3d"), size, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    if !bytes.is_empty() && bytes.len().is_multiple_of(4) {
        d.queue.write_buffer(&b, 0, bytes);
    }
    Ok(b)
}

/// A scene on the card.
struct Loaded {
    /// What tells the scene: the drawing and the section it was built from.
    stamp: u64,
    card: Card,
    faces: wgpu::Buffer,
    lines: wgpu::Buffer,
    group: wgpu::BindGroup,
}

/// The pictures of one size.
struct Targets {
    size: (u32, u32),
    msaa: wgpu::TextureView,
    depth: wgpu::TextureView,
    one: wgpu::TextureView,
    /// A copy of the picture before its colour 7 is drawn, and the group that reads it.
    before: wgpu::Texture,
    picture: wgpu::Texture,
    under: wgpu::BindGroup,
}

struct Made {
    d: Device,
    pipes: Pipes,
    uniform: wgpu::Buffer,
    sun_map: wgpu::TextureView,
    /// The side of `sun_map`.
    sun_side: u32,
    sun_group: wgpu::BindGroup,
    loaded: Option<Loaded>,
    targets: Option<Targets>,
    id: Option<egui::TextureId>,
}

impl Drop for Made {
    fn drop(&mut self) {
        if let Some(id) = self.id {
            self.d.renderer.write().free_texture(&id);
        }
    }
}

impl Made {
    fn new(d: Device) -> Made {
        let pipes = pipes(&d.device);
        let uniform = d.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("3d view"),
            size: (VIEW_LEN * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let side = quality::shadow_side().min(d.device.limits().max_texture_dimension_2d);
        let sun_map = texture(&d.device, (side, side), DEPTH, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let sun_group = d.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipes.sun_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
        });
        Made { d, pipes, uniform, sun_map, sun_side: quality::shadow_side(), sun_group, loaded: None, targets: None, id: None }
    }

    fn load(&self, scene: &Scene, stamp: u64) -> Result<Loaded, String> {
        let card = Card::of(scene);
        let d = &self.d;
        let faces = buffer(d, &card.faces, wgpu::BufferUsages::VERTEX)?;
        let lines = buffer(d, &card.lines, wgpu::BufferUsages::VERTEX)?;
        // The tiles, one layer a finish, with their smaller copies. Two layers at least, or WebGL2 takes it for no array.
        let mips = card.tiles.first().map_or(1, |t| t.len()) as u32;
        let tiles = d.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("3d tiles"),
            size: wgpu::Extent3d { width: card.side, height: card.side, depth_or_array_layers: (card.tiles.len() as u32).max(2) },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOUR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (layer, levels) in card.tiles.iter().enumerate() {
            for (level, texels) in levels.iter().enumerate() {
                let s = (card.side >> level).max(1);
                let rgba: Vec<u8> = texels.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect();
                d.queue.write_texture(
                    wgpu::TexelCopyTextureInfo { texture: &tiles, mip_level: level as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 }, aspect: wgpu::TextureAspect::All },
                    &rgba,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(s * 4), rows_per_image: Some(s) },
                    wgpu::Extent3d { width: s, height: s, depth_or_array_layers: 1 },
                );
            }
        }
        let tiles = tiles.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let compare = d.device.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let smooth = d.device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let bind = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let group = d.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipes.layout,
            entries: &[
                bind(0, self.uniform.as_entire_binding()),
                bind(1, wgpu::BindingResource::TextureView(&self.sun_map)),
                bind(2, wgpu::BindingResource::Sampler(&compare)),
                bind(3, wgpu::BindingResource::TextureView(&tiles)),
                bind(4, wgpu::BindingResource::Sampler(&smooth)),
            ],
        });
        Ok(Loaded { stamp, card, faces, lines, group })
    }
}

/// The card's side of one 3D view: kept from a picture to the next.
#[derive(Default)]
pub(crate) struct Painter(Option<Made>);

impl Painter {
    /// Draws `scene` seen by `cam`, `size` pixels, the objects `chosen` painted over in `colour`; the texture egui shows.
    pub(crate) fn draw(&mut self, scene: &Scene, stamp: u64, cam: &Camera, size: [u32; 2], chosen: &[Handle], colour: egui::Color32) -> Result<egui::TextureId, String> {
        let Some(device) = DEVICE.lock().ok().and_then(|d| d.clone()) else { return Err("No graphics card to draw with.".into()) };
        if self.0.as_ref().is_none_or(|m| m.d.number != device.number || m.sun_side != quality::shadow_side()) {
            self.0 = Some(Made::new(device));
        }
        let Some(m) = &mut self.0 else { return Err("No graphics card to draw with.".into()) };
        if m.loaded.as_ref().is_none_or(|l| l.stamp != stamp) {
            m.loaded = None;
            m.loaded = Some(m.load(scene, stamp)?);
        }
        let most = m.d.device.limits().max_texture_dimension_2d;
        let size = (size[0].clamp(1, most), size[1].clamp(1, most));
        if m.targets.as_ref().is_none_or(|t| t.size != size) {
            use wgpu::TextureUsages as U;
            let whole = |usage| {
                m.d.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("3d"),
                    size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: COLOUR,
                    usage,
                    view_formats: &[],
                })
            };
            let picture = whole(U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC);
            let before = whole(U::TEXTURE_BINDING | U::COPY_DST);
            let under = m.d.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &m.pipes.under_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&before.create_view(&Default::default())) }],
            });
            let t = Targets {
                size,
                msaa: texture(&m.d.device, size, COLOUR, SAMPLES, U::RENDER_ATTACHMENT),
                depth: texture(&m.d.device, size, DEPTH, SAMPLES, U::RENDER_ATTACHMENT),
                one: picture.create_view(&Default::default()),
                before,
                picture,
                under,
            };
            let mut renderer = m.d.renderer.write();
            match m.id {
                Some(id) => renderer.update_egui_texture_from_wgpu_texture(&m.d.device, &t.one, wgpu::FilterMode::Linear, id),
                None => m.id = Some(renderer.register_native_texture(&m.d.device, &t.one, wgpu::FilterMode::Linear)),
            }
            drop(renderer);
            m.targets = Some(t);
        }
        let (Some(l), Some(t), Some(id)) = (&m.loaded, &m.targets, m.id) else { return Err("The graphics card gave no picture.".into()) };

        let mut view = l.card.view(scene, cam, size.0, size.1);
        let ink = [colour.r(), colour.g(), colour.b(), 255].map(|c| f32::from(c) / 255.0);
        view.iter_mut().skip(VIEW_LEN - 4).zip(ink).for_each(|(v, c)| *v = c);
        let bytes: Vec<u8> = view.iter().flat_map(|v| v.to_le_bytes()).collect();
        m.d.queue.write_buffer(&m.uniform, 0, &bytes);
        let (faces_chosen, lines_chosen) = l.card.chosen(chosen);
        let index = |v: &[u32]| buffer(&m.d, &v.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>(), wgpu::BufferUsages::INDEX);
        let (face_index, line_index) = (index(&faces_chosen)?, index(&lines_chosen)?);

        let mut enc = m.d.device.create_command_encoder(&Default::default());
        let depth = |view, clear| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        };
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3d sun"),
                color_attachments: &[],
                depth_stencil_attachment: Some(depth(&m.sun_map, 1.0)),
                ..Default::default()
            });
            pass.set_pipeline(&m.pipes.shadow);
            pass.set_bind_group(0, &m.sun_group, &[]);
            pass.set_vertex_buffer(0, l.faces.slice(..));
            pass.draw(0..if quality::level() > quality::LOW { l.card.casting } else { 0 }, 0..1);
        }
        // Two passes: what colour 7 is written over must be read from a picture already made.
        let picture = |load| wgpu::RenderPassColorAttachment {
            view: &t.msaa,
            depth_slice: None,
            resolve_target: Some(&t.one),
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        };
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3d"),
                color_attachments: &[Some(picture(wgpu::LoadOp::Clear(wgpu::Color::BLACK)))],
                depth_stencil_attachment: Some(depth(&t.depth, 0.0)),
                ..Default::default()
            });
            pass.set_bind_group(0, &l.group, &[]);
            pass.set_pipeline(&m.pipes.sky);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&m.pipes.land);
            pass.draw(0..6, 0..1);
            pass.set_vertex_buffer(0, l.faces.slice(..));
            pass.set_pipeline(&m.pipes.faces);
            pass.draw(0..l.card.opaque, 0..1);
            pass.set_vertex_buffer(0, l.lines.slice(..));
            pass.set_pipeline(&m.pipes.edges);
            pass.draw(0..l.card.edges, 0..1);
            pass.set_pipeline(&m.pipes.lines);
            pass.draw(l.card.edges..l.card.inked, 0..1);
            pass.set_vertex_buffer(0, l.faces.slice(..));
            pass.set_pipeline(&m.pipes.glass);
            pass.draw(l.card.opaque..l.card.total, 0..1);
        }
        let whole = wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 };
        enc.copy_texture_to_texture(t.picture.as_image_copy(), t.before.as_image_copy(), whole);
        {
            let mut again = depth(&t.depth, 0.0);
            again.depth_ops = Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Discard });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3d over"),
                color_attachments: &[Some(picture(wgpu::LoadOp::Load))],
                depth_stencil_attachment: Some(again),
                ..Default::default()
            });
            pass.set_bind_group(0, &l.group, &[]);
            pass.set_bind_group(1, &t.under, &[]);
            pass.set_vertex_buffer(0, l.lines.slice(..));
            pass.set_pipeline(&m.pipes.ink);
            pass.draw(l.card.inked..l.card.ends, 0..1);
            if !lines_chosen.is_empty() {
                pass.set_pipeline(&m.pipes.chosen_lines);
                pass.set_index_buffer(line_index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..lines_chosen.len() as u32, 0, 0..1);
            }
            if !faces_chosen.is_empty() {
                pass.set_vertex_buffer(0, l.faces.slice(..));
                pass.set_pipeline(&m.pipes.chosen);
                pass.set_index_buffer(face_index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..faces_chosen.len() as u32, 0, 0..1);
            }
        }
        m.d.queue.submit([enc.finish()]);
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    /// The shader is valid, and translates for WebGL2 and Metal.
    #[test]
    fn the_shader_translates() {
        let module = naga::front::wgsl::parse_str(include_str!("gpu3d.wgsl")).unwrap();
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).unwrap();
        let options = naga::back::glsl::Options { version: naga::back::glsl::Version::new_gles(300), ..Default::default() };
        for entry in &module.entry_points {
            let pipeline = naga::back::glsl::PipelineOptions { shader_stage: entry.stage, entry_point: entry.name.clone(), multiview: None };
            let mut out = String::new();
            let policies = naga::proc::BoundsCheckPolicies::default();
            naga::back::glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, policies).and_then(|mut w| w.write().map(|_| ())).unwrap();
        }
        // `@invariant` came with Metal 2.1.
        let metal = naga::back::msl::Options { lang_version: (2, 1), ..Default::default() };
        naga::back::msl::write_string(&module, &info, &metal, &Default::default()).unwrap();
    }
}
