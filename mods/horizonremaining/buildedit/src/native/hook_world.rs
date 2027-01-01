// Parts of this file (the setup of the pipelines and buffers) follow the Horizon port of Litematica.
// Copyright (C) masa, sakura-ryoko and the authors of the Horizon port. Those parts are under the
// GNU Lesser General Public License, version 3 only (SPDX: LGPL-3.0-only); see LICENSE and NOTICE.

// For Horizon: see the manifest. The selection and lines in the world, over the finished picture and
// against its depth. A helper is one function, so what it needs is inside it.
fn buildedit_world(world: &mut WorldDrawn<'_>) {
    use mod_buildedit::api::{Line, Pixels};
    use mod_buildedit::editor::{OVERLAY, camera};
    use mod_buildedit::gizmo::shapes;
    use mod_buildedit::world::mesh::Quad;
    use std::sync::{Arc, Mutex, Weak};

    const SHADER: &str = "
struct At { view_proj: mat4x4<f32>, cell: vec4<i32>, part: vec4<f32>, sizes: vec4<f32>, color: vec4<f32> }
@group(0) @binding(0) var<uniform> at: At;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var ghosts: texture_depth_2d;
struct Face { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) @interpolate(flat) tone: f32 }
// In pixels: how far across the line, how far on from its start, its length and half its width.
struct Edge { @builtin(position) clip: vec4<f32>, @location(0) @interpolate(flat) color: vec4<f32>, @location(1) @interpolate(linear) place: vec2<f32>, @location(2) @interpolate(flat) size: vec3<f32> }

