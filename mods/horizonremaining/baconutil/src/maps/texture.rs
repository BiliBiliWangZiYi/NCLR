use super::*;
use super::{font::upload_font, storage::pixel_index};

impl Atlas {
    pub(super) fn viewport(&self) -> Viewport {
        // Line up with the world grid so zooming out doesn't shift the samples
        let zoom = if self.open {
            self.zoom.max(0)
        } else {
            // The 768px map needs coarser samples at 0.5x to fit the atlas
            let session = data();
            i32::from(
                session.prefs.map_zoom < 0 && !(self.band.is_some() && session.prefs.cave_zoom),
            )
        };
        let stride = if self.open { 128 << zoom } else { 32 << zoom };
        let center = if self.open {
            self.center
        } else {
            self.location
        };
        Viewport {
            anchor: center.map(|v| (v / stride as f64).round() as i32 * stride),
            zoom,
            full: self.open,
        }
    }

    pub(super) fn upload(&mut self, host: &mut dyn ClientHost) {
        if !self.font_ready {
            self.font_ready = upload_font(host);
        }
        let palette = *self.palette.get_or_insert_with(|| {
            let blocks = host.block_states();
            palette::load(|packed| blocks.map_color_rgba(packed))
        });
        let view = self.viewport();
        let Viewport {
            anchor: center,
            zoom,
            full,
        } = view;
        let side = if full {
            WORLD_TEXTURE_SIZE
        } else {
            MINIMAP_TEXTURE_SIZE
        };
        let step = 2f64.powi(zoom);
        let coords = |c: i32| {
            (0..side)
                .map(|i| c + ((i - side / 2) as f64 * step).floor() as i32)
                .collect::<Vec<_>>()
        };
        let xs = coords(center[0]);
        let zs = coords(center[1]);
        let mut pixels = vec![0u8; (side * side * 4) as usize];
        let mut reads = 0;
        let mut retry = false;
        for tz in zs[0].div_euclid(TILE_SIDE)..=zs.last().unwrap().div_euclid(TILE_SIDE) {
            let top = zs.partition_point(|&z| z < tz * TILE_SIDE);
            let bottom = zs.partition_point(|&z| z < (tz + 1) * TILE_SIDE);
            for tx in xs[0].div_euclid(TILE_SIDE)..=xs.last().unwrap().div_euclid(TILE_SIDE) {
                let key = [tx, tz];
                if !self.tiles.contains_key(&key) {
                    if reads >= 6 {
                        retry = true;
                        continue;
                    }
                    reads += 1;
                }
                self.load_tile(host, key);
                let Some(tile) = self.tiles.get(&key) else {
                    continue;
                };
                if tile.pixels.is_empty() {
                    continue;
                }
                let left = xs.partition_point(|&x| x < tx * TILE_SIDE);
                let right = xs.partition_point(|&x| x < (tx + 1) * TILE_SIDE);
                for row in top..bottom {
                    for col in left..right {
                        let pixel = tile.pixels[pixel_index(xs[col], zs[row])];
                        if pixel == 0 {
                            continue;
                        }
                        let offset = (row * side as usize + col) * 4;
                        let color = if self.band.is_some() && pixel == 1 {
                            [19, 18, 22, 255]
                        } else {
                            palette[pixel as usize]
                        };
                        pixels[offset..offset + 4].copy_from_slice(&color);
                    }
                }
            }
        }
        let id = Identifier::parse(IMAGE).unwrap();
        let texture_size = side as u32;
        self.texture_ready = host
            .update_dynamic_texture(&id, texture_size, texture_size, &pixels)
            .or_else(|_| host.create_dynamic_texture(&id, texture_size, texture_size, &pixels))
            .is_ok();
        self.uploaded_view = self.texture_ready.then_some(view);
        self.texture_dirty = retry;
    }
}
