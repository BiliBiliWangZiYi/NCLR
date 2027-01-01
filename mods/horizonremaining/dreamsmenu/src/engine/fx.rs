// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The menu's render chain: moon shadow, sky, lit scene, bloom and the final grade.
//!
//! Every target keeps OpenGL's layout (row 0 is the bottom), as the shaders expect; only
//! `present` turns the picture the right way up.
use super::{fnr_dreams_camera::reversed, fnr_dreams_layout::Layout, fnr_dreams_model::{Figure, Paint}, fnr_dreams_mth as mth};
use glam::{Mat4, Vec3};
use mod_dreamsmenu::{figure, shaders};
use std::sync::Mutex;
use wgpu::util::DeviceExt;

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADOW_SIZE: u32 = 2048;
const LIGHT_SLOTS: usize = 12;
const GARLAND: [[f32; 3]; 4] = [[1.0, 0.22, 0.18], [1.0, 0.72, 0.25], [0.25, 0.45, 1.0], [0.3, 1.0, 0.4]];

/// Position, colour, texture place, light (block and sky, 0 to 240) and normal.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub color: [u8; 4],
    pub uv: [f32; 2],
    pub light: [i16; 2],
    pub normal: [i8; 4],
}

const VERTEX: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: 32,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4, 2 => Float32x2, 3 => Sint16x2, 4 => Snorm8x4],
};

/// Quads of one layer, with the texture they sample.
pub struct Mesh {
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub count: u32,
}

impl Mesh {
    /// `vertices` holds four corners a quad.
    pub fn quads(device: &wgpu::Device, vertices: &[Vertex]) -> Self {
        let quads = vertices.len() as u32 / 4;
        Self {
            vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("dreams mesh"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            indices: corners_of(device, quads),
            count: quads * 6,
        }
    }
}

/// The order quads' corners are drawn in, for at least so many. It is the same for every mesh,
/// so they share it.
fn corners_of(device: &wgpu::Device, quads: u32) -> wgpu::Buffer {
    static SHARED: Mutex<Option<(wgpu::Device, wgpu::Buffer, u32)>> = Mutex::new(None);
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, buffer, _)) = shared.as_ref().filter(|(on, _, most)| on == device && *most >= quads) {
        return buffer.clone();
    }
    let most = quads.max(4096).next_power_of_two();
    let indices: Vec<u32> = (0..most).flat_map(|q| [0, 1, 2, 2, 3, 0].map(|i| q * 4 + i)).collect();
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("dreams quads"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    *shared = Some((device.clone(), buffer.clone(), most));
    buffer
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Solid,
    Cutout,
    Translucent,
}

#[derive(Clone, Copy, PartialEq)]
enum Blend {
    Off,
    Over,
    Add,
    /// Over, and leaves the depth as it was.
    Veil,
    /// Turns what is there round, with no depth.
    Invert,
}

impl Blend {
    fn state(self) -> Option<wgpu::BlendState> {
        let one = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        match self {
            Self::Off => None,
            Self::Over | Self::Veil => Some(wgpu::BlendState::ALPHA_BLENDING),
            Self::Add => Some(wgpu::BlendState { color: one, alpha: one }),
            Self::Invert => Some(wgpu::BlendState {
                color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::OneMinusDst, dst_factor: wgpu::BlendFactor::Zero, ..one },
                alpha: one,
            }),
        }
    }
}

pub struct View {
    pub view: Mat4,
    /// In OpenGL clip space (`Camera::projection`).
    pub projection: Mat4,
    pub eye: Vec3,
    pub time: f32,
    /// 1 while the camera sits at the monitor.
    pub monitor: f32,
    /// 0 in the scene, 1 out in space.
    pub space: f32,
}

/// Values laid out by GLSL's std140 rules.
#[derive(Default)]
struct Std140(Vec<u8>);

