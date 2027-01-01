// For Horizon (a module of `game::client_ambient`): the client's game as the editor sees it, and
// the editor's windows in the game's interface batch.

use super::Game;
use horizon_client::hud::{Blend, HudBatch, HudVertex};
use horizon_world::registry::BlockStateId;
use mod_api::ClientHost;
use mod_buildedit::api::{Client, Hit, Ray};
use mod_buildedit::editor::{self, paint};
use mod_buildedit::world::blocks::Blocks;
use mod_buildedit::world::states::{Block, State, States, is};
use mod_buildedit::world::{Bounds, P, S};
use std::collections::HashMap;
use std::sync::Arc;

/// Chunks as they were: the game copies one before it changes it.
struct Snapshot(HashMap<(i32, i32), Arc<horizon_client::chunk::Chunk>>);
impl Blocks for Snapshot {
    fn get(&self, p: P) -> u32 {
        self.0.get(&(p[0] >> 4, p[2] >> 4)).filter(|c| c.section_index(p[1]).is_some()).map_or(0, |c| c.get(p[0], p[1], p[2]))
    }
    fn section(&self, s: S, out: &mut [u32; 4096]) -> bool {
        let Some((c, n)) = self.0.get(&(s[0], s[2])).and_then(|c| Some((c, c.section_index(s[1] * 16)?))) else { return false };
        c.sections[n].unpack(out);
        true
    }
    fn biome(&self, p: P) -> u16 {
        self.0.get(&(p[0] >> 4, p[2] >> 4)).map_or(0, |c| c.biome(p[0], p[1], p[2]))
    }
}

struct Here<'a, 'b>(&'a mut Game<'b>);

