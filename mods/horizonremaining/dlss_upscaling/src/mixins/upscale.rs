fn dlss_upscale(frame: &mut NativeUpscale<'_>) {
    #[cfg(windows)]
    {
        use dlss_upscaling::{Device, Frame, Image, Shape, Upscaler};
        use wgpu::hal::api::Vulkan;
        ::std::thread_local!(static STATE: ::std::cell::RefCell<Option<(wgpu::Device, Upscaler)>> =
            const { ::std::cell::RefCell::new(None) });

        STATE.with_borrow_mut(|state| {
            let extensions =
                || vulkan_device_handles(frame.device).map(|h| h.enabled_device_extensions).unwrap_or_default();
            // Without per-pixel motion the game's own upscaler takes the frame.
            let (true, Some(motion)) = (dlss_upscaling::active(extensions), frame.motion) else {
                if let Some((_, dlss)) = state {
                    dlss.rest();
                }
                return;
            };
            if state.as_ref().is_none_or(|(device, _)| device != frame.device) {
                let Some(h) = vulkan_device_handles(frame.device) else { return };
                // Safety: the device's own handles, and `state` keeps the device alive.
                let dlss = unsafe {
                    Upscaler::start(Device {
                        instance: h.instance,
                        physical_device: h.physical_device,
                        device: h.device,
                        get_instance_proc_addr: h.get_instance_proc_addr,
                    })
                };
                *state = Some((frame.device.clone(), dlss));
            }
            let Some((_, dlss)) = state else { return };
            let shape = Shape { render: frame.render_size, output: frame.output_size, hdr: frame.linear_light };
            if !dlss.accepts(shape) {
                return;
            }

            let views = [frame.color_view, frame.depth_view, motion, frame.output_view];
            let image = |view: &wgpu::TextureView| {
                let texture = view.texture();
                // The `VkFormat` of the formats the world and its upscaled picture use.
                let format = match texture.format() {
                    wgpu::TextureFormat::Rgba8Unorm => 37,
                    wgpu::TextureFormat::Bgra8Unorm => 44,
                    wgpu::TextureFormat::Rgb10a2Unorm => 64,
                    wgpu::TextureFormat::Rgba16Float => 97,
                    wgpu::TextureFormat::Depth32Float => 126,
                    _ => return None,
                };
                Some(Image {
                    // Safety: a live view's own handle, which is one `u64`.
                    view: unsafe { ::std::mem::transmute_copy::<_, u64>(&view.as_hal::<Vulkan>()?.raw_handle()) },
                    image: vulkan_texture_handle(texture)?.image,
                    format,
                    size: [texture.width(), texture.height()],
                    depth: format == 126,
                })
            };
            let [Some(color), Some(depth), Some(motion), Some(output)] = views.map(image) else { return };

            // The game's library allows no raw command in an encoder it records in itself: DLSS gets encoders of its own.
            let raw = |label| frame.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
            if dlss.needs(shape) {
                let _ = frame.device.poll(wgpu::PollType::wait_indefinitely());
                let mut setup = raw("DLSS setup");
                // Safety: a recording command buffer (one pointer) of this device, idle since the wait above.
                let made = unsafe {
                    setup.as_hal_mut::<Vulkan, _, _>(|e| {
                        e.is_some_and(|e| dlss.prepare(::std::mem::transmute_copy::<_, u64>(&e.raw_handle()), shape))
                    })
                };
                if !made {
                    return;
                }
                // Now, not with the frame: a frame can be given up, and the feature must not be used without its setup.
                frame.queue.submit([setup.finish()]);
            }
            // The game's library sees none of DLSS's writes and would clear a new picture on its first read: clear it first.
            drop(frame.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("DLSS output"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: frame.output_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            }));
            frame.encoder.transition_resources(
                ::std::iter::empty(),
                views.iter().enumerate().map(|(i, view)| wgpu::TextureTransition {
                    texture: view.texture(),
                    selector: None,
                    state: if i == 3 { wgpu::TextureUses::STORAGE_READ_WRITE } else { wgpu::TextureUses::RESOURCE },
                }),
            );
            let inputs = Frame { color, depth, motion, output, jitter: frame.jitter_pixels, reset: frame.reset };
            let mut upscale = raw("DLSS");
            // Safety: as above; the images are in the states just set.
            let done = unsafe {
                upscale.as_hal_mut::<Vulkan, _, _>(|e| {
                    e.is_some_and(|e| dlss.evaluate(::std::mem::transmute_copy::<_, u64>(&e.raw_handle()), inputs))
                })
            };
            frame.insert([upscale.finish()]);
            if done {
                frame.mark_handled();
            }
        });
    }
}