impl Std140 {
    fn put(mut self, values: &[f32], align: usize) -> Self {
        self.0.resize(self.0.len().next_multiple_of(align), 0);
        self.0.extend_from_slice(bytemuck::cast_slice(values));
        self
    }
    fn mat(self, m: Mat4) -> Self {
        self.put(&m.to_cols_array(), 16)
    }
    fn vec3(self, v: [f32; 3]) -> Self {
        self.put(&v, 16)
    }
    fn vec4(self, v: [f32; 4]) -> Self {
        self.put(&v, 16)
    }
    fn vec2(self, v: [f32; 2]) -> Self {
        self.put(&v, 8)
    }
    fn float(self, v: f32) -> Self {
        self.put(&[v], 4)
    }
    fn group(mut self, device: &wgpu::Device, pipeline: &wgpu::RenderPipeline) -> wgpu::BindGroup {
        self.0.resize(self.0.len().next_multiple_of(16), 0);
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("dreams params"),
            contents: &self.0,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("dreams params"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        })
    }
}

struct Target {
    color: wgpu::TextureView,
    depth: Option<wgpu::TextureView>,
    size: [u32; 2],
}

impl Target {
    fn new(device: &wgpu::Device, label: &str, size: [u32; 2], depth: bool) -> Self {
        let size = size.map(|s| s.max(1));
        let make = |format| {
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[], texture_binding_view_dimension: None,
            });
            texture.create_view(&Default::default())
        };
        Self { color: make(COLOR), depth: depth.then(|| make(DEPTH)), size }
    }
    fn depth(&self) -> &wgpu::TextureView {
        self.depth.as_ref().expect("made with depth")
    }
}

struct Targets {
    scene: Target,
    near: [Target; 2],
    far: [Target; 2],
}

pub struct Fx {
    sky: wgpu::RenderPipeline,
    bright: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    scene: [wgpu::RenderPipeline; 3],
    shadow: [wgpu::RenderPipeline; 2],
    /// The player and the animals.
    figure: wgpu::RenderPipeline,
    /// A figure alone, on a page.
    portrait: wgpu::RenderPipeline,
    /// Colour added to the scene, hidden behind what is nearer.
    glow: wgpu::RenderPipeline,
    /// Darkens all drawn so far.
    veil: wgpu::RenderPipeline,
    invert: wgpu::RenderPipeline,
    linear: wgpu::Sampler,
    nearest: wgpu::Sampler,
    atlas: wgpu::Sampler,
    shadow_map: Target,
    targets: Option<Targets>,
}

