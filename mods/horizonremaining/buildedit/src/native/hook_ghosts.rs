// For Horizon: see the manifest. Blocks not placed yet. They are drawn solid into a picture of their
// own, which is then laid over the world where nothing stands before them: so only the nearest
// sides show, nothing needs sorting, and every quad is drawn once. A helper is one function, so what
// it needs is inside it.
fn buildedit_ghosts(world: &mut WorldDrawn<'_>) {
    use mod_buildedit::world::ghosts::{Column, DEPTH, SHOWN};
    use std::sync::{Arc, Mutex, Weak};
    use wgpu::VertexFormat::{Float32x3, Float32x4, Uint16x2, Unorm8x4};

    /// Bytes of a vertex (the game's terrain vertex), of a quad, and of a column's place.
    const VERTEX: usize = 24;
    const QUAD: usize = 4 * VERTEX;
    const PLACE: usize = 20;
    /// Bytes of new columns in one frame; the next ones take the rest.
    const UPLOAD: usize = 24 << 20;

    // SPRITES and ARRAYS are filled in below.
    const BLOCKS: &str = "
struct View { project: mat4x4<f32>, split: u32, texels: f32 }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var smooth_sampler: sampler;
SPRITES
struct Corner { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) shade: vec3<f32>,
    @location(2) @interpolate(flat) sprite: u32, @location(3) @interpolate(flat) tint: vec4<f32>, @location(4) @interpolate(flat) opacity: f32 }

@vertex fn corner(@location(0) at: vec3<f32>, @location(1) uv: vec2<u32>, @location(2) sprite: vec2<u32>, @location(3) shade: vec4<f32>,
    @location(4) place: vec4<f32>, @location(5) tint: vec4<f32>) -> Corner {
    return Corner(view.project * vec4(place.xyz + at, 1.0), vec2<f32>(uv) / 32768.0, shade.rgb, sprite.x, tint, place.w);
}
fn texel(uv: vec2<f32>, sprite: u32, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
    let layer = sprite % view.split;
    switch sprite / view.split {
ARRAYS
    }
}
@fragment fn block(in: Corner) -> @location(0) vec4<f32> {
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    // Sharp texels with an edge one screen pixel wide.
    let at = in.uv * view.texels;
    let wide = max(sqrt(dx * dx + dy * dy) * view.texels, vec2(1e-6));
    let line = floor(at + 0.5);
    let sharp = (line + clamp((at - line) / wide, vec2(-0.5), vec2(0.5))) / view.texels;
    let color = texel(sharp, in.sprite & 0x7fffu, dx, dy);
    // The high bit: no holes in this one.
    if color.a < 0.1 && in.sprite < 0x8000u { discard; }
    return vec4(mix(color.rgb * in.shade, in.tint.rgb, in.tint.a), in.opacity);
}
";
    const OVER: &str = "
struct Eye { back: mat4x4<f32>, size: vec4<f32>, height: vec4<f32> }
@group(0) @binding(0) var<uniform> eye: Eye;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var near: texture_depth_2d;
@group(0) @binding(3) var world: texture_depth_2d;