impl Client for Here<'_, '_> {
    fn host(&mut self) -> &mut dyn ClientHost {
        &mut *self.0
    }
    fn focused(&mut self) -> bool {
        self.0.window_focused()
    }
    fn texture(&mut self, name: &str, at: Option<[u32; 2]>, size: [u32; 2], rgba: &[u8]) -> Result<(), String> {
        const OWNER: Option<&str> = Some(mod_buildedit::ID);
        let id = mod_api::Identifier::parse(name).map_err(|e| format!("{e:?}"))?;
        let textures = &mut self.0.dynamic_textures;
        match at {
            Some(at) => textures.update_region(OWNER, &id, at, size, rgba),
            None => {
                let _ = textures.free(OWNER, &id);
                if rgba.is_empty() {
                    return Ok(());
                }
                textures.create(&self.0.gui.atlas, OWNER, &id, size, rgba)
            }
        }
        .map_err(|e| format!("{e:?}"))
    }
    fn eye(&mut self) -> Option<([f64; 3], f32, f32)> {
        let g = &*self.0;
        let (p, part) = (g.player.as_ref()?.position, g.clock.camera_fraction());
        let (from, high) = (g.previous_position, f64::from(g.previous_eye) + f64::from(g.eye - g.previous_eye) * part);
        let at = |a: f64, b: f64| a + (b - a) * part;
        Some(([at(from.x, p.x), at(from.y, p.y) + high, at(from.z, p.z)], g.yaw, g.pitch))
    }
    fn sky_time(&mut self) -> Option<i64> {
        let g = &*self.0;
        g.dimension_type().default_clock.clone().map(|c| g.named_clock_time(&c))
    }
    fn sprint(&mut self, flip: bool) -> Option<bool> {
        use horizon_client::keymapping::{KeyAction, SPRINT};
        let g = &mut *self.0;
        if !g.settings.toggle_sprint {
            return None;
        }
        // A screen that opens lets go of the key, and flips it once more when it closes. This one
        // goes on with the key as it was, and leaves it as it is.
        let sprint = &mut g.toggles.0[SPRINT];
        if sprint.should_restore_state_on_screen_closed(true) {
            sprint.is_down = true;
        }
        if flip {
            g.toggles.key(SPRINT, KeyAction::Press, false, true);
        }
        let on = g.toggles.is_down(SPRINT);
        // The game reads the toggled key from here once the editor is shut.
        let key = winit::keyboard::KeyCode::ControlLeft;
        if on { g.keys.insert(key) } else { g.keys.remove(&key) };
        Some(on)
    }
    fn go(&mut self, by: [f64; 3], yaw: f32, pitch: f32) {
        let g = &mut *self.0;
        (g.yaw, g.pitch) = (yaw, pitch);
        let far = by.iter().map(|v| v * v).sum::<f64>().sqrt();
        if far < 1e-9 || g.integrated.is_none() || g.riding.is_some() {
            return;
        }
        let mut part = 1.0;
        if !editor::passes()
            && let Some(eye) = g.eye_position()
        {
            // As far as the head and the feet are free.
            let dir = by.map(|v| v / far);
            for low in [0.0, 0.8, 1.5] {
                if let Some(h) = g.clip_ray([eye[0], eye[1] - low, eye[2]], dir, far + 0.5) {
                    let free = (0..3).map(|i| (h.point[i] - eye[i] + if i == 1 { low } else { 0.0 }).powi(2)).sum::<f64>().sqrt() - 0.5;
                    part = f64::min(part, (free / far).max(0.0));
                }
            }
        }
        let by = horizon_core::geometry::Vec3::new(by[0] * part, by[1] * part, by[2] * part);
        let Some(p) = g.player.as_mut() else { return };
        p.position = p.position.add_vector(by);
        p.old_position = p.old_position.add_vector(by);
        g.previous_position = g.previous_position.add_vector(by);
    }
    fn in_world(&self) -> bool {
        self.0.player.is_some()
    }
    fn world(&self) -> String {
        self.0.integrated.as_ref().map_or_else(|| "server".to_owned(), |i| format!("own/{}", i.save_folder))
    }
    fn own_world(&self) -> bool {
        self.0.integrated.is_some()
    }
    fn dimension(&self) -> String {
        self.0.dim.id().to_owned()
    }
    fn state(&self, p: P) -> u32 {
        self.0.world.block(p[0], p[1], p[2]).0
    }
    fn section(&self, s: S, out: &mut [u32; 4096]) -> bool {
        let Some(chunk) = self.0.world.chunks.get(&(s[0], s[2])) else { return false };
        let Some(n) = chunk.section_index(s[1] * 16) else { return false };
        chunk.sections[n].unpack(out);
        true
    }
    fn ray(&self, ray: Ray, reach: f64) -> Option<Hit> {
        let h = self.0.clip_ray(ray.from, ray.dir, reach)?;
        Some(Hit { pos: h.pos, face: h.face, point: h.point })
    }
    fn snapshot(&self, b: Bounds) -> Arc<dyn Blocks> {
        let (all, x, z) = (&self.0.world.chunks, b.min[0] >> 4..=b.max[0] >> 4, b.min[2] >> 4..=b.max[2] >> 4);
        // Copies may stand further apart than any world is loaded: then it goes over what there is.
        if (i64::from(*x.end()) - i64::from(*x.start())) * (i64::from(*z.end()) - i64::from(*z.start())) > all.len() as i64 {
            return Arc::new(Snapshot(all.iter().filter(|c| x.contains(&c.0.0) && z.contains(&c.0.1)).map(|(k, c)| (*k, c.clone())).collect()));
        }
        Arc::new(Snapshot(z.flat_map(|z| x.clone().map(move |x| (x, z))).filter_map(|k| Some((k, all.get(&k)?.clone()))).collect()))
    }
    fn biomes(&self) -> Vec<String> {
        self.0.worker_context().biomes.list.iter().map(|b| b.name.to_string()).collect()
    }
    fn biome_colors(&self) -> Vec<[u32; 3]> {
        let all = &self.0.worker_context().biomes;
        (all.list.iter().enumerate()).map(|(i, b)| [all.grass(i as u16, 0.0, 0.0), b.foliage, b.water]).collect()
    }
    fn item_models(&self) -> Vec<String> {
        let items = self.0.res.items();
        let mut all: Vec<(bool, String)> = (self.0.armor_stand_assets.root.list_under("assets", &["items"]).iter())
            .filter_map(|f| f.strip_prefix("assets/")?.strip_suffix(".json")?.split_once("/items/"))
            .map(|(space, name)| format!("{space}:{name}"))
            .map(|m| (items.get(&m).is_some(), m))
            .collect();
        all.sort();
        all.dedup();
        all.into_iter().map(|m| m.1).collect()
    }
    fn open_folder(&mut self, folder: &std::path::Path) -> Result<(), String> {
        horizon_client::desktop::open_path(folder).map_err(|e| e.to_string())
    }
    fn biome(&self, p: P) -> u16 {
        self.0.world.chunks.get(&(p[0] >> 4, p[2] >> 4)).map_or(0, |c| c.biome(p[0], p[1], p[2]))
    }
    fn states(&self) -> States {
        use horizon_world::registry::BlockRegistry;
        let registry: &BlockRegistry = self.0.pack.assets.registry;
        let facts = self.0.res.facts();
        let mut names: HashMap<String, u32> = HashMap::new();
        let blocks = registry
            .block_names()
            .enumerate()
            .map(|(i, id)| {
                names.insert(id.to_owned(), i as u32);
                Block {
                    id: id.to_owned(),
                    name: horizon_client::lang::get(&format!("block.{}", id.replace(':', "."))),
                    default: registry.default_state(id).map_or(0, |s| s.0),
                    states: Vec::new(),
                    item: self.0.res.items().get(id).is_some(),
                }
            })
            .collect();
        let states = (0..registry.len() as u32)
            .map(|i| {
                let Some(s) = registry.state(BlockStateId(i)) else { return State { block: u32::MAX, properties: Vec::new(), is: is::AIR } };
                let f = facts.get(BlockStateId(i));
                let air = ["minecraft:air", "minecraft:cave_air", "minecraft:void_air"].contains(&s.name.as_str());
                let bits = [
                    (air, is::AIR),
                    (f.legacy_solid, is::SOLID),
                    (f.full_collision, is::FULL),
                    (f.solid_render, is::OPAQUE),
                    (["minecraft:water", "minecraft:lava"].contains(&s.name.as_str()), is::FLUID),
                    (f.waterlogged, is::WATERLOGGED),
                    (f.block_entity, is::DATA),
                    (f.replaceable, is::REPLACEABLE),
                ];
                State {
                    block: names.get(&s.name).copied().unwrap_or(u32::MAX),
                    properties: s.properties.iter().map(|(k, v)| (k.to_string().into(), v.to_string().into())).collect(),
                    is: bits.iter().filter(|b| b.0).fold(0, |a, b| a | b.1),
                }
            })
            .collect();
        let items = self.0.res.items();
        let stacks: Vec<_> = registry.block_names().filter_map(|id| Some((id.to_owned(), items.get(id)?.max_stack))).collect();
        States::new(states, blocks).with_tags(items.block_tags.iter().map(|(name, ids)| (name, ids.iter()))).with_stacks(stacks.into_iter())
    }
    fn pending(&self) -> usize {
        self.0.world.dirty_light.len() + self.0.streaming.pending() + usize::from(self.0.streaming.busy()) + usize::from(!self.0.world.dirty_sections.is_empty())
    }
}