impl Fx {
    /// `output` is the format of the picture `render` draws into.
    pub fn new(device: &wgpu::Device, output: wgpu::TextureFormat) -> Self {
        use wgpu::ShaderStages as Stage;
        let params = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("dreams params"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: Stage::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        // Each texture is followed by its sampler. `false` marks a depth texture.
        let textures = |first: u32, filtered: &[bool]| {
            let entries: Vec<_> = (first..)
                .step_by(2)
                .zip(filtered)
                .flat_map(|(at, &filterable)| {
                    let texture = wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    };
                    let kind = if filterable {
                        wgpu::SamplerBindingType::Filtering
                    } else {
                        wgpu::SamplerBindingType::NonFiltering
                    };
                    [(at, texture), (at + 1, wgpu::BindingType::Sampler(kind))].map(|(binding, ty)| {
                        wgpu::BindGroupLayoutEntry { binding, visibility: Stage::FRAGMENT, ty, count: None }
                    })
                })
                .collect();
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("dreams textures"),
                entries: &entries,
            })
        };
        let one = textures(1, &[true]);
        let lit = textures(1, &[true, false]);
        let caster = textures(0, &[true]);
        let final_pass = textures(1, &[true, false, false, true, true]);
        let pipeline = |name: &str, vs: &str, fs: &str, group1: Option<&wgpu::BindGroupLayout>, format, mesh: Option<(Option<wgpu::Face>, Blend)>| {
            let module = |source: &str| {
                device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(name),
                    source: wgpu::ShaderSource::Wgsl(source.to_string().into()),
                })
            };
            let groups: Vec<_> = [Some(&params), group1].into_iter().flatten().map(Some).collect();
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(name),
                bind_group_layouts: &groups,
                immediate_size: 0,
            });
            let (vs, fs) = (module(vs), module(fs));
            let buffers: &[_] = if mesh.is_some() { &[Some(VERTEX)] } else { &[] };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(name),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &vs, entry_point: Some("main"), compilation_options: Default::default(), buffers },
                primitive: wgpu::PrimitiveState {
                    // The upside-down targets turn every winding round.
                    front_face: wgpu::FrontFace::Cw,
                    cull_mode: mesh.and_then(|m| m.0),
                    ..Default::default()
                },
                depth_stencil: mesh.filter(|m| !matches!(m.1, Blend::Invert)).map(|_| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(mesh.is_none_or(|m| !matches!(m.1, Blend::Add | Blend::Veil))),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &fs,
                    entry_point: Some("main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: mesh.and_then(|m| m.1.state()),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let full = shaders::FULLSCREEN_VERT;
        let back = Some(wgpu::Face::Back);
        let (lit_vs, shadow_vs) = (shaders::SCENE_VERT, shaders::SHADOW_VERT);
        let sampler = |filter| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("dreams"),
                mag_filter: filter,
                min_filter: filter,
                ..Default::default()
            })
        };
        Self {
            sky: pipeline("dreams sky", full, shaders::SKY_FRAG, None, COLOR, None),
            bright: pipeline("dreams bright", full, shaders::BRIGHT_FRAG, Some(&one), COLOR, None),
            blur: pipeline("dreams blur", full, shaders::BLUR_FRAG, Some(&one), COLOR, None),
            composite: pipeline("dreams composite", shaders::PRESENT_VERT, shaders::COMPOSITE_FRAG, Some(&final_pass), output, None),
            scene: [
                pipeline("dreams solid", lit_vs, shaders::SCENE_SOLID_FRAG, Some(&lit), COLOR, Some((back, Blend::Off))),
                pipeline("dreams cutout", lit_vs, shaders::SCENE_CUTOUT_FRAG, Some(&lit), COLOR, Some((back, Blend::Off))),
                pipeline("dreams translucent", lit_vs, shaders::SCENE_TRANSLUCENT_FRAG, Some(&lit), COLOR, Some((back, Blend::Over))),
            ],
            shadow: [
                pipeline("dreams shadow", shadow_vs, shaders::SHADOW_SOLID_FRAG, Some(&caster), COLOR, Some((None, Blend::Off))),
                pipeline("dreams shadow cutout", shadow_vs, shaders::SHADOW_CUTOUT_FRAG, Some(&caster), COLOR, Some((None, Blend::Off))),
            ],
            figure: pipeline("dreams figure", figure::FIGURE_VERT, figure::FIGURE_FRAG, Some(&one), COLOR, Some((None, Blend::Over))),
            portrait: pipeline("dreams portrait", figure::FIGURE_VERT, figure::FIGURE_FRAG, Some(&one), output, Some((None, Blend::Over))),
            glow: pipeline("dreams glow", shaders::COLORED_VERT, shaders::COLORED_FRAG, None, COLOR, Some((None, Blend::Add))),
            veil: pipeline("dreams veil", shaders::COLORED_VERT, shaders::COLORED_FRAG, None, COLOR, Some((None, Blend::Veil))),
            invert: pipeline("dreams invert", shaders::COLORED_VERT, shaders::COLORED_FRAG, None, output, Some((None, Blend::Invert))),
            linear: sampler(wgpu::FilterMode::Linear),
            nearest: sampler(wgpu::FilterMode::Nearest),
            atlas: device.create_sampler(&wgpu::SamplerDescriptor { label: Some("dreams atlas"), ..Default::default() }),
            shadow_map: Target::new(device, "dreams shadow map", [SHADOW_SIZE; 2], true),
            targets: None,
        }
    }

    fn textures(&self, device: &wgpu::Device, pipeline: &wgpu::RenderPipeline, first: u32, views: &[(&wgpu::TextureView, &wgpu::Sampler)]) -> wgpu::BindGroup {
        let entries: Vec<_> = (first..)
            .step_by(2)
            .zip(views)
            .flat_map(|(at, (view, sampler))| {
                [
                    wgpu::BindGroupEntry { binding: at, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry { binding: at + 1, resource: wgpu::BindingResource::Sampler(sampler) },
                ]
            })
            .collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("dreams textures"),
            layout: &pipeline.get_bind_group_layout(1),
            entries: &entries,
        })
    }

    /// Draws a figure's layers alone, given in GUI pixels, into a picture that is clear elsewhere.
    pub fn portrait(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, to: &wgpu::TextureView, size: [f32; 2], layers: &[(Paint, Vec<Vertex>)], paints: &impl Fn(Paint) -> wgpu::TextureView) {
        let depth = Target::new(device, "dreams portrait", [to.texture().width(), to.texture().height()], true);
        let seen = reversed(Mat4::orthographic_rh_gl(0.0, size[0], 0.0, size[1], -1000.0, 1000.0));
        let params = Std140::default().mat(seen).vec4([1.0; 4]).float(0.0).group(device, &self.portrait);
        let layers: Vec<_> = layers
            .iter()
            .filter(|(_, vertices)| !vertices.is_empty())
            .map(|(paint, vertices)| (self.textures(device, &self.portrait, 1, &[(&paints(*paint), &self.atlas)]), Mesh::quads(device, vertices)))
            .collect();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("dreams portrait"),
            color_attachments: &[Some(color(to, Some(wgpu::Color::TRANSPARENT)))],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth.depth(),
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.portrait);
        pass.set_bind_group(0, &params, &[]);
        for (paint, mesh) in &layers {
            pass.set_bind_group(1, paint, &[]);
            draw(&mut pass, mesh);
        }
    }

    /// Draws the scene over all of `output`, `size` pixels big.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        output: &wgpu::TextureView,
        size: [u32; 2],
        room: &Layout,
        view: &View,
        atlas: &wgpu::TextureView,
        meshes: &[(Layer, &Mesh)],
        figures: &[Figure],
        paints: &impl Fn(Paint) -> wgpu::TextureView,
        glow: Option<&Mesh>,
        dim: f32,
        inverted: bool,
    ) {
        if self.targets.as_ref().is_none_or(|t| t.scene.size != size) {
            let part = |label, by| Target::new(device, label, size.map(|s| s / by), false);
            self.targets = Some(Targets {
                scene: Target::new(device, "dreams scene", size, true),
                near: [part("dreams bloom near", 2), part("dreams bloom near 2", 2)],
                far: [part("dreams bloom far", 8), part("dreams bloom far 2", 8)],
            });
        }
        let targets = self.targets.as_ref().expect("made above");
        let shadow = moon_shadow(room);
        let inverse = (view.projection * view.view).inverse();
        let key = Vec3::from(room.key_color).length_squared() > 1.0e-6;

        let figures: Vec<_> = figures
            .iter()
            .filter(|f| !f.vertices.is_empty())
            .map(|f| (f, Mesh::quads(device, &f.vertices), paints(f.paint)))
            .collect();

        let shadow_params = Std140::default().mat(shadow).group(device, &self.shadow[0]);
        {
            let mut pass = begin(encoder, "dreams shadow", &self.shadow_map, Some(wgpu::Color::WHITE), true);
            pass.set_bind_group(0, &shadow_params, &[]);
            for (layer, mesh) in meshes.iter().filter(|m| key && m.0 != Layer::Translucent) {
                let pipeline = &self.shadow[*layer as usize];
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, &self.textures(device, pipeline, 0, &[(atlas, &self.atlas)]), &[]);
                draw(&mut pass, mesh);
            }
            for (_, mesh, paint) in figures.iter().filter(|f| key && f.0.shadow) {
                let pipeline = &self.shadow[Layer::Cutout as usize];
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, &self.textures(device, pipeline, 0, &[(paint, &self.atlas)]), &[]);
                draw(&mut pass, mesh);
            }
        }

        let [zx, zy, zz] = room.sky_zenith;
        let moon = room.moon_dir;
        let sky = Std140::default()
            .mat(inverse)
            .vec4([moon[0], moon[1], moon[2], view.time])
            .float(view.space)
            .vec3(room.sky_horizon)
            .vec4([zx, zy, zz, room.sky_day])
            .float(room.sky_aurora)
            .float(if room.moon_visible { 1.0 } else { 0.0 })
            .group(device, &self.sky);
        {
            let mut pass = begin(encoder, "dreams sky", &targets.scene, Some(wgpu::Color::BLACK), false);
            pass.set_pipeline(&self.sky);
            pass.set_bind_group(0, &sky, &[]);
            pass.draw(0..3, 0..1);
        }

        let seen = reversed(view.projection) * view.view;
        let glow_params = Std140::default().mat(seen).group(device, &self.glow);
        let figures: Vec<_> = figures
            .iter()
            .map(|(figure, mesh, paint)| {
                let shaded = if figure.shaded { 1.0 } else { 0.0 };
                // Whether a veil darkens it; the snow is last.
                let when = match figure.paint {
                    Paint::Snow => None,
                    paint => Some(matches!(paint, Paint::Monitor | Paint::Wolf | Paint::Collar | Paint::Fox | Paint::FoxSleep)),
                };
                let params = Std140::default().mat(seen).vec4(figure.color).float(shaded).group(device, &self.figure);
                let sampler = if figure.paint == Paint::Monitor { &self.linear } else { &self.atlas };
                (params, self.textures(device, &self.figure, 1, &[(paint, sampler)]), mesh, when)
            })
            .collect();
        let sheet = |color: [u8; 4], pipeline: &wgpu::RenderPipeline| {
            let corner = |x: f32, y: f32| Vertex { pos: [x, y, 1.0], color, ..bytemuck::Zeroable::zeroed() };
            let corners = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
            (Std140::default().mat(Mat4::IDENTITY).group(device, pipeline), Mesh::quads(device, &corners))
        };
        let veil = (dim > 0.002).then(|| sheet([0, 0, 0, (dim * 255.0).round() as u8], &self.veil));
        let invert = inverted.then(|| sheet([255; 4], &self.invert));
        let lit = lit_params(room, view, shadow).group(device, &self.scene[0]);
        {
            let mut pass = begin(encoder, "dreams scene", &targets.scene, None, true);
            let draw_figures = |pass: &mut wgpu::RenderPass<'_>, behind: Option<bool>| {
                pass.set_pipeline(&self.figure);
                for (params, paint, mesh, _) in figures.iter().filter(|f| f.3 == behind) {
                    pass.set_bind_group(0, params, &[]);
                    pass.set_bind_group(1, paint, &[]);
                    draw(pass, mesh);
                }
            };
            for wanted in [Layer::Solid, Layer::Cutout, Layer::Translucent] {
                if wanted == Layer::Translucent {
                    draw_figures(&mut pass, Some(true));
                    if let Some((params, mesh)) = &veil {
                        pass.set_pipeline(&self.veil);
                        pass.set_bind_group(0, params, &[]);
                        draw(&mut pass, mesh);
                    }
                    draw_figures(&mut pass, Some(false));
                }
                pass.set_bind_group(0, &lit, &[]);
                let pipeline = &self.scene[wanted as usize];
                let group = self.textures(device, pipeline, 1, &[(atlas, &self.atlas), (self.shadow_map.depth(), &self.nearest)]);
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, &group, &[]);
                for (_, mesh) in meshes.iter().filter(|m| m.0 == wanted) {
                    draw(&mut pass, mesh);
                }
            }
            draw_figures(&mut pass, None);
            if let Some(mesh) = glow {
                pass.set_pipeline(&self.glow);
                pass.set_bind_group(0, &glow_params, &[]);
                draw(&mut pass, mesh);
            }
        }

        let quad = |encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, params: Std140, from: &Target, to: &Target| {
            let params = params.group(device, pipeline);
            let source = self.textures(device, pipeline, 1, &[(&from.color, &self.linear)]);
            let mut pass = begin(encoder, "dreams bloom", to, Some(wgpu::Color::BLACK), false);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &params, &[]);
            pass.set_bind_group(1, &source, &[]);
            pass.draw(0..3, 0..1);
        };
        for (from, [to, scratch], threshold) in [(&targets.scene, &targets.near, 0.85), (&targets.near[0], &targets.far, 0.0)] {
            quad(encoder, &self.bright, Std140::default().float(threshold), from, to);
            let [w, h] = to.size.map(|s| 1.0 / s as f32);
            quad(encoder, &self.blur, Std140::default().vec2([w, 0.0]), to, scratch);
            quad(encoder, &self.blur, Std140::default().vec2([0.0, h]), scratch, to);
        }

        let max = room.room_max;
        let grade = Std140::default()
            .mat(inverse)
            .mat(shadow)
            .vec3(view.eye.into())
            .vec3(moon)
            .vec3(room.shaft_color)
            .vec3(room.room_min)
            .vec4([max[0], max[1], max[2], view.time % 1000.0])
            .float(view.monitor)
            .float(mth::lerp(view.space, room.exposure, 1.35))
            .float(room.shaft_strength)
            .vec3(room.fog_color)
            .vec2([room.fog_start, room.fog_end])
            .float(1.0 - view.space)
            .float(mth::lerp(view.space, room.bloom_strength, 1.0))
            .float(mth::lerp(view.space, room.vignette, 0.7))
            .group(device, &self.composite);
        let sources = self.textures(
            device,
            &self.composite,
            1,
            &[
                (&targets.scene.color, &self.linear),
                (targets.scene.depth(), &self.nearest),
                (self.shadow_map.depth(), &self.nearest),
                (&targets.near[0].color, &self.linear),
                (&targets.far[0].color, &self.linear),
            ],
        );
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("dreams composite"),
            color_attachments: &[Some(color(output, Some(wgpu::Color::BLACK)))],
            ..Default::default()
        });
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(0, &grade, &[]);
        pass.set_bind_group(1, &sources, &[]);
        pass.draw(0..3, 0..1);
        if let Some((params, mesh)) = &invert {
            pass.set_pipeline(&self.invert);
            pass.set_bind_group(0, params, &[]);
            draw(&mut pass, mesh);
        }
    }
}

