//! Game-owned menu backgrounds. Resolve each scene once, share inherited
//! textures, and remember failures until the menu is released or replaced.
use hzr_menu::{Background, Bundle, Scene};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone)]
pub(super) struct Layer {
    pub group: wgpu::BindGroup,
    pub mode: f32,
    pub tint: [f32; 4],
}

#[derive(Default)]
pub(super) struct Cache {
    bundle: Option<Arc<Bundle>>,
    scenes: HashMap<Scene, Option<Layer>>,
    sources: HashMap<Background, Option<Layer>>,
}

impl Cache {
    pub fn loaded(&self) -> bool {
        self.bundle.is_some()
    }

    pub fn get(
        &mut self,
        scene: Scene,
        upload: impl Fn(Pixels) -> wgpu::BindGroup,
    ) -> Option<Layer> {
        let menu = hzr_menu::active()?;
        if self
            .bundle
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, &menu))
        {
            *self = Self {
                bundle: Some(menu.clone()),
                ..Default::default()
            };
        }
        self.scenes
            .entry(scene)
            .or_insert_with(|| {
                menu.backgrounds(scene).find_map(|source| {
                    self.sources
                        .entry(source.clone())
                        .or_insert_with(|| {
                            let pixels = Pixels::load(&menu, &source)?;
                            let mode = if pixels.cube {
                                1.
                            } else if source.panorama {
                                2.
                            } else if source.tile {
                                3.
                            } else {
                                4.
                            };
                            Some(Layer {
                                group: upload(pixels),
                                mode,
                                tint: source.tint.map(|v| v as f32 / 255.),
                            })
                        })
                        .clone()
                })
            })
            .clone()
    }
}

pub(super) struct Pixels {
    pub width: u32,
    pub height: u32,
    pub cube: bool,
    pub data: Vec<u8>,
}

impl Pixels {
    fn load(menu: &Bundle, source: &Background) -> Option<Self> {
        if let Some(faces) = &source.faces
            && let Some(cube) = Self::cube(menu, faces)
        {
            return Some(cube);
        }
        Self::image(menu, &source.image, None)
    }

    // One face is decoded at a time. Five distinct scenes cost at most
    // 5 * 1536² * 4 bytes of GPU memory (a cube takes 6 * 512² * 4).
    fn cube(menu: &Bundle, names: &[String; 6]) -> Option<Self> {
        let mut data = Vec::new();
        let mut size = 0;
        let mut original_side = 0;
        for name in names {
            let face = Self::image(menu, name, Some(&mut original_side))?;
            size = face.width;
            data.extend_from_slice(&face.data);
        }
        Some(Self {
            width: size,
            height: size,
            cube: true,
            data,
        })
    }