pub(crate) fn frame(game: &mut Game<'_>) {
    static LOG: std::sync::Once = std::sync::Once::new();
    LOG.call_once(|| {
        mod_buildedit::logger::connect(|level, line| match level {
            1 => log::error!("[buildedit] {line}"),
            2 => log::warn!("[buildedit] {line}"),
            _ => log::info!("[buildedit] {line}"),
        })
    });
    editor::config::OWN_WORLD.store(game.integrated.is_some(), std::sync::atomic::Ordering::Relaxed);
    crate::game::remote::buildedit_ingame::frame(game);
    editor::frame(&mut Here(game));
    super::buildedit_ghosts::frame(game);
    super::buildedit_water::frame(game);
}

pub(crate) fn windows(game: &Game<'_>, batch: &mut HudBatch) {
    if !editor::is_open() {
        return;
    }
    let frame = paint::FRAME.lock().unwrap_or_else(|e| e.into_inner());
    let scale = 1.0 / batch.scale;
    for d in frame.iter() {
        let start = batch.vertices.len();
        match d {
            paint::Draw::Triangles { texture, corners } => {
                let Some((handle, _)) = game.dynamic_textures.lookup(texture) else { continue };
                batch.vertices.extend(corners.iter().map(|c| HudVertex {
                    pos: c.pos.map(|v| v * scale),
                    uv: c.uv,
                    color: u32::from_le_bytes(c.rgba),
                    depth: 0.0,
                    glint_uv: [0.0; 2],
                    cit_tint: u32::MAX,
                    text: 0,
                }));
                // The batch counts in quads of two triangles.
                if corners.len() % 6 != 0 && let Some(&last) = batch.vertices.last() {
                    batch.vertices.extend([last; 3]);
                }
                batch.blend_since(start, Blend::DynamicTexture(handle));
            }
            paint::Draw::Icon { item, rect, clip } => {
                game.native_item(batch, item, [rect[0] * scale, rect[1] * scale], rect[2] * scale);
                let [x0, y0, x1, y1] = clip.map(|v| v * scale);
                batch.clip_since(start, x0, y0, x1, y1);
            }
        }
    }
}