fn color(view: &wgpu::TextureView, clear: Option<wgpu::Color>) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear),
            store: wgpu::StoreOp::Store,
        },
    }
}

/// A pass over `target`; depth starts at 0, the far end.
fn begin<'e>(encoder: &'e mut wgpu::CommandEncoder, label: &str, target: &Target, clear: Option<wgpu::Color>, depth: bool) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(color(&target.color, clear))],
        depth_stencil_attachment: depth.then(|| wgpu::RenderPassDepthStencilAttachment {
            view: target.depth(),
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

fn draw(pass: &mut wgpu::RenderPass<'_>, mesh: &Mesh) {
    pass.set_vertex_buffer(0, mesh.vertices.slice(..));
    pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..mesh.count, 0, 0..1);
}

/// The moon's (or sun's) view of the scene.
pub fn moon_shadow(room: &Layout) -> Mat4 {
    let e = room.shadow_extent;
    let distance = (e + 16.0).max(25.0);
    let center = (Vec3::from(room.room_min) + Vec3::from(room.room_max)) * 0.5;
    let view = Mat4::look_at_rh(room.moon() * distance + center, center, Vec3::Y);
    reversed(Mat4::orthographic_rh_gl(-e, e, -e, e, 1.0, (distance + e + 10.0).max(50.0))) * view
}

fn lit_params(room: &Layout, view: &View, shadow: Mat4) -> Std140 {
    let time = view.time;
    let mut pos = [[0.0f32; 4]; LIGHT_SLOTS];
    let mut col = [[0.0f32; 4]; LIGHT_SLOTS];
    for (i, light) in room.lights.iter().take(LIGHT_SLOTS).enumerate() {
        let n = i as f32;
        let flame = 0.07 * mth::sin(time * 7.3 + n * 1.7)
            + 0.05 * mth::sin(time * 13.1 + n * 3.1)
            + 0.03 * mth::sin(time * 23.7 + n * 0.6);
        let mut intensity = light.intensity * (1.0 + light.flicker * flame);
        let mut rgb = [light.r, light.g, light.b];
        if light.cycle < 0.0 && light.b > light.r {
            intensity *= 0.45 + 0.85 * view.monitor;
        }
        if light.cycle >= 0.0 {
            let k = time * 0.35 + light.cycle;
            let c0 = k.floor() as i32;
            let f = k - c0 as f32;
            let f = f * f * (3.0 - 2.0 * f);
            let at = |c: i32| GARLAND[c.rem_euclid(GARLAND.len() as i32) as usize];
            let (a, b) = (at(c0), at(c0 + 1));
            rgb = std::array::from_fn(|c| mth::lerp(f, a[c], b[c]));
            intensity *= 0.75 + 0.25 * mth::sin(time * 3.1 + light.cycle * 5.0);
        }
        pos[i] = [light.pos[0], light.pos[1], light.pos[2], intensity];
        col[i] = [rgb[0], rgb[1], rgb[2], light.falloff];
    }
    let params = Std140::default()
        .mat(view.view)
        .mat(reversed(view.projection))
        .mat(shadow)
        .vec3(room.moon_dir)
        .vec3(room.key_color)
        .vec3(room.ambient_color)
        .vec3(room.block_light_color);
    pos.into_iter().chain(col).fold(params, Std140::vec4)
}