    fn image(menu: &Bundle, name: &str, face_size: Option<&mut u32>) -> Option<Self> {
        let bytes = menu.background_bytes(name)?;
        let (w, h, rgba) = crate::hud::decode_image_bytes(&bytes).ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let limit = if let Some(side) = face_size {
            if w != h || (*side != 0 && w != *side) {
                return None;
            }
            *side = w;
            512u32
        } else {
            1536
        };
        let longest = w.max(h);
        let mut image = Self {
            width: w,
            height: h,
            cube: false,
            data: rgba,
        };
        if longest > limit {
            let width = (w as u64 * limit as u64 / longest as u64).max(1) as u32;
            let height = (h as u64 * limit as u64 / longest as u64).max(1) as u32;
            let mut data = Vec::with_capacity((width * height * 4) as usize);
            for y in 0..height {
                let row = (y as usize * h as usize / height as usize) * w as usize;
                for x in 0..width {
                    let i = (row + x as usize * w as usize / width as usize) * 4;
                    data.extend_from_slice(&image.data[i..i + 4]);
                }
            }
            image = Self {
                width,
                height,
                cube: false,
                data,
            };
        }
        Some(image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::test_gpu;
    use std::fs;
    use wgpu::*;

    // Owns the global game menu for the duration of this isolated test.
    #[test]
    #[ignore = "requires GPU and exclusive menu activation"]
    fn menu_background_pixels() {
        let _lock = test_gpu::lock();
        let (adapter, device, queue) = test_gpu::optional_device().expect("GPU required");
        println!("Menu GPU: {:?}", adapter.get_info());
        let root = std::env::temp_dir().join(format!("nclr-background-gpu-{}", std::process::id()));
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::create_dir_all(root.join("customization")).unwrap();
        let mut names = Vec::new();
        for i in 0..7 {
            let name = format!("assets/{i}.png");
            let mut png = png::Encoder::new(fs::File::create(root.join(&name)).unwrap(), 1, 1);
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.write_header()
                .unwrap()
                .write_image_data(&[20 + i * 30, 42, 70, 255])
                .unwrap();
            names.push(format!("\"{name}\""));
        }
        fs::write(root.join("assets/bad.jpg"), b"bad").unwrap();
        let page = |id: &str, kind: &str, image: &str, faces: &[String]| {
            format!(
                r#"{{"id":"{id}","name":"{id}","items":[{{"id":"bg","kind":"{kind}","rect":[0,0,640,360],"props":{{"image":"{image}"}},"frames":[{}]}}]}}"#,
                faces.join(",")
            )
        };
        let pages = [
            page("title", "background", "assets/6.png", &[]),
            page("options_screen", "background", "assets/bad.jpg", &[]),
            page("realms_main_screen", "background", "assets/3.png", &[])
                .replace("\"image\":", "\"tile\":\"1\",\"image\":"),
            page("select_world_screen", "panorama", "", &names[..6]),
            page(
                "join_multiplayer_screen",
                "panorama",
                "assets/0.png",
                &[
                    names[6].clone(),
                    names[5].clone(),
                    names[4].clone(),
                    names[3].clone(),
                    names[2].clone(),
                    "\"assets/bad.jpg\"".into(),
                ],
            ),
        ];
        fs::write(
            root.join("customization/studio.json"),
            format!(
                r#"{{"version":1,"variables":{{}},"pages":[{}]}}"#,
                pages.join(",")
            ),
        )
        .unwrap();
        hzr_menu::activate(&root, "", "");
        let format = TextureFormat::Rgba8Unorm;
        let mut renderer = super::super::Panorama::new(
            &device,
            format,
            Arc::new(super::super::Faces::colour([10, 42, 70, 255])),
        );
        let extent = Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        };
        let texture = |format| {
            device.create_texture(&TextureDescriptor {
                label: None,
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let target = texture(format);
        let color = target.create_view(&Default::default());
        let depth = texture(TextureFormat::Depth32Float).create_view(&Default::default());
        let buffer = device.create_buffer(&BufferDescriptor {
            label: None,
            size: 256,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        for (scene, yaw, pitch, red) in [
            (None, 0., 0., 10),
            (Some(Scene::Title), 0., 0., 200),
            (Some(Scene::Options), 0., 0., 200),
            (Some(Scene::Realms), 0., 0., 110),
            (Some(Scene::Multiplayer), 0., 0., 20),
            (Some(Scene::Worlds), 0., 0., 140),
            (Some(Scene::Worlds), 180., 0., 170),
            (Some(Scene::Worlds), -90., 0., 20),
            (Some(Scene::Worlds), 90., 0., 50),
            (Some(Scene::Worlds), 0., -90., 80),
            (Some(Scene::Worlds), 0., 90., 110),
        ] {
            renderer.prepare(&device, &queue, 1, 1, yaw, pitch, scene);
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: &color,
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations::default(),
                    })],
                    depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                        view: &depth,
                        depth_ops: Some(Operations::default()),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                renderer.draw(&mut pass);
            }
            encoder.copy_texture_to_buffer(
                target.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(256),
                        rows_per_image: None,
                    },
                },
                extent,
            );
            queue.submit([encoder.finish()]);
            buffer.map_async(MapMode::Read, .., |r| r.unwrap());
            device.poll(PollType::wait_indefinitely()).unwrap();
            assert_eq!(
                &buffer.get_mapped_range(..).unwrap()[..4],
                &[red, 42, 70, 255],
                "{scene:?} yaw={yaw}, pitch={pitch}"
            );
            buffer.unmap();
        }
        assert_eq!(renderer.custom.sources.len(), 5);
        renderer.release();
        assert!(renderer.custom.sources.is_empty());
        fs::remove_file(root.join("assets/6.png")).unwrap();
        renderer.prepare(&device, &queue, 1, 1, 0., 0., Some(Scene::Options));
        assert!(renderer.selected.is_none() && renderer.cube.is_some());
        hzr_menu::activate(std::path::Path::new(""), "", "");
        fs::remove_dir_all(root).unwrap();
    }
}