// `cell.w`: 1 for an outline, 2 for lines between the blocks.
@vertex fn vs_face(@builtin(vertex_index) n: u32, @location(0) block: vec3<i32>, @location(1) shape: u32) -> Face {
    let face = shape & 7u;
    let uv = vec2(f32(n & 1u), f32(n >> 1u)) * vec2(f32((shape >> 3u & 15u) + 1u), f32((shape >> 7u & 15u) + 1u));
    let up = (face & 1u) == 1u;
    let out = select(-0.003, 1.003, up);
    var corner = vec3(out, uv.y, uv.x);
    if face < 2u { corner = vec3(uv.x, out, uv.y); } else if face < 4u { corner = vec3(uv, out); }
    var p = vec3<f32>(block - at.cell.xyz) - at.part.xyz + corner;
    // Half a pixel over its sides, so that no crack between two of them gets an outline.
    let over = vec2<f32>(vec2(n & 1u, n >> 1u) * 2u) - 1.0;
    let side = over * (0.004 + length(p) * 0.0006);
    p += select(select(vec3(0.0, side.y, side.x), vec3(side, 0.0), face < 4u), vec3(side.x, 0.0, side.y), face < 2u);
    let plane = select(select(p.x, p.z, face < 4u), p.y, face < 2u);
    // Only the sides towards the eye: one even layer over what is behind.
    if (plane > 0.0) == up { return Face(vec4(0.0, 0.0, -1.0, 1.0), uv, 0.0); }
    return Face(at.view_proj * vec4(p, 1.0), uv, select(select(0.7, 0.85, face < 4u), select(0.6, 1.0, up), face < 2u));
}
fn hidden(clip: vec4<f32>) -> bool {
    var there = textureLoad(depth, vec2<i32>(clip.xy * at.sizes.zw / at.sizes.xy), 0);
    // Blocks not placed yet hide too, if there are any.
    if at.part.w > 0.0 { there = max(there, textureLoad(ghosts, vec2<i32>(clip.xy), 0)); }
    let slope = max(abs(dpdx(clip.z)), abs(dpdy(clip.z)));
    return clip.z + slope + clip.z * 2e-4 < there;
}
// The nearest side at each place, how strong its colour is, whether blocks hide it, and whether it
// has an outline; `fs_flat` lays that over the world.
struct Flat { @location(0) color: vec4<f32>, @location(1) state: vec2<f32> }
@fragment fn fs_face(in: Face) -> Flat {
    let wide = fwidth(in.uv);
    let near = min(fract(in.uv), 1.0 - fract(in.uv)) / max(wide, vec2(1e-6));
    // Fading where they would be closer than a few pixels.
    let grid = (1.0 - smoothstep(0.5, 1.5, min(near.x, near.y))) * clamp(0.25 / max(wide.x, wide.y) - 0.5, 0.0, 1.0) * f32(at.cell.w >> 1u & 1);
    let state = vec2(select(1.0, 0.5, hidden(in.clip)), f32(at.cell.w & 1));
    return Flat(vec4(at.color.rgb, min(at.color.a * in.tone * mix(1.0, 3.5, grid), 1.0)), state);
}
@group(1) @binding(2) var flat_color: texture_2d<f32>;
@group(1) @binding(3) var flat_state: texture_2d<f32>;
@vertex fn vs_flat(@builtin(vertex_index) n: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(n & 1u) * 4.0 - 1.0, f32(n >> 1u) * 4.0 - 1.0, 0.5, 1.0);
}
@fragment fn fs_flat(@builtin(position) clip: vec4<f32>) -> @location(0) vec4<f32> {
    let last = vec2<i32>(at.sizes.xy) - 1;
    let here = vec2<i32>(clip.xy);
    let color = textureLoad(flat_color, here, 0);
    let state = textureLoad(flat_state, here, 0).xy;
    let fill = color.a * select(0.45, 1.0, state.x > 0.75) * f32(state.x > 0.0);
    // Away from any edge, which most of it is, there is only the fill.
    let wide = max(at.sizes.y / 900.0 * 1.25, 1.25) + 0.5;
    var edge = false;
    for (var i = 0; i < 8; i++) {
        let turn = f32(i) * 0.785398;
        let s = textureLoad(flat_state, clamp(vec2<i32>(floor(clip.xy + vec2(cos(turn), sin(turn)) * wide)), vec2(0), last), 0).xy;
        edge = edge || any(abs(s - state) > vec2(0.004));
    }
    if !edge && fill <= 0.0 { discard; }
    if !edge && state.y > 0.996 { return vec4(color.rgb, fill); }
    // The outline runs where a round window on the picture is half in and half out.
    let reach = max(at.sizes.y / 900.0 * 1.25, 1.25);
    var inside = 0.0;
    var seen = 0.0;
    var tint = vec3(0.0);
    for (var i = 0; i < 20; i++) {
        let turn = f32(i) * 2.399963;
        let p = clamp(vec2<i32>(floor(clip.xy + vec2(cos(turn), sin(turn)) * reach * sqrt((f32(i) + 0.5) / 20.0))), vec2(0), last);
        let s = textureLoad(flat_state, p, 0).xy;
        let on = f32(s.x > 0.0) * s.y;
        inside += on / 20.0;
        seen += on * s.x / 20.0;
        tint += on * textureLoad(flat_color, p, 0).rgb / 20.0;
    }
    if fill + inside <= 0.0 { discard; }
    let line = clamp((1.0 - abs(inside * 2.0 - 1.0)) * 1.7, 0.0, 1.0) * mix(0.3, 0.95, clamp(seen / max(inside, 1e-3) * 2.0 - 1.0, 0.0, 1.0));
    let alpha = line + fill * (1.0 - line);
    return vec4((mix(tint / max(inside, 1e-3), vec3(1.0), 0.8) * line + color.rgb * fill * (1.0 - line)) / max(alpha, 1e-4), alpha);
}
@vertex fn vs_line(@builtin(vertex_index) n: u32, @location(0) start: vec3<f32>, @location(1) end: vec3<f32>,
    @location(2) color: vec4<f32>, @location(3) width: f32) -> Edge {
    var a = at.view_proj * vec4(start, 1.0);
    var b = at.view_proj * vec4(end, 1.0);
    // Cut at the near side, so an end behind the camera does not turn over.
    let near = 0.02;
    if a.w < near && b.w < near { return Edge(vec4(0.0, 0.0, -1.0, 1.0), color, vec2(0.0), vec3(0.0)); }
    if a.w < near { a = mix(a, b, (near - a.w) / (b.w - a.w)); }
    if b.w < near { b = mix(b, a, (near - b.w) / (a.w - b.w)); }
    let on = (b.xy / b.w - a.xy / a.w) * at.sizes.xy * 0.5;
    let long = length(on);
    let way = select(vec2(1.0, 0.0), on / long, long > 1e-3);
    // Room for the soft edge, and for round ends.
    let half = max(abs(width) * 0.5, 0.5);
    let room = half + 1.0;
    let last = n >= 2u;
    let side = select(-room, room, (n & 1u) == 1u);
    var p = select(a, b, last);
    p += vec4((vec2(-way.y, way.x) * side + way * select(-room, room, last)) * 2.0 / at.sizes.xy * p.w, 0.0, 0.0);
    let thin = min(abs(width), 1.0);
    return Edge(p, vec4(color.rgb, color.a * thin), vec2(side, select(-room, long + room, last)), vec3(long, half, select(0.0, 1.0, width < 0.0)));
}
@fragment fn fs_line(in: Edge) -> @location(0) vec4<f32> {
    let dim = select(1.0, mix(0.35, 1.0, in.size.z), hidden(in.clip));
    let alpha = in.color.a * dim;
    // How far past an end. Lines nothing shines through end round, so that those that meet have no
    // gap; others end straight, so that they do not lie on each other there.
    let past = max(-in.place.y, in.place.y - in.size.x);
    let capped = in.size.y + 0.5 - length(vec2(in.place.x, max(past, 0.0)));
    let cut = min(in.size.y + 0.5 - abs(in.place.x), 0.5 - past);
    let cover = clamp(select(cut, capped, alpha > 0.99), 0.0, 1.0);
    if cover <= 0.0 { discard; }
    return vec4(in.color.rgb, alpha * cover);
}
struct Part { @builtin(position) clip: vec4<f32>, @location(0) @interpolate(linear) color: vec4<f32> }
@vertex fn vs_shape(@location(0) p: vec2<f32>, @location(1) color: vec4<f32>) -> Part { return Part(vec4(p, 0.5, 1.0), color); }
@fragment fn fs_shape(in: Part) -> @location(0) vec4<f32> { return in.color; }
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var even: sampler;
struct Shown { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) opacity: f32 }
@vertex fn vs_picture(@builtin(vertex_index) n: u32, @location(0) start: vec3<f32>, @location(1) right: vec3<f32>, @location(2) up: vec3<f32>, @location(3) opacity: f32) -> Shown {
    let uv = vec2(f32(n & 1u), f32(n >> 1u));
    return Shown(at.view_proj * vec4(start + right * uv.x + up * uv.y, 1.0), vec2(uv.x, 1.0 - uv.y), opacity);
}
@fragment fn fs_picture(in: Shown) -> @location(0) vec4<f32> {
    let color = textureSample(picture, even, in.uv);
    return vec4(color.rgb, color.a * in.opacity * select(1.0, 0.0, hidden(in.clip)));
}
";

    /// The sides of selections and regions before they are laid over the world, as large as it.
    struct Flat {
        size: [u32; 2],
        color: wgpu::TextureView,
        state: wgpu::TextureView,
        depth: wgpu::TextureView,
        group: wgpu::BindGroup,
    }
    struct Gpu {
        device: wgpu::Device,
        format: wgpu::TextureFormat,
        layout: wgpu::BindGroupLayout,
        at: (wgpu::Buffer, u64),
        faces: wgpu::RenderPipeline,
        lines: wgpu::RenderPipeline,
        shapes: wgpu::RenderPipeline,
        selection: Option<(u64, wgpu::Buffer, u32, Ends)>,
        /// The regions' faces by the address of their list.
        regions: Vec<(Weak<Vec<Quad>>, wgpu::Buffer, u32, Ends)>,
        pictures: wgpu::RenderPipeline,
        picture: wgpu::BindGroupLayout,
        shown: Vec<(Weak<Pixels>, wgpu::BindGroup)>,
        lay: wgpu::RenderPipeline,
        flat_layout: wgpu::BindGroupLayout,
        flat: Option<Flat>,
    }
    /// The lowest and the highest corner of a list of faces.
    type Ends = [[i32; 3]; 2];
    fn ends(quads: &[Quad]) -> Ends {
        // A face is 16 blocks long at most.
        quads.iter().fold([[i32::MAX; 3], [i32::MIN; 3]], |[a, b], q| [std::array::from_fn(|i| a[i].min(q.at[i])), std::array::from_fn(|i| b[i].max(q.at[i].saturating_add(16)))])
    }
    /// The part of the screen, from 0 to 1, that boxes `by` blocks from the eye take; None is all of it.
    fn covered(boxes: impl Iterator<Item = [[f64; 3]; 2]>, view: &[f32; 16]) -> Option<[f32; 4]> {
        let mut out = [1.0f32, 1.0, 0.0, 0.0];
        for ends in boxes {
            for n in 0..8 {
                let p: [f32; 3] = std::array::from_fn(|i| ends[n >> i & 1][i] as f32);
                let c = |row: usize| view[row] * p[0] + view[4 + row] * p[1] + view[8 + row] * p[2] + view[12 + row];
                if c(3) < 0.05 {
                    return None;
                }
                let (x, y) = (c(0) / c(3) * 0.5 + 0.5, 0.5 - c(1) / c(3) * 0.5);
                out = [out[0].min(x), out[1].min(y), out[2].max(x), out[3].max(y)];
            }
        }
        Some(out)
    }
    static GPU: Mutex<Option<Gpu>> = Mutex::new(None);

    /// Room for `n` settings, 256 bytes each.
    fn uniforms(device: &wgpu::Device, n: u64) -> (wgpu::Buffer, u64) {
        (device.create_buffer(&wgpu::BufferDescriptor { label: Some("BuildEdit"), size: n * 256, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }), n)
    }
    fn gpu(device: &wgpu::Device, format: wgpu::TextureFormat) -> Gpu {
        let label = Some("BuildEdit");
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label, source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });
        let pipelines = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label, bind_group_layouts: &[Some(&layout)], ..Default::default() });
        let field = |shader_location: u32, offset: u64, format: wgpu::VertexFormat| wgpu::VertexAttribute { format, offset, shader_location };
        let picture = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let flat_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label,
            entries: &[2, 3].map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }),
        });
        let with_flat = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label, bind_group_layouts: &[Some(&layout), Some(&flat_layout)], ..Default::default() });
        let with_picture = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label, bind_group_layouts: &[Some(&layout), Some(&picture)], ..Default::default() });
        let make = |pipelines: &wgpu::PipelineLayout, vertex: &str, fragment: &str, stride: u64, attributes: &[wgpu::VertexAttribute]| {
            // Handles come as triangles, the rest as one square for each.
            let (step_mode, topology) = if ["vs_shape", "vs_flat"].contains(&vertex) { (wgpu::VertexStepMode::Vertex, wgpu::PrimitiveTopology::TriangleList) } else { (wgpu::VertexStepMode::Instance, wgpu::PrimitiveTopology::TriangleStrip) };
            let corners = [Some(wgpu::VertexBufferLayout { array_stride: stride, step_mode, attributes })];
            let faces = vertex == "vs_face";
            let to = |format, blend| Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL });
            let world = [to(format, Some(wgpu::BlendState::ALPHA_BLENDING))];
            let own = [to(wgpu::TextureFormat::Rgba8Unorm, None), to(wgpu::TextureFormat::Rg8Unorm, None)];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label,
                layout: Some(pipelines),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: if stride > 0 { &corners } else { &[] },
                },
                primitive: wgpu::PrimitiveState { topology, ..Default::default() },
                depth_stencil: faces.then(|| wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: if faces { &own } else { &world },
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::VertexFormat::{Float32, Float32x2, Float32x3, Sint32x3, Uint32, Unorm8x4};
        Gpu {
            device: device.clone(),
            format,
            faces: make(&pipelines, "vs_face", "fs_face", 16, &[field(0, 0, Sint32x3), field(1, 12, Uint32)]),
            lines: make(&pipelines, "vs_line", "fs_line", 32, &[field(0, 0, Float32x3), field(1, 12, Float32x3), field(2, 24, Unorm8x4), field(3, 28, Float32)]),
            shapes: make(&pipelines, "vs_shape", "fs_shape", shapes::CORNER as u64, &[field(0, 0, Float32x2), field(1, 8, Unorm8x4)]),
            pictures: make(&with_picture, "vs_picture", "fs_picture", 40, &[field(0, 0, Float32x3), field(1, 12, Float32x3), field(2, 24, Float32x3), field(3, 36, Float32)]),
            lay: make(&with_flat, "vs_flat", "fs_flat", 0, &[]),
            flat_layout,
            flat: None,
            picture,
            shown: Vec::new(),
            at: uniforms(device, 1),
            layout,
            selection: None,
            regions: Vec::new(),
        }
    }

    fn flat(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, size: [u32; 2]) -> Flat {
        let view = |format| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("BuildEdit"),
                size: wgpu::Extent3d { width: size[0].max(1), height: size[1].max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            texture.create_view(&Default::default())
        };
        let (color, state, depth) = (view(wgpu::TextureFormat::Rgba8Unorm), view(wgpu::TextureFormat::Rg8Unorm), view(wgpu::TextureFormat::Depth32Float));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("BuildEdit"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&color) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&state) },
            ],
        });
        Flat { size, color, state, depth, group }
    }

    fn buffer(device: &wgpu::Device, bytes: &[u8]) -> wgpu::Buffer {
        let b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("BuildEdit"), size: bytes.len() as u64, usage: wgpu::BufferUsages::VERTEX, mapped_at_creation: true });
        if let Ok(mut view) = b.slice(..).get_mapped_range_mut() {
            view.copy_from_slice(bytes);
        }
        b.unmap();
        b
    }
    fn quad(q: &Quad) -> [u8; 16] {
        let mut out = [0; 16];
        for (i, v) in q.at.iter().enumerate() {
            out[i * 4..][..4].copy_from_slice(&v.to_le_bytes());
        }
        out[12..].copy_from_slice(&q.shape.to_le_bytes());
        out
    }
    fn image(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout, p: &Pixels) -> wgpu::BindGroup {
        let extent = |s: [u32; 2]| wgpu::Extent3d { width: s[0], height: s[1], depth_or_array_layers: 1 };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("BuildEdit"),
            size: extent(p.size()),
            mip_level_count: p.levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (i, (size, rgba)) in p.levels.iter().enumerate() {
            let to = wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: i as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All };
            queue.write_texture(to, rgba, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * 4), rows_per_image: None }, extent(*size));
        }
        let even = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::MipmapFilterMode::Linear, ..Default::default() });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("BuildEdit"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&even) },
            ],
        })
    }
    fn line(l: &Line, camera: [f64; 3]) -> [u8; 32] {
        let mut out = [0; 32];
        for i in 0..3 {
            out[i * 4..][..4].copy_from_slice(&((l.from[i] - camera[i]) as f32).to_le_bytes());
            out[12 + i * 4..][..4].copy_from_slice(&((l.to[i] - camera[i]) as f32).to_le_bytes());
        }
        out[24..28].copy_from_slice(&l.rgba);
        out[28..].copy_from_slice(&l.width.to_le_bytes());
        out
    }

    camera::drawn(world.view_proj.to_cols_array(), world.camera.to_array());
    let Some(overlay) = OVERLAY.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    if overlay.selection.is_empty() && overlay.lines.is_empty() && overlay.regions.is_empty() && overlay.pictures.is_empty() && overlay.shapes.is_empty() {
        return;
    }
    let device = world.device;
    let mut slot = GPU.lock().unwrap_or_else(|e| e.into_inner());
    if !slot.as_ref().is_some_and(|g| g.device == *device && g.format == world.color_format) {
        *slot = Some(gpu(device, world.color_format));
    }
    let Some(g) = slot.as_mut() else { return };
    let eye = world.camera.to_array();
    if g.selection.as_ref().is_none_or(|s| s.0 != overlay.selection_version) {
        let bytes: Vec<u8> = overlay.selection.iter().flat_map(quad).collect();
        g.selection = (!bytes.is_empty()).then(|| (overlay.selection_version, buffer(device, &bytes), overlay.selection.len() as u32, ends(&overlay.selection)));
    }
    g.regions.retain(|r| r.0.strong_count() > 0);
    for r in overlay.regions.iter().filter(|r| !r.quads.is_empty()) {
        if !g.regions.iter().any(|k| std::ptr::eq(k.0.as_ptr(), Arc::as_ptr(&r.quads))) {
            let bytes: Vec<u8> = r.quads.iter().flat_map(quad).collect();
            g.regions.push((Arc::downgrade(&r.quads), buffer(device, &bytes), r.quads.len() as u32, ends(&r.quads)));
        }
    }
    g.shown.retain(|s| s.0.strong_count() > 0);
    let ghosts = mod_buildedit::world::ghosts::DEPTH.lock().unwrap_or_else(|e| e.into_inner());
    let ghosts = ghosts.as_ref().and_then(|d| d.downcast_ref::<wgpu::TextureView>());
    let mut corners = Vec::with_capacity(overlay.pictures.len() * 40);
    for p in &overlay.pictures {
        if !g.shown.iter().any(|k| std::ptr::eq(k.0.as_ptr(), Arc::as_ptr(&p.pixels))) {
            g.shown.push((Arc::downgrade(&p.pixels), image(device, world.queue, &g.picture, &p.pixels)));
        }
        for v in (0..3).map(|i| p.at[i] - eye[i]).chain(p.right).chain(p.up).chain([f64::from(p.opacity)]) {
            corners.extend((v as f32).to_le_bytes());
        }
    }
    let corners = (!corners.is_empty()).then(|| buffer(device, &corners));
    // The selection's settings, then each region's.
    let mut at = Vec::with_capacity(256 * (1 + overlay.regions.len()));
    let selected = i32::from(overlay.outlined) | i32::from(overlay.grid) << 1;
    for (by, rgba, how) in std::iter::once(([0; 3], [61, 127, 217, 46], selected)).chain(overlay.regions.iter().map(|r| (r.at, r.rgba, 1))) {
        let start = at.len();
        world.view_proj.to_cols_array().iter().for_each(|v| at.extend(v.to_le_bytes()));
        (0..3).for_each(|i| at.extend((eye[i].floor() as i32 - by[i]).to_le_bytes()));
        at.extend(how.to_le_bytes());
        eye.iter().for_each(|v| at.extend(((v - v.floor()) as f32).to_le_bytes()));
        at.extend(f32::from(u8::from(ghosts.is_some())).to_le_bytes());
        [world.size[0], world.size[1], world.depth_size[0], world.depth_size[1]].iter().for_each(|v| at.extend((*v as f32).to_le_bytes()));
        rgba.iter().for_each(|v| at.extend((*v as f32 / 255.0).to_le_bytes()));
        at.resize(start + 256, 0);
    }
    let slots = at.len() as u64 / 256;
    if g.at.1 < slots {
        g.at = uniforms(device, slots.next_power_of_two());
    }
    world.queue.write_buffer(&g.at.0, 0, &at);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("BuildEdit"),
        layout: &g.layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &g.at.0, offset: 0, size: std::num::NonZeroU64::new(128) }) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(world.depth) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(ghosts.unwrap_or(world.depth)) },
        ],
    });
    let lines: Vec<u8> = overlay.lines.iter().flat_map(|l| line(l, eye)).collect();
    let lines = (!lines.is_empty()).then(|| buffer(device, &lines));
    let handles = if overlay.shapes.is_empty() { Vec::new() } else { shapes::paint(&overlay.shapes, world.view_proj.to_cols_array(), eye, [f64::from(world.size[0]), f64::from(world.size[1])]) };
    let handles = (!handles.is_empty()).then(|| (buffer(device, &handles), (handles.len() / shapes::CORNER) as u32));
    let faces = g.selection.is_some() || overlay.regions.iter().any(|r| !r.quads.is_empty());
    if faces {
        let size = [world.size[0], world.size[1]];
        if g.flat.as_ref().is_none_or(|f| f.size != size) {
            g.flat = Some(flat(device, &g.flat_layout, size));
        }
    }
    let flat = g.flat.as_ref().filter(|_| faces);
    // Only the part of the screen with faces is laid over the world.
    let part = flat.and_then(|_| {
        let own = g.selection.iter().map(|s| (s.3, [0; 3]));
        let more = overlay.regions.iter().filter_map(|r| Some((g.regions.iter().find(|k| std::ptr::eq(k.0.as_ptr(), Arc::as_ptr(&r.quads)))?.3, r.at)));
        covered(own.chain(more).map(|(e, by)| e.map(|p| std::array::from_fn(|i| f64::from(p[i]) + f64::from(by[i]) - eye[i]))), &world.view_proj.to_cols_array())
    });
    if let Some(f) = flat {
        let clear = wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store };
        let to = |view| Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: clear });
        let mut pass = world.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("BuildEdit"),
            color_attachments: &[to(&f.color), to(&f.state)],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &f.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&g.faces);
        if let Some((_, quads, n, _)) = &g.selection {
            pass.set_bind_group(0, &group, &[0]);
            pass.set_vertex_buffer(0, quads.slice(..));
            pass.draw(0..4, 0..*n);
        }
        for (i, r) in overlay.regions.iter().enumerate() {
            if let Some((_, quads, n, _)) = g.regions.iter().find(|k| std::ptr::eq(k.0.as_ptr(), Arc::as_ptr(&r.quads))) {
                pass.set_bind_group(0, &group, &[(i as u32 + 1) * 256]);
                pass.set_vertex_buffer(0, quads.slice(..));
                pass.draw(0..4, 0..*n);
            }
        }
    }
    let mut pass = world.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("BuildEdit"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: world.color_view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    });
    if let Some(f) = flat {
        pass.set_pipeline(&g.lay);
        pass.set_bind_group(0, &group, &[0]);
        pass.set_bind_group(1, &f.group, &[]);
        let [w, h] = f.size.map(|v| v as f32);
        // Some pixels more, for the outline.
        let [a, b, c, d] = part.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let edge = |v: f32, size: f32, more: f32| (v * size + more).clamp(0.0, size) as u32;
        let (x, y) = (edge(a, w, -8.0), edge(b, h, -8.0));
        let (right, below) = (edge(c, w, 9.0), edge(d, h, 9.0));
        if right > x && below > y {
            pass.set_scissor_rect(x, y, right - x, below - y);
            pass.draw(0..3, 0..1);
            pass.set_scissor_rect(0, 0, f.size[0], f.size[1]);
        }
    }
    pass.set_bind_group(0, &group, &[0]);
    if let Some(corners) = &corners {
        pass.set_pipeline(&g.pictures);
        pass.set_vertex_buffer(0, corners.slice(..));
        for (i, p) in overlay.pictures.iter().enumerate() {
            if let Some((_, picture)) = g.shown.iter().find(|k| std::ptr::eq(k.0.as_ptr(), Arc::as_ptr(&p.pixels))) {
                pass.set_bind_group(1, picture, &[]);
                pass.draw(0..4, i as u32..i as u32 + 1);
            }
        }
    }
    if let Some(lines) = &lines {
        pass.set_pipeline(&g.lines);
        pass.set_vertex_buffer(0, lines.slice(..));
        pass.draw(0..4, 0..overlay.lines.len() as u32);
    }
    if let Some((corners, n)) = &handles {
        pass.set_pipeline(&g.shapes);
        pass.set_vertex_buffer(0, corners.slice(..));
        pass.draw(0..*n, 0..1);
    }
}
