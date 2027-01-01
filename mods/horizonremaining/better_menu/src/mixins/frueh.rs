fn frueh(laden: &mut Loading) -> ::core::ops::ControlFlow<()> {
    use horizon_client::gfx::Renderer;
    use horizon_client::hud::dynamic_textures::DynamicTextureGpuStore as Bildlager;
    fn malen(renderer: &mut Renderer, lager: &::std::sync::Arc<::std::sync::Mutex<Bildlager>>) {
        use ::mod_better_menu::buehne;
        /// Alles, was zwischen den Bildern auf der Grafikkarte bleibt.
        struct Karte {
            device: wgpu::Device,
            p_schatten: wgpu::RenderPipeline,
            p_flaeche: wgpu::RenderPipeline,
            p_ao: wgpu::RenderPipeline,
            p_licht: wgpu::RenderPipeline,
            p_strahlen: wgpu::RenderPipeline,
            p_spiegel: wgpu::RenderPipeline,
            p_durch: wgpu::RenderPipeline,
            p_schwelle: wgpu::RenderPipeline,
            p_runter: wgpu::RenderPipeline,
            p_hoch: wgpu::RenderPipeline,
            p_fertig: wgpu::RenderPipeline,
            nah: wgpu::Sampler,
            lin: wgpu::Sampler,
            vergl: wgpu::Sampler,
            uniform: wgpu::Buffer,
            sichten: Vec<wgpu::Buffer>,
            ecken: wgpu::Buffer,
            zeiger: wgpu::Buffer,
            /// Was von [`Karte::ecken`] schon dort liegt und sich nicht ändert.
            stehend: ::std::sync::Arc<::std::vec::Vec<u8>>,
            ziele: Option<Ziele>,
        }
        /// Die großen Texturen. In der Welt gibt es sie nicht.
        struct Ziele {
            groesse: [u32; 2],
            innen: [u32; 2],
            wuerfel: wgpu::TextureView,
            seiten: Vec<wgpu::TextureView>,
            mond: wgpu::TextureView,
            farbe: wgpu::TextureView,
            normale: wgpu::TextureView,
            tiefe: wgpu::TextureView,
            ao: wgpu::TextureView,
            hell: wgpu::TextureView,
            bild: wgpu::TextureView,
            strahlen: wgpu::TextureView,
            runter: Vec<wgpu::TextureView>,
            fertig: wgpu::Texture,
        }
        const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
        const TIEFE: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
        const SCHATTENBILD: u32 = 1024;
        const MONDBILD: u32 = 3072;

        fn flaeche(device: &wgpu::Device, [w, h]: [u32; 2], schichten: u32, format: wgpu::TextureFormat, mehr: wgpu::TextureUsages) -> wgpu::Texture {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Better Menu"),
                size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: schichten },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | mehr,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        }
        fn neu(device: &wgpu::Device) -> Karte {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Better Menu"),
                source: wgpu::ShaderSource::Wgsl(::mod_better_menu::schatten::WGSL.into()),
            });
            let attribute = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4];
            let ecken = [Some(wgpu::VertexBufferLayout {
                array_stride: buehne::JE_ECKE as u64 * 4,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attribute,
            })];
            let bau = |vs: &str, fs: &str, ziele: &[(wgpu::TextureFormat, Option<wgpu::BlendState>)], tiefe: Option<bool>, versatz: i32| {
                let ziele: Vec<_> = ziele
                    .iter()
                    .map(|(format, blend)| Some(wgpu::ColorTargetState { format: *format, blend: *blend, write_mask: wgpu::ColorWrites::ALL }))
                    .collect();
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("Better Menu"),
                    layout: None,
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vs),
                        buffers: if vs == "vs_voll" { &[] } else { &ecken },
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fs),
                        targets: &ziele,
                        compilation_options: Default::default(),
                    }),
                    primitive: Default::default(),
                    depth_stencil: tiefe.map(|schreibt| wgpu::DepthStencilState {
                        format: TIEFE,
                        depth_write_enabled: Some(schreibt),
                        depth_compare: Some(wgpu::CompareFunction::Less),
                        stencil: Default::default(),
                        bias: wgpu::DepthBiasState { constant: versatz, slope_scale: if versatz == 0 { 0.0 } else { 1.6 }, clamp: 0.0 },
                    }),
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
            let dazu = |quelle| {
                Some(wgpu::BlendState {
                    color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: quelle, operation: wgpu::BlendOperation::Add },
                    alpha: wgpu::BlendComponent::OVER,
                })
            };
            let puffer = |groesse: u64, usage: wgpu::BufferUsages| {
                device.create_buffer(&wgpu::BufferDescriptor { label: Some("Better Menu"), size: groesse, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
            };
            let filter = |f: wgpu::FilterMode, compare| {
                device.create_sampler(&wgpu::SamplerDescriptor { label: Some("Better Menu"), mag_filter: f, min_filter: f, compare, ..Default::default() })
            };
            Karte {
                device: device.clone(),
                p_schatten: bau("vs_schatten", "fs_schatten", &[], Some(true), 2),
                p_flaeche: bau("vs", "fs_flaeche", &[(HDR, None), (HDR, None)], Some(true), 0),
                p_ao: bau("vs_voll", "fs_ao", &[(wgpu::TextureFormat::Rgba8Unorm, None)], None, 0),
                p_licht: bau("vs_voll", "fs_licht", &[(HDR, None)], None, 0),
                p_strahlen: bau("vs_voll", "fs_strahlen", &[(HDR, None)], None, 0),
                p_spiegel: bau("vs_voll", "fs_spiegel", &[(HDR, None)], None, 0),
                p_durch: bau("vs", "fs_durch", &[(HDR, dazu(wgpu::BlendFactor::OneMinusSrcAlpha))], Some(false), 0),
                p_schwelle: bau("vs_voll", "fs_schwelle", &[(HDR, None)], None, 0),
                p_runter: bau("vs_voll", "fs_runter", &[(HDR, None)], None, 0),
                p_hoch: bau("vs_voll", "fs_hoch", &[(HDR, dazu(wgpu::BlendFactor::One))], None, 0),
                p_fertig: bau("vs_voll", "fs_fertig", &[(wgpu::TextureFormat::Rgba8Unorm, None)], None, 0),
                nah: filter(wgpu::FilterMode::Nearest, None),
                lin: filter(wgpu::FilterMode::Linear, None),
                vergl: filter(wgpu::FilterMode::Linear, Some(wgpu::CompareFunction::LessEqual)),
                uniform: puffer(864, wgpu::BufferUsages::UNIFORM),
                sichten: (0..7).map(|_| puffer(64, wgpu::BufferUsages::UNIFORM)).collect(),
                ecken: puffer(4, wgpu::BufferUsages::VERTEX),
                zeiger: puffer(4, wgpu::BufferUsages::INDEX),
                stehend: Default::default(),
                ziele: None,
            }
        }
        fn ziele(device: &wgpu::Device, groesse: [u32; 2], innen: [u32; 2]) -> Ziele {
            let bild = |g: [u32; 2], f| flaeche(device, g, 1, f, wgpu::TextureUsages::empty()).create_view(&Default::default());
            let stufe = |i: u32| innen.map(|g| (g >> i).max(2));
            let wuerfel = flaeche(device, [SCHATTENBILD; 2], 6, TIEFE, wgpu::TextureUsages::empty());
            Ziele {
                groesse,
                innen,
                seiten: (0..6)
                    .map(|i| {
                        wuerfel.create_view(&wgpu::TextureViewDescriptor {
                            dimension: Some(wgpu::TextureViewDimension::D2),
                            base_array_layer: i,
                            array_layer_count: Some(1),
                            ..Default::default()
                        })
                    })
                    .collect(),
                wuerfel: wuerfel.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::Cube), ..Default::default() }),
                mond: flaeche(device, [MONDBILD; 2], 1, TIEFE, wgpu::TextureUsages::empty()).create_view(&Default::default()),
                farbe: bild(innen, HDR),
                normale: bild(innen, HDR),
                tiefe: bild(innen, TIEFE),
                ao: bild(stufe(1), wgpu::TextureFormat::Rgba8Unorm),
                hell: bild(innen, HDR),
                bild: bild(innen, HDR),
                strahlen: bild(stufe(1), HDR),
                runter: (1..8).map(|i| bild(stufe(i), HDR)).collect(),
                fertig: flaeche(device, groesse, 1, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::COPY_SRC),
            }
        }

        let device = renderer.device.clone();
        let mut ablage = buehne::ABLAGE.lock().unwrap_or_else(::std::sync::PoisonError::into_inner);
        if buehne::soll_raeumen() {
            if let Some(k) = ablage.as_mut().and_then(|b| b.downcast_mut::<Karte>()) {
                k.ziele = None;
            }
            return;
        }
        let Some(mut a) = buehne::nimm() else { return };
        let passt = ablage.as_ref().and_then(|b| b.downcast_ref::<Karte>()).is_some_and(|k| k.device == device);
        if !passt {
            // Ein Fehler in den Programmen darf das Spiel nicht mitreißen.
            let waechter = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let karte = neu(&device);
            let mut antwort = ::std::pin::pin!(waechter.pop());
            let mut cx = ::std::task::Context::from_waker(::std::task::Waker::noop());
            if let ::std::task::Poll::Ready(Some(fehler)) = ::std::future::Future::poll(antwort.as_mut(), &mut cx) {
                log::warn!("Better Menu: 3D-Grafik nicht verfügbar, es geht einfacher weiter: {fehler}");
                buehne::melde_kaputt();
                return;
            }
            *ablage = Some(::std::boxed::Box::new(karte));
            log::info!("Better Menu: 3D-Grafik bereit");
        }
        let Some(karte) = ablage.as_mut().and_then(|b| b.downcast_mut::<Karte>()) else { return };
        let Some(atlas) = renderer.hud.atlas_texture.clone() else { return };
        a.uniform[buehne::ATLAS_SRGB] = if atlas.format() != atlas.format().remove_srgb_suffix() { 1.0 } else { 0.0 };
        let atlas = atlas.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_mip_level: 0, mip_level_count: Some(1), ..Default::default() });

        let queue: &wgpu::Queue = &renderer.queue;
        let bytes = |v: &[f32]| -> Vec<u8> {
            let mut b = vec![0u8; v.len() * 4];
            b.chunks_exact_mut(4).zip(v).for_each(|(b, f)| b.copy_from_slice(&f.to_le_bytes()));
            b
        };
        queue.write_buffer(&karte.uniform, 0, &bytes(&a.uniform));
        for (b, m) in karte.sichten.iter().zip(&a.schatten) {
            queue.write_buffer(b, 0, &bytes(m));
        }
        let (ab, bis) = (a.stehend.len() as u64, (a.stehend.len() + a.ecken.len()) as u64);
        let vierecke = a.fest + a.durch;
        if vierecke == 0 {
            return;
        }
        if karte.ecken.size() < bis {
            karte.stehend = Default::default();
            let platz = bis.next_power_of_two();
            karte.ecken = device.create_buffer(&wgpu::BufferDescriptor { label: Some("Better Menu"), size: platz, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let zahl = (platz / (buehne::JE_ECKE as u64 * 16)) as u32 + 1;
            let zeiger: Vec<u8> = (0..zahl).flat_map(|i| [0, 1, 2, 0, 2, 3].map(|j| i * 4 + j)).flat_map(u32::to_le_bytes).collect();
            karte.zeiger = device.create_buffer(&wgpu::BufferDescriptor { label: Some("Better Menu"), size: zeiger.len() as u64, usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            queue.write_buffer(&karte.zeiger, 0, &zeiger);
        }
        if !a.stehend.is_empty() && !::std::sync::Arc::ptr_eq(&karte.stehend, &a.stehend) {
            queue.write_buffer(&karte.ecken, 0, &a.stehend);
        }
        karte.stehend = a.stehend.clone();
        queue.write_buffer(&karte.ecken, ab, &a.ecken);
        if karte.ziele.as_ref().is_none_or(|z| z.groesse != a.groesse || z.innen != a.innen) {
            karte.ziele = Some(ziele(&device, a.groesse, a.innen));
        }
        let Some(z) = &karte.ziele else { return };
        let karte = &*karte;

        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("Better Menu") });
        let sicht = wgpu::BindingResource::TextureView;
        let gruppe = |p: &wgpu::RenderPipeline, was: &[(u32, wgpu::BindingResource<'_>)]| {
            let eintraege: Vec<_> = was.iter().map(|(binding, resource)| wgpu::BindGroupEntry { binding: *binding, resource: resource.clone() }).collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("Better Menu"), layout: &p.get_bind_group_layout(0), entries: &eintraege })
        };
        let uni = || (0, karte.uniform.as_entire_binding());
        let nah = || (2, wgpu::BindingResource::Sampler(&karte.nah));
        let lin = || (3, wgpu::BindingResource::Sampler(&karte.lin));
        let leer = wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store };
        fn farbziel<'a>(view: &'a wgpu::TextureView, ops: wgpu::Operations<wgpu::Color>) -> Option<wgpu::RenderPassColorAttachment<'a>> {
            Some(wgpu::RenderPassColorAttachment { view, resolve_target: None, depth_slice: None, ops })
        }
        fn tiefenziel(view: &wgpu::TextureView, neu: bool) -> Option<wgpu::RenderPassDepthStencilAttachment<'_>> {
            Some(wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations { load: if neu { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            })
        }

        for i in 0..7 {
            let ziel = if i < 6 { &z.seiten[i] } else { &z.mond };
            let g = gruppe(&karte.p_schatten, &[(1, sicht(&atlas)), nah(), (11, karte.sichten[i].as_entire_binding())]);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("Better Menu Schatten"), depth_stencil_attachment: tiefenziel(ziel, true), ..Default::default() });
            if (i < 6 && a.mit_feuer) || (i == 6 && a.mit_mond) {
                pass.set_pipeline(&karte.p_schatten);
                pass.set_bind_group(0, &g, &[]);
                pass.set_vertex_buffer(0, karte.ecken.slice(..));
                pass.set_index_buffer(karte.zeiger.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..a.fest * 6, 0, 0..1);
            }
        }
        {
            let g = gruppe(&karte.p_flaeche, &[uni(), (1, sicht(&atlas)), nah()]);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Better Menu Flächen"),
                color_attachments: &[farbziel(&z.farbe, leer), farbziel(&z.normale, leer)],
                depth_stencil_attachment: tiefenziel(&z.tiefe, true),
                ..Default::default()
            });
            pass.set_pipeline(&karte.p_flaeche);
            pass.set_bind_group(0, &g, &[]);
            pass.set_vertex_buffer(0, karte.ecken.slice(..));
            pass.set_index_buffer(karte.zeiger.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..a.fest * 6, 0, 0..1);
        }
        let voll = |enc: &mut wgpu::CommandEncoder, p: &wgpu::RenderPipeline, ziel: &wgpu::TextureView, ops, was: &[(u32, wgpu::BindingResource<'_>)]| {
            let g = gruppe(p, was);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("Better Menu Bild"), color_attachments: &[farbziel(ziel, ops)], ..Default::default() });
            pass.set_pipeline(p);
            pass.set_bind_group(0, &g, &[]);
            pass.draw(0..3, 0..1);
        };
        let schatten = || [(4, sicht(&z.wuerfel)), (5, sicht(&z.mond)), (6, wgpu::BindingResource::Sampler(&karte.vergl))];
        voll(&mut enc, &karte.p_ao, &z.ao, leer, &[uni(), (8, sicht(&z.normale)), (10, sicht(&z.tiefe))]);
        let [s0, s1, s2] = schatten();
        voll(&mut enc, &karte.p_licht, &z.hell, leer, &[uni(), nah(), s0, s1, s2, (7, sicht(&z.farbe)), (8, sicht(&z.normale)), (9, sicht(&z.ao)), (10, sicht(&z.tiefe))]);
        let [s0, s1, s2] = schatten();
        voll(&mut enc, &karte.p_strahlen, &z.strahlen, leer, &[uni(), s0, s1, s2, (10, sicht(&z.tiefe))]);
        voll(&mut enc, &karte.p_spiegel, &z.bild, leer, &[uni(), lin(), (7, sicht(&z.hell)), (8, sicht(&z.normale)), (9, sicht(&z.strahlen)), (10, sicht(&z.tiefe))]);
        if a.durch > 0 {
            let g = gruppe(&karte.p_durch, &[uni()]);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Better Menu Flammen"),
                color_attachments: &[farbziel(&z.bild, wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store })],
                depth_stencil_attachment: tiefenziel(&z.tiefe, false),
                ..Default::default()
            });
            pass.set_pipeline(&karte.p_durch);
            pass.set_bind_group(0, &g, &[]);
            pass.set_vertex_buffer(0, karte.ecken.slice(..));
            pass.set_index_buffer(karte.zeiger.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(a.fest * 6..vierecke * 6, 0, 0..1);
        }
        voll(&mut enc, &karte.p_schwelle, &z.runter[0], leer, &[lin(), (7, sicht(&z.bild))]);
        for i in 1..z.runter.len() {
            voll(&mut enc, &karte.p_runter, &z.runter[i], leer, &[lin(), (7, sicht(&z.runter[i - 1]))]);
        }
        for i in (1..z.runter.len()).rev() {
            voll(&mut enc, &karte.p_hoch, &z.runter[i - 1], wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }, &[lin(), (7, sicht(&z.runter[i]))]);
        }
        let fertig = z.fertig.create_view(&Default::default());
        voll(&mut enc, &karte.p_fertig, &fertig, leer, &[uni(), lin(), (7, sicht(&z.bild)), (8, sicht(&z.runter[0]))]);

        // Ins Bild des Spiels kopieren, sobald es das dort gibt.
        let mut lager = lager.lock().unwrap_or_else(::std::sync::PoisonError::into_inner);
        {
            let (ziel, _, da) = lager.view_sampler_and_revision(&renderer.device, &mut renderer.uploads, &mut enc, a.griff);
            let ziel = ziel.texture();
            if da != 0 && ziel.size() == z.fertig.size() {
                enc.copy_texture_to_texture(z.fertig.as_image_copy(), ziel.as_image_copy(), z.fertig.size());
            }
        }
        queue.submit([enc.finish()]);
    }
    /// Das gewählte Konto, sonst das vom Start.
    fn anmeldung() -> Option<::std::sync::Arc<horizon_client::auth::AuthSession>> {
        ::mod_better_menu::konto::gewaehlt()
            .and_then(|s| s.downcast::<horizon_client::auth::AuthSession>().ok())
            .or_else(horizon_client::auth::current)
    }
    /// Lädt eine Skin-Datei; die Adressen hat das Spiel schon geprüft.
    fn hole_png(url: &str) -> Option<::std::vec::Vec<u8>> {
        use ::std::io::Read;
        let mut daten = ::std::vec::Vec::new();
        ureq::AgentBuilder::new()
            .timeout(::std::time::Duration::from_secs(15))
            .build()
            .get(url)
            .call()
            .ok()?
            .into_reader()
            .take(1 << 20)
            .read_to_end(&mut daten)
            .ok()?;
        Some(daten)
    }
    type Maler = fn(&mut Renderer, &::std::sync::Arc<::std::sync::Mutex<Bildlager>>);
    // Das Menü und das Spiel selbst zeichnen später mit derselben Funktion.
    ::mod_better_menu::buehne::merke_maler(::std::boxed::Box::new(malen as Maler));
    ::mod_better_menu::fahrt::verbinde(::mod_better_menu::fahrt::Bruecke {
        liste: || {
            horizon_protocol::servers::load(&horizon_client::logging::player_dir().join("servers.dat"))
                .into_iter()
                .map(|s| {
                    let bild = s.icon.as_deref().and_then(horizon_client::skins::base64_decode);
                    (s.name, s.ip, bild)
                })
                .collect()
        },
        ping: |adresse| {
            let (json, ms) = horizon_client::net::ping(adresse, ::std::time::Duration::from_secs(5)).ok()?;
            let motd = horizon_client::component::to_text(&json["description"], &mut |s| {
                horizon_client::text::Text::literal(s)
            })
            .plain();
            let spieler = json["players"].as_object().map(|p| {
                let zahl = |n: &str| p.get(n).and_then(|v| v.as_i64()).unwrap_or(0);
                (zahl("online"), zahl("max"))
            });
            let png = json["favicon"]
                .as_str()
                .and_then(|u| u.strip_prefix("data:image/png;base64,"))
                .and_then(|b| horizon_client::skins::base64_decode(&b.replace('\n', "")));
            Some(::mod_better_menu::fahrt::Antwort { motd, json: json["description"].to_string(), spieler, ms: ms as u32, png })
        },
        bild: |png| horizon_client::hud::decode_bytes(png).ok(),
        startkonto: || horizon_client::auth::current().map(|a| a.name.clone()),
        konto: || anmeldung().map(|a| a.name.clone()),
        konto_skin: || {
            let texturen = horizon_client::auth::own_textures(&*anmeldung()?)?;
            Some((hole_png(texturen.skin.as_deref()?)?, texturen.slim))
        },
        name_skin: |name| {
            use horizon_client::skins;
            let wer = skins::NameOrId::Name(name.to_owned());
            let mut sucht = skins::Resolver::new();
            let profil = (0..200).find_map(|_| match sucht.state(&wer) {
                skins::Resolve::Done(p) => Some(p),
                skins::Resolve::Pending => {
                    ::std::thread::sleep(::std::time::Duration::from_millis(100));
                    None
                }
            })??;
            let (wert, siegel) = profil.textures(skins::profile_property_keys())?;
            let texturen = skins::unpack(&wert, siegel, skins::texture_uris());
            Some((profil.name.clone(), hole_png(texturen.skin.as_deref()?)?, texturen.slim))
        },
        haut: |png| {
            let (w, h, rgba) = horizon_client::hud::decode_bytes(png).ok()?;
            horizon_client::skins::process_legacy_skin(w, h, &rgba)
        },
        hochladen: |png, schmal| {
            // Derselbe Weg wie im Launcher von Mojang: nur an Mojang, nur wenn man es zweimal anklickt.
            let konto = anmeldung().ok_or(::mod_better_menu::sprache::t("Du bist gerade nicht angemeldet.", "You are not signed in."))?;
            let grenze = "better-menu-7f3a91c2d85e";
            let mut inhalt = format!(
                "--{grenze}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{}\r\n--{grenze}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n",
                if schmal { "slim" } else { "classic" }
            )
            .into_bytes();
            inhalt.extend_from_slice(png);
            inhalt.extend_from_slice(format!("\r\n--{grenze}--\r\n").as_bytes());
            let antwort = ureq::AgentBuilder::new()
                .timeout(::std::time::Duration::from_secs(20))
                .redirects(0)
                .build()
                .post("https://api.minecraftservices.com/minecraft/profile/skins")
                .set("Authorization", &format!("Bearer {}", konto.access_token()))
                .set("Content-Type", &format!("multipart/form-data; boundary={grenze}"))
                .send_bytes(&inhalt);
            match antwort {
                Ok(a) if a.status() == 200 => Ok(()),
                Err(ureq::Error::Status(401 | 403, _)) => Err(::mod_better_menu::sprache::t("Mojang lehnt die Anmeldung ab. Starte Horizon neu.", "Mojang rejected the sign-in. Restart Horizon.").into()),
                Err(ureq::Error::Status(429, _)) => Err(::mod_better_menu::sprache::t("Zu oft gewechselt. Warte ein paar Minuten.", "Changed too often. Wait a few minutes.").into()),
                Ok(a) => Err(format!("Mojang: {} ({})", ::mod_better_menu::sprache::t("abgelehnt", "refused"), a.status())),
                Err(ureq::Error::Status(n, _)) => Err(format!("Mojang: {} ({n})", ::mod_better_menu::sprache::t("abgelehnt", "refused"))),
                Err(_) => Err(::mod_better_menu::sprache::t("Keine Verbindung zu Mojang.", "Cannot reach Mojang.").into()),
            }
        },
    });
    if ::mod_better_menu::wahl::aus() {
        return ::core::ops::ControlFlow::Continue(());
    }
    // Nur das leere Hauptmenü wird ersetzt; Optionen, Hinweise und Fehler bleiben, wie sie sind.
    let haupt = laden
        .menu
        .title
        .as_ref()
        .is_some_and(|t| matches!(t.mode, horizon_client::title::Mode::Main));
    if !haupt || laden.menu.options_open || laden.menu.win.is_some() || laden.menu.pending.is_some() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let Some(gui) = &laden.gui else {
        return ::core::ops::ControlFlow::Continue(());
    };
    // Das allererste Bild zeichnet das Spiel, das dabei auch sein Fenster zeigt.
    let Some(size) = laden.renderer.as_ref().filter(|_| laden.shown).map(|r| [r.config.width, r.config.height]) else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let mut leinwand = HudBatch::new(size, laden.settings.gui_scale_inputs());
    let batch = &mut leinwand;
    // Dasselbe Lager wie später im Menü, gerechnet von der Grafikkarte, in einer eigenen Textur.
    let gr = laden.renderer.as_ref().map(|r| [r.config.width, r.config.height]);
    let mut bilder = ::mod_better_menu::buehne::FRUEH.lock().unwrap_or_else(::std::sync::PoisonError::into_inner);
    let Some(bilder) = bilder
        .get_or_insert_with(|| ::std::boxed::Box::new(horizon_client::hud::dynamic_textures::DynamicTextures::default()))
        .downcast_mut::<horizon_client::hud::dynamic_textures::DynamicTextures>()
    else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let name = ::mod_better_menu::buehne::BILD;
    let mut frisch = false;
    if let Some(gr) = gr
        && gr[0] > 0
        && gr[1] > 0
        && bilder.lookup(name).is_none_or(|(_, da)| da != gr)
        && let Ok(id) = mod_api::Identifier::parse(name)
    {
        frisch = true;
        let schwarz = [3u8, 5, 9, 255].repeat(gr[0] as usize * gr[1] as usize);
        let wem = Some("better_menu");
        let ergebnis = if bilder.lookup(name).is_some() {
            bilder.update(wem, &id, gr, &schwarz)
        } else {
            bilder.create(&gui.atlas, wem, &id, gr, &schwarz)
        };
        if let Err(fehler) = ergebnis {
            log::warn!("Better Menu: {fehler}");
        }
    }
    ::mod_better_menu::buehne::melde_moeglich();
    let vierecke = match bilder.lookup(name) {
        Some((griff, gr)) if ::mod_better_menu::buehne::moeglich() => {
            let q = ::mod_better_menu::fahrt::fruehstart(batch.width, batch.height, laden.progress.fraction());
            let atlas = &gui.atlas;
            ::mod_better_menu::buehne::loese(&|n| atlas.gui_lookup(n).or_else(|| atlas.gui_lookup(::mod_better_menu::skin::ersatz(n)?)).map(|r| [r.u0, r.v0, r.u1, r.v1]), gr, griff);
            let (w, h) = (batch.width, batch.height);
            let ab = batch.vertices.len();
            batch.quad([[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], horizon_client::hud::rgba(255, 255, 255, 255));
            batch.blend_since(ab, horizon_client::hud::Blend::DynamicTexture(griff));
            // Eine eben erst angelegte Textur gibt es auf der Grafikkarte ab dem nächsten Bild.
            if !frisch && let Some(renderer) = laden.renderer.as_mut() {
                malen(renderer, &bilder.gpu_store());
            }
            batch.dynamic_commands = bilder.take_commands();
            batch.dynamic_store = Some(bilder.gpu_store());
            q
        }
        _ => ::mod_better_menu::fahrt::fruehbild(batch.width, batch.height, laden.progress.fraction()),
    };
    for (ecken, argb) in vierecke {
        let [a, r, g, b] = argb.to_be_bytes();
        batch.fill_quad(&gui.atlas, ecken, horizon_client::hud::rgba(r, g, b, a));
    }
    // Der Rest von `Loading::draw`, wie ihn das Spiel macht.
    laden.menu.frame_drawn((batch.width, batch.height));
    let mut frame = loading_frame(&leinwand);
    frame.yaw = laden.panorama_rotation.update(
        laden.started.elapsed().as_secs_f32(),
        laden.settings.file.double("panoramaScrollSpeed") as f32,
    );
    if let Some(renderer) = &mut laden.renderer {
        match renderer.render(&frame) {
            Ok(true) => laden.title_drawn = true,
            Ok(false) => {}
            Err(e) => log::warn!("Better Menu: loading screen frame failed: {e}"),
        }
    }
    ::core::ops::ControlFlow::Break(())
}