@vertex fn whole(@builtin(vertex_index) n: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(n & 1u) * 4.0 - 1.0, f32(n >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
@fragment fn over(@builtin(position) clip: vec4<f32>) -> @location(0) vec4<f32> {
    let there = textureLoad(world, vec2<i32>(clip.xy * eye.size.zw / eye.size.xy), 0);
    let far = eye.back * vec4(clip.xy / eye.size.xy * vec2(2.0, -2.0) + vec2(-1.0, 1.0), max(there, 1e-9), 1.0);
    let seen = far.xyz / far.w;
    let level = fwidth(seen.y) < 0.05 * (length(dpdx(seen)) + length(dpdy(seen)));
    var color = textureLoad(picture, vec2<i32>(clip.xy), 0);
    if textureLoad(near, vec2<i32>(clip.xy), 0) * 1.0001 < there {
        // Water writes depth too: a level face at the height of still water lets some through.
        let water = level && abs(fract(seen.y + eye.height.x) - 8.0 / 9.0) < 0.004;
        color.a *= select(0.0, 0.3, water);
    }
    if color.a == 0.0 { discard; }
    return color;
}
";
    struct Kept {
        device: wgpu::Device,
        format: wgpu::TextureFormat,
        arrays: usize,
        blocks: wgpu::RenderPipeline,
        over: wgpu::RenderPipeline,
        view: wgpu::Buffer,
        eye: wgpu::Buffer,
        /// The picture and its depth, for a window of this size.
        picture: Option<([u32; 2], wgpu::TextureView, wgpu::TextureView)>,
        places: Option<wgpu::Buffer>,
        /// Corners of quads as triangles, for so many quads.
        order: Option<(u32, wgpu::Buffer)>,
        columns: Vec<(Weak<Column>, wgpu::Buffer, u32)>,
    }
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

    fn prepare(device: &wgpu::Device, format: wgpu::TextureFormat, arrays: usize) -> Kept {
        let label = Some("BuildEdit ghosts");
        let module = |text: String| device.create_shader_module(wgpu::ShaderModuleDescriptor { label, source: wgpu::ShaderSource::Wgsl(text.into()) });
        let sprites: String = (0..arrays).map(|i| format!("@group(0) @binding({}) var sprites{i}: texture_2d_array<f32>;\n", i + 2)).collect();
        // The last one also stands for numbers past the end.
        let cases: String = (0..arrays)
            .map(|i| {
                let case = if i + 1 == arrays { "default".to_owned() } else { format!("case {i}u") };
                format!("        {case}: {{ return textureSampleGrad(sprites{i}, smooth_sampler, uv, layer, dx, dy); }}\n")
            })
            .collect();
        let blocks = module(BLOCKS.replace("SPRITES", &sprites).replace("ARRAYS", &cases));
        let over = module(OVER.to_owned());
        let field = |shader_location, offset, format| wgpu::VertexAttribute { format, offset, shader_location };
        let corners = [field(0, 0, Float32x3), field(1, 12, Uint16x2), field(2, 16, Uint16x2), field(3, 20, Unorm8x4)];
        let places = [field(4, 0, Float32x4), field(5, 16, Unorm8x4)];
        let pipeline = |module, vertex, fragment, buffers: &[Option<wgpu::VertexBufferLayout<'_>>], depth, target| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label,
                layout: None,
                vertex: wgpu::VertexState { module, entry_point: Some(vertex), compilation_options: Default::default(), buffers },
                primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back).filter(|_| !buffers.is_empty()), ..Default::default() },
                depth_stencil: depth,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module, entry_point: Some(fragment), compilation_options: Default::default(), targets: &[Some(target)] }),
                multiview_mask: None,
                cache: None,
            })
        };
        let depth = wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            // Nearer than the sides of blocks a ghost will replace, which are in the same place.
            bias: wgpu::DepthBiasState { constant: 2, slope_scale: 1.0, clamp: 0.0 },
        };
        let uniform = |size| device.create_buffer(&wgpu::BufferDescriptor { label, size, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        Kept {
            device: device.clone(),
            format,
            arrays,
            blocks: pipeline(
                &blocks,
                "corner",
                "block",
                &[
                    Some(wgpu::VertexBufferLayout { array_stride: VERTEX as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &corners }),
                    Some(wgpu::VertexBufferLayout { array_stride: PLACE as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &places }),
                ],
                Some(depth),
                wgpu::TextureFormat::Rgba8Unorm.into(),
            ),
            over: pipeline(&over, "whole", "over", &[], None, wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL }),
            view: uniform(80),
            eye: uniform(96),
            picture: None,
            places: None,
            order: None,
            columns: Vec::new(),
        }
    }
    fn holding(device: &wgpu::Device, bytes: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        let made = device.create_buffer(&wgpu::BufferDescriptor { label: Some("BuildEdit ghosts"), size: bytes.len() as u64, usage, mapped_at_creation: true });
        if let Ok(mut to) = made.slice(..).get_mapped_range_mut() {
            to.copy_from_slice(bytes);
        }
        made.unmap();
        made
    }
    fn floats(values: impl IntoIterator<Item = f32>) -> Vec<u8> {
        values.into_iter().flat_map(f32::to_le_bytes).collect()
    }

    let leave = |depth: Option<&wgpu::TextureView>| *DEPTH.lock().unwrap_or_else(|e| e.into_inner()) = depth.map(|d| Box::new(d.clone()) as _);
    leave(None);
    let shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if shown.iter().all(|s| s.columns.is_empty()) {
        if let Some(k) = kept.as_mut() {
            k.columns.clear();
            k.picture = None;
        }
        return;
    }
    let (device, sprites) = (world.device, &world.block_sprites);
    let fits = |k: &Kept| k.device == *device && k.format == world.color_format && k.arrays == sprites.views.len();
    if !kept.as_ref().is_some_and(fits) {
        *kept = Some(prepare(device, world.color_format, sprites.views.len()));
    }
    let Some(k) = kept.as_mut() else { return };

    // The columns the GPU has, in the order of `places`.
    k.columns.retain(|c| c.0.strong_count() > 0);
    let known: std::collections::HashMap<_, _> = k.columns.iter().enumerate().map(|(i, c)| (c.0.as_ptr(), i)).collect();
    let (mut draws, mut places, mut uploaded) = (Vec::new(), Vec::new(), 0);
    for s in &shown {
        for c in &s.columns {
            let i = match known.get(&Arc::as_ptr(c)) {
                Some(&i) => i,
                None if uploaded > UPLOAD => continue,
                None => {
                    uploaded += c.quads.len();
                    k.columns.push((Arc::downgrade(c), holding(device, &c.quads, wgpu::BufferUsages::VERTEX), (c.quads.len() / QUAD) as u32));
                    k.columns.len() - 1
                }
            };
            let corner = [c.at.0 * 16 + s.at[0], s.at[1], c.at.1 * 16 + s.at[2]];
            let from_eye = [0, 1, 2].map(|a| (f64::from(corner[a]) - world.camera[a]) as f32);
            places.extend(floats(from_eye.into_iter().chain([s.opacity])));
            places.extend(s.tint);
            draws.push(i);
        }
    }
    let most = draws.iter().map(|&i| k.columns[i].2).max().unwrap_or(0);
    if most == 0 {
        return;
    }
    if k.order.as_ref().is_none_or(|o| o.0 < most) {
        let n = most.next_power_of_two();
        let corners: Vec<u8> = (0..n).flat_map(|q| [0, 1, 2, 2, 3, 0].map(|c| 4 * q + c)).flat_map(u32::to_le_bytes).collect();
        k.order = Some((n, holding(device, &corners, wgpu::BufferUsages::INDEX)));
    }
    if k.places.as_ref().is_none_or(|b| b.size() < places.len() as u64) {
        let size = places.len().next_power_of_two() as u64;
        k.places = Some(device.create_buffer(&wgpu::BufferDescriptor { label: Some("BuildEdit ghosts"), size, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
    }
    if k.picture.as_ref().is_none_or(|p| p.0 != world.size) {
        let [width, height] = world.size;
        let [color, depth] = [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Depth32Float].map(|format| {
            let made = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("BuildEdit ghosts"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            made.create_view(&Default::default())
        });
        k.picture = Some((world.size, color, depth));
    }
    let (Some(at), Some((_, order)), Some((_, color, depth))) = (&k.places, &k.order, &k.picture) else { return };

    world.queue.write_buffer(at, 0, &places);
    let mut view = floats(world.view_proj.to_cols_array());
    view.extend(sprites.split.max(1).to_le_bytes());
    view.extend(floats([sprites.size as f32, 0.0, 0.0]));
    world.queue.write_buffer(&k.view, 0, &view);
    // The world's depth was drawn with the camera's jitter.
    let back = world.jittered.as_dmat4().inverse().as_mat4().to_cols_array();
    let sizes = [world.size[0], world.size[1], world.depth_size[0], world.depth_size[1]].map(|v| v as f32);
    world.queue.write_buffer(&k.eye, 0, &floats(back.into_iter().chain(sizes).chain([world.camera.y.rem_euclid(1.0) as f32, 0.0, 0.0, 0.0])));

    let group = |pipeline: &wgpu::RenderPipeline, resources: Vec<wgpu::BindingResource<'_>>| {
        let entries: Vec<_> = resources.into_iter().enumerate().map(|(i, resource)| wgpu::BindGroupEntry { binding: i as u32, resource }).collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("BuildEdit ghosts"), layout: &pipeline.get_bind_group_layout(0), entries: &entries })
    };
    use wgpu::BindingResource::{Sampler, TextureView};
    let mut resources = vec![k.view.as_entire_binding(), Sampler(sprites.filtered)];
    resources.extend(sprites.views.iter().map(TextureView));
    let blocks = group(&k.blocks, resources);
    let over = group(&k.over, vec![k.eye.as_entire_binding(), TextureView(color), TextureView(depth), TextureView(world.depth)]);

    let target = |view, load| wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } };
    let mut pass = world.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("BuildEdit ghosts"),
        color_attachments: &[Some(target(color, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)))],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        }),
        ..Default::default()
    });
    pass.set_pipeline(&k.blocks);
    pass.set_bind_group(0, &blocks, &[]);
    pass.set_index_buffer(order.slice(..), wgpu::IndexFormat::Uint32);
    pass.set_vertex_buffer(1, at.slice(..));
    for (n, &i) in draws.iter().enumerate() {
        let (_, corners, quads) = &k.columns[i];
        pass.set_vertex_buffer(0, corners.slice(..));
        pass.draw_indexed(0..quads * 6, 0, n as u32..n as u32 + 1);
    }
    drop(pass);
    let mut pass = world.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("BuildEdit ghosts"),
        color_attachments: &[Some(target(world.color_view, wgpu::LoadOp::Load))],
        ..Default::default()
    });
    pass.set_pipeline(&k.over);
    pass.set_bind_group(0, &over, &[]);
    pass.draw(0..3, 0..1);
    leave(Some(depth));
}
