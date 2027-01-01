fn world_drawn(world: &mut WorldDrawn<'_>) {
    // Full 3-pass Better Clouds renderer:
    //   1. Depth pass into offscreen D32F (reverse-Z, GreaterEqual, no color writes)
    //   2. Color pass into offscreen RGBA16F (no depth test, translucent accumulation)
    //   3. Fullscreen composite into world.color_view (premultiplied alpha, reverse-Z depth check)
    let linear_output = world.color_format.is_srgb()
        || matches!(
            world.color_format,
            wgpu::TextureFormat::Rgba16Float | wgpu::TextureFormat::Rgba32Float
        );
    let Some(prepared) = ::mod_betterclouds::bridge::prepare_draw(
        [world.camera.x, world.camera.y, world.camera.z],
        world.view_proj.to_cols_array(),
        world.jittered.to_cols_array(),
        world.size,
        world.depth_size,
        linear_output,
    ) else {
        return;
    };

    struct CloudGpu {
        color_format: wgpu::TextureFormat,
        cloud_size: [u32; 2],
        depth_pipeline: wgpu::RenderPipeline,
        color_pipeline: wgpu::RenderPipeline,
        composite_pipeline: wgpu::RenderPipeline,
        composite_bgl: wgpu::BindGroupLayout,
        cube_vb: wgpu::Buffer,
        cube_ib: wgpu::Buffer,
        instance_vb: ::core::option::Option<wgpu::Buffer>,
        instance_capacity: usize,
        instance_count: u32,
        uploaded_generation_id: u64,
        v_uniform_buf: wgpu::Buffer,
        f_uniform_buf: wgpu::Buffer,
        comp_uniform_buf: wgpu::Buffer,
        cloud_bind_group: wgpu::BindGroup,
        composite_bg: ::core::option::Option<(wgpu::TextureView, wgpu::BindGroup)>,
        _cloud_color_tex: wgpu::Texture,
        cloud_color_view: wgpu::TextureView,
        _cloud_depth_tex: wgpu::Texture,
        cloud_depth_view: wgpu::TextureView,
        _noise_tex: wgpu::Texture,
        _light_tex: wgpu::Texture,
    }

    let format = world.color_format;
    let cloud_size = prepared.cloud_size;
    let device = world.device;
    let queue = world.queue;

    let make_offscreen = |dev: &wgpu::Device, sz: [u32; 2]| -> (
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
    ) {
        let extent = wgpu::Extent3d {
            width: sz[0].max(1),
            height: sz[1].max(1),
            depth_or_array_layers: 1,
        };
        let color_tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("Better Clouds accumulation"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&Default::default());
        let depth_tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("Better Clouds depth"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&Default::default());
        (color_tex, color_view, depth_tex, depth_view)
    };

    let init_err: ::core::option::Option<::std::string::String> = ::mod_betterclouds::bridge::with_gpu(|slot| {
        let format_matches = slot
            .as_ref()
            .and_then(|b| b.downcast_ref::<CloudGpu>())
            .is_some_and(|gpu| gpu.color_format == format);

        if !format_matches {
            let noise_img = match ::mod_betterclouds::render::textures::bundled_noise_texture() {
                Ok(img) => img,
                Err(e) => return Some(e),
            };
            let light_img = match ::mod_betterclouds::render::textures::bundled_light_gradient_texture() {
                Ok(img) => img,
                Err(e) => return Some(e),
            };

            let upload_rgba = |label: &'static str, img: &::mod_betterclouds::render::textures::RgbaImage| {
                let tex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: img.width,
                        height: img.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(
                    tex.as_image_copy(),
                    &img.rgba,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(img.width * 4),
                        rows_per_image: Some(img.height),
                    },
                    wgpu::Extent3d {
                        width: img.width,
                        height: img.height,
                        depth_or_array_layers: 1,
                    },
                );
                let view = tex.create_view(&Default::default());
                (tex, view)
            };

            let (noise_tex, noise_view) = upload_rgba("Better Clouds noise", &noise_img);
            let (light_tex, light_view) = upload_rgba("Better Clouds light gradient", &light_img);

            let noise_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Better Clouds noise sampler"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });
            let light_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Better Clouds light sampler"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });

            let clouds_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Better Clouds shaders"),
                source: wgpu::ShaderSource::Wgsl(::mod_betterclouds::render::shaders::CLOUDS_WGSL.into()),
            });
            let composite_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Better Clouds composite shader"),
                source: wgpu::ShaderSource::Wgsl(::mod_betterclouds::render::shaders::CLOUD_COMPOSITE_WGSL.into()),
            });

            let entry = |binding: u32, visibility: wgpu::ShaderStages, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry {
                binding,
                visibility,
                ty,
                count: None,
            };
            let cloud_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Better Clouds pass layout"),
                entries: &[
                    entry(
                        0,
                        wgpu::ShaderStages::VERTEX,
                        wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                    ),
                    entry(
                        1,
                        wgpu::ShaderStages::FRAGMENT,
                        wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                    ),
                    entry(
                        2,
                        wgpu::ShaderStages::VERTEX,
                        wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                    ),
                    entry(
                        3,
                        wgpu::ShaderStages::VERTEX,
                        wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    ),
                    entry(
                        4,
                        wgpu::ShaderStages::FRAGMENT,
                        wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                    ),
                    entry(
                        5,
                        wgpu::ShaderStages::FRAGMENT,
                        wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    ),
                ],
            });
            let cloud_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Better Clouds pass pipeline layout"),
                bind_group_layouts: &[Some(&cloud_bgl)],
                ..Default::default()
            });

            let composite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Better Clouds composite layout"),
                entries: &[
                    entry(
                        0,
                        wgpu::ShaderStages::FRAGMENT,
                        wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                    ),
                    entry(
                        1,
                        wgpu::ShaderStages::FRAGMENT,
                        wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                    ),
                    entry(
                        2,
                        wgpu::ShaderStages::FRAGMENT,
                        wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                    ),
                    entry(
                        3,
                        wgpu::ShaderStages::FRAGMENT,
                        wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                    ),
                ],
            });
            let composite_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Better Clouds composite pipeline layout"),
                bind_group_layouts: &[Some(&composite_bgl)],
                ..Default::default()
            });

            let local_attrs = [wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            }];
            let world_attrs = [wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 1,
            }];
            let vbuf_layouts = [
                Some(wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &local_attrs,
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &world_attrs,
                }),
            ];

            let depth_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Better Clouds depth pipeline"),
                layout: Some(&cloud_pl),
                vertex: wgpu::VertexState {
                    module: &clouds_module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &vbuf_layouts,
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &clouds_module,
                    entry_point: Some("fs_depth"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: None,
                        write_mask: wgpu::ColorWrites::empty(),
                    })],
                }),
                multiview_mask: None,
                cache: None,
            });

            // Upstream BlendFunction.TRANSLUCENT into cleared (0,0,0,0) RGBA16F:
            // color = src * src_a + dst * (1 - src_a) -> premultiplied RGB
            // alpha = src_a * 1 + dst_a * (1 - src_a) -> exact Porter-Duff coverage
            let color_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Better Clouds color pipeline"),
                layout: Some(&cloud_pl),
                vertex: wgpu::VertexState {
                    module: &clouds_module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &vbuf_layouts,
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &clouds_module,
                    entry_point: Some("fs_color"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::SrcAlpha,
                                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                                operation: wgpu::BlendOperation::Add,
                            },
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            });

            let premul_component = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            };
            let composite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Better Clouds composite pipeline"),
                layout: Some(&composite_pl),
                vertex: wgpu::VertexState {
                    module: &composite_module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &composite_module,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState {
                            color: premul_component,
                            alpha: premul_component,
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            });

            let cube_vbytes = ::mod_betterclouds::render::cube::cube_vertex_bytes();
            let cube_vb = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Better Clouds cube vertices"),
                size: cube_vbytes.len() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&cube_vb, 0, &cube_vbytes);

            let cube_ibytes = ::mod_betterclouds::render::cube::cube_index_bytes();
            let cube_ib = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Better Clouds cube indices"),
                size: cube_ibytes.len() as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&cube_ib, 0, &cube_ibytes);

            let v_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Better Clouds vertex uniforms"),
                size: ::mod_betterclouds::render::uniforms::CloudVertexUniforms::BYTE_SIZE as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let f_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Better Clouds frag uniforms"),
                size: ::mod_betterclouds::render::uniforms::CloudFragUniforms::BYTE_SIZE as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let comp_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Better Clouds composite uniforms"),
                size: ::mod_betterclouds::render::uniforms::CompositeUniforms::BYTE_SIZE as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            let cloud_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Better Clouds pass bind group"),
                layout: &cloud_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: v_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: f_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&noise_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&noise_sampler) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&light_view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&light_sampler) },
                ],
            });

            let (cloud_color_tex, cloud_color_view, cloud_depth_tex, cloud_depth_view) =
                make_offscreen(device, cloud_size);

            *slot = Some(::std::boxed::Box::new(CloudGpu {
                color_format: format,
                cloud_size,
                depth_pipeline,
                color_pipeline,
                composite_pipeline,
                composite_bgl,
                cube_vb,
                cube_ib,
                instance_vb: None,
                instance_capacity: 0,
                instance_count: 0,
                uploaded_generation_id: 0,
                v_uniform_buf,
                f_uniform_buf,
                comp_uniform_buf,
                cloud_bind_group,
                composite_bg: None,
                _cloud_color_tex: cloud_color_tex,
                cloud_color_view,
                _cloud_depth_tex: cloud_depth_tex,
                cloud_depth_view,
                _noise_tex: noise_tex,
                _light_tex: light_tex,
            }));
        }

        let Some(gpu) = slot.as_mut().and_then(|b| b.downcast_mut::<CloudGpu>()) else {
            return None;
        };

        // Recreate offscreen targets on window resize or resolution-scale change.
        if gpu.cloud_size != cloud_size {
            let (ct, cv, dt, dv) = make_offscreen(device, cloud_size);
            gpu._cloud_color_tex = ct;
            gpu.cloud_color_view = cv;
            gpu._cloud_depth_tex = dt;
            gpu.cloud_depth_view = dv;
            gpu.cloud_size = cloud_size;
            gpu.composite_bg = None;
        }

        // Upload cloud instance positions when the generator swapped a new batch, or when
        // this GPU slot was just rebuilt (e.g., color format switch or crossing cloud layer).
        let upload_data = if gpu.instance_vb.is_none() || gpu.uploaded_generation_id != prepared.generation_id {
            ::mod_betterclouds::bridge::current_points_bytes()
        } else {
            None
        };
        if let Some((bytes, count)) = upload_data.as_ref() {
            let needed = bytes.len();
            if needed > 0 {
                if gpu.instance_vb.is_none() || needed > gpu.instance_capacity {
                    let cap = needed.next_power_of_two().max(4096);
                    gpu.instance_vb = Some(device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("Better Clouds instance positions"),
                        size: cap as u64,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                    gpu.instance_capacity = cap;
                }
                if let Some(vb) = gpu.instance_vb.as_ref() {
                    queue.write_buffer(vb, 0, bytes);
                    gpu.instance_count = *count;
                    gpu.uploaded_generation_id = prepared.generation_id;
                }
            } else {
                gpu.instance_count = 0;
                gpu.uploaded_generation_id = prepared.generation_id;
            }
        }

        let Some(instance_vb) = gpu.instance_vb.as_ref() else {
            return None;
        };
        if gpu.instance_count == 0 || prepared.runs.is_empty() {
            return None;
        }

        queue.write_buffer(&gpu.v_uniform_buf, 0, &prepared.vertex_uniforms);
        queue.write_buffer(&gpu.f_uniform_buf, 0, &prepared.frag_uniforms);
        queue.write_buffer(&gpu.comp_uniform_buf, 0, &prepared.composite_uniforms);

        // Pass 1 (Depth) & Pass 2 (Color) into offscreen RGBA16F + D32F targets.
        {
            let mut offscreen_pass = world.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Better Clouds offscreen"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &gpu.cloud_color_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &gpu.cloud_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            offscreen_pass.set_bind_group(0, &gpu.cloud_bind_group, &[]);
            offscreen_pass.set_vertex_buffer(0, gpu.cube_vb.slice(..));
            offscreen_pass.set_vertex_buffer(1, instance_vb.slice(..));
            offscreen_pass.set_index_buffer(gpu.cube_ib.slice(..), wgpu::IndexFormat::Uint16);

            let idx_count = ::mod_betterclouds::render::cube::CUBE_INDICES.len() as u32;

            // Pass 1: closest cloud depth (reverse-Z, GreaterEqual)
            offscreen_pass.set_pipeline(&gpu.depth_pipeline);
            for run in &prepared.runs {
                let end = (run.first_instance + run.instance_count).min(gpu.instance_count);
                if run.first_instance < end {
                    offscreen_pass.draw_indexed(0..idx_count, 0, run.first_instance..end);
                }
            }

            // Pass 2: volumetric color accumulation (no depth test)
            offscreen_pass.set_pipeline(&gpu.color_pipeline);
            for run in &prepared.runs {
                let end = (run.first_instance + run.instance_count).min(gpu.instance_count);
                if run.first_instance < end {
                    offscreen_pass.draw_indexed(0..idx_count, 0, run.first_instance..end);
                }
            }
        }

        // Pass 3: composite offscreen accumulation over world.color_view using reverse-Z depth check.
        // Cache the composite bind group across frames while `world.depth` and offscreen views are unchanged.
        if gpu.composite_bg.as_ref().is_none_or(|(view, _)| view != world.depth) {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Better Clouds composite bind group"),
                layout: &gpu.composite_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: gpu.comp_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&gpu.cloud_color_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&gpu.cloud_depth_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(world.depth) },
                ],
            });
            gpu.composite_bg = Some((world.depth.clone(), bg));
        }
        let composite_bg = &gpu.composite_bg.as_ref().unwrap().1;
        {
            let mut composite_pass = world.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Better Clouds composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: world.color_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            composite_pass.set_pipeline(&gpu.composite_pipeline);
            composite_pass.set_bind_group(0, composite_bg, &[]);
            composite_pass.draw(0..3, 0..1);
        }

        if ::mod_betterclouds::bridge::first_draw() {
            ::log::info!(
                "betterclouds: volumetric clouds active (format {:?}, size {:?}, depth {:?}, cloud height {}, {} instances across {} chunks, {} visible runs, OIT={})",
                format,
                world.size,
                world.depth_size,
                prepared.cloud_height,
                prepared.total_instances,
                prepared.total_chunks,
                prepared.runs.len(),
                prepared.improved_transparency
            );
        }
        None
    });

    if let Some(err) = init_err {
        if ::mod_betterclouds::bridge::mark_render_failed() {
            ::log::error!(
                "betterclouds: failed to initialize renderer ({}); falling back to vanilla clouds",
                err
            );
        }
    }
}
