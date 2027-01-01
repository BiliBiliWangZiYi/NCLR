use super::*;

fn path(tile_folder: &str, [x, z]: GridPosition) -> ConfigPath {
    ConfigPath::new(&format!("{tile_folder}/{x}_{z}.bin")).expect("numeric map tile")
}

pub(super) fn tile_folder(local: bool, world: &str, dim: &str) -> String {
    let hash = |s: &str| {
        s.bytes().fold(0xcbf29ce484222325u64, |v, b| {
            (v ^ b as u64).wrapping_mul(0x100000001b3)
        })
    };
    format!(
        "maps/v1/{}{:016x}/{:016x}",
        if local { "w" } else { "s" },
        hash(world),
        hash(dim)
    )
}

pub(super) fn pixel_index(x: i32, z: i32) -> usize {
    (z.rem_euclid(TILE_SIDE) * TILE_SIDE + x.rem_euclid(TILE_SIDE)) as usize
}

impl Atlas {
    pub(super) fn load_tile(&mut self, host: &dyn ClientHost, key: GridPosition) {
        if let Some(tile) = self.tiles.get_mut(&key) {
            tile.last = self.tick;
            return;
        }
        let file = path(&self.tile_folder, key);
        let pixels = if let Some(bytes) = self
            .writer
            .as_ref()
            .and_then(|writer| writer.read(file.as_str()))
        {
            bytes
        } else {
            match host.data_files().stat(&file) {
                Ok(None) => vec![],
                Ok(Some(_)) => match host.data_files().read(&file) {
                    Ok(v) if v.len() == TILE_BYTES => v,
                    _ => {
                        self.save_failed = true;
                        return;
                    }
                },
                Err(_) => {
                    self.save_failed = true;
                    return;
                }
            }
        };
        self.tiles.insert(
            key,
            Tile {
                pixels,
                dirty: false,
                last: self.tick,
            },
        );
    }

    pub(super) fn save(&mut self, host: &dyn ClientHost, limit: usize) {
        if self.writer.is_none()
            && let Some(&write) = MAP_WRITE.get()
        {
            self.writer = crate::map_writer::Writer::start(move |file, pixels| {
                write(&ConfigPath::new(file).unwrap(), pixels)
            })
            .ok();
        }
        if let Some(writer) = &self.writer {
            self.save_failed |= !writer.retry_failed();
        }
        for (&key, tile) in self
            .tiles
            .iter_mut()
            .filter(|(_, tile)| tile.dirty)
            .take(limit)
        {
            let file = path(&self.tile_folder, key);
            if let Some(writer) = &self.writer {
                // Regular saves can wait if the queue's full
                // Switching layers needs the whole snapshot
                if limit != usize::MAX && writer.len() >= 128 {
                    break;
                }
                if writer.enqueue(file.as_str(), &tile.pixels) {
                    tile.dirty = false;
                    continue;
                }
                self.save_failed = true;
            }
            if host.data_files().write(&file, &tile.pixels).is_ok() {
                tile.dirty = false;
            } else {
                self.save_failed = true;
                break;
            }
        }
    }

    pub(super) fn store_cave(
        &mut self,
        host: &dyn ClientHost,
        [cx, cz]: GridPosition,
        pixels: [u8; 256],
    ) {
        let (x, z) = (cx * 16, cz * 16);
        let Some(tile) = self.writable_tile(host, x, z) else {
            return;
        };
        let mut changed_pixels = false;
        for row in 0..16 {
            let start = pixel_index(x, z + row as i32);
            let line = &pixels[row * 16..row * 16 + 16];
            if &tile.pixels[start..start + 16] != line {
                tile.pixels[start..start + 16].copy_from_slice(line);
                tile.dirty = true;
                changed_pixels = true;
            }
        }
        self.texture_dirty |= changed_pixels;
    }

    pub(super) fn record_surface(&mut self, host: &dyn ClientHost, [cx, cz]: GridPosition) {
        let (x, z) = (cx * 16, cz * 16);
        let columns: Vec<_> = (-1..16)
            .flat_map(|j| (-1..16).map(move |i| (x + i, z + j)))
            .collect();
        let Ok(surface) = host.client_surface_columns(&columns, Heightmap::MotionBlocking) else {
            return;
        };
        if surface.len() != columns.len() || surface[18].is_none() {
            return;
        }
        let Some(tile) = self.writable_tile(host, x, z) else {
            return;
        };
        let mut changed_pixels = false;
        let facts = host.block_states();
        // Check north and west across chunk borders
        // Shade water by depth
        let colors: Vec<u8> = surface
            .iter()
            .map(|column| {
                column
                    .as_ref()
                    .and_then(|column| facts.map_color(column.block.clone()))
                    .unwrap_or(0)
            })
            .collect();
        let water: Vec<_> = columns
            .iter()
            .zip(&colors)
            .filter_map(|(&pos, &color)| (color == 12).then_some(pos))
            .collect();
        let mut ocean_floor = if water.is_empty() {
            Vec::new()
        } else {
            host.client_surface_heights(&water, Heightmap::OceanFloor)
                .unwrap_or_default()
        }
        .into_iter();
        for (i, column) in surface.iter().enumerate() {
            let Some(column) = column else { continue };
            let mut color = colors[i];
            let depth = if color == 12 {
                ocean_floor.next().flatten().map(|b| column.height - b)
            } else {
                None
            };
            if i < 17 || i % 17 == 0 {
                continue;
            }
            let (bx, bz) = columns[i];
            let rise = |offset: usize| {
                surface[i - offset]
                    .as_ref()
                    .map_or(0, |n| (column.height - n.height).clamp(-3, 3))
            };
            let slope = 2 * rise(17) + rise(1);
            let shade = if let Some(depth) = depth {
                match depth {
                    0..=2 => 3,
                    3..=5 => 2,
                    6..=11 => 1,
                    _ => 0,
                }
            } else {
                match slope {
                    ..=-5 => 0,
                    -4..=-1 => 1,
                    0 => 2,
                    _ => 3,
                }
            };
            // Two spare colors let us keep biome tints on old maps
            if color == 1 || color == 7 {
                if ["taiga", "snowy", "grove", "windswept"]
                    .iter()
                    .any(|name| column.biome.contains(name))
                {
                    color = if color == 1 { 62 } else { 63 };
                }
            }
            let pixel = color * 4 + shade;
            let slot = &mut tile.pixels[pixel_index(bx, bz)];
            if *slot != pixel {
                *slot = pixel;
                tile.dirty = true;
                changed_pixels = true;
            }
        }
        self.texture_dirty |= changed_pixels;
    }

    fn writable_tile(&mut self, host: &dyn ClientHost, x: i32, z: i32) -> Option<&mut Tile> {
        let key = [x.div_euclid(TILE_SIDE), z.div_euclid(TILE_SIDE)];
        self.load_tile(host, key);
        let tile = self.tiles.get_mut(&key)?;
        if tile.pixels.is_empty() {
            tile.pixels.resize(TILE_BYTES, 0);
        }
        Some(tile)
    }
}
