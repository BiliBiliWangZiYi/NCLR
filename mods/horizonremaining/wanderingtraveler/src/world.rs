//! The tracker's questions, answered by the running client.
use mod_api::{ClientHost, Heightmap, HostBlockStates, LevelRef, LivingRef, StateCollision};

use crate::tracker::World;

pub struct ClientWorld<'a> {
    host: &'a dyn ClientHost,
    level: LevelRef,
}

impl<'a> ClientWorld<'a> {
    pub fn new(host: &'a dyn ClientHost) -> Option<Self> {
        let level = host.client_session().client_level()?;
        Some(Self { host, level })
    }

    fn heights(&self, columns: &[(i32, i32)], kind: Heightmap) -> Vec<Option<i32>> {
        self.host
            .client_surface_heights(columns, kind)
            .unwrap_or_else(|_| vec![None; columns.len()])
    }

    fn is_solid(&self, pos: [i32; 3]) -> bool {
        let dry = self
            .level
            .fluid_state(self.host, pos)
            .is_none_or(|fluid| fluid.is_empty());
        let shape = self
            .level
            .block_state(self.host, pos)
            .and_then(|state| self.host.block_states().collision(state));
        let full = |boxes: Vec<[f64; 6]>| !boxes.is_empty();
        dry && match shape {
            Some(StateCollision::Fixed(boxes) | StateCollision::Contextual(boxes)) => full(boxes),
            _ => false,
        }
    }
}

impl World for ClientWorld<'_> {
    fn dimension(&self) -> &'static str {
        self.host.dimension()
    }

    fn player(&self) -> Option<[i32; 3]> {
        let pos = self.host.local_player()?.entity().position(self.host)?;
        Some(pos.map(|v| v.floor() as i32))
    }

    fn biome(&self, pos: [i32; 3]) -> Option<String> {
        self.level.client_biome(self.host, pos)
    }

    fn gliding(&self) -> bool {
        self.host
            .local_player()
            .and_then(|player| LivingRef::new(player.entity()).is_gliding(self.host))
            .unwrap_or(false)
    }

    fn translate(&self, key: &str) -> Option<String> {
        self.host.translate(key)
    }

    fn has_sky(&self) -> bool {
        self.level
            .dimension_type(self.host)
            .is_some_and(|dimension| dimension.has_skylight)
    }

    fn min_y(&self) -> i32 {
        self.level.height(self.host).map_or(0, |(min_y, _)| min_y)
    }

    fn surfaces(&self, columns: &[(i32, i32)]) -> Vec<Option<i32>> {
        self.heights(columns, Heightmap::MotionBlockingNoLeaves)
    }

    fn solid_between(&self, x: i32, z: i32, from: i32, surface: i32) -> bool {
        // The ocean floor is the top of the highest solid block, leaves included.
        match self.heights(&[(x, z)], Heightmap::OceanFloor)[..] {
            [Some(top)] if top <= from => false,
            [Some(top)] if top <= surface => true,
            // Leaves over the surface hide what is under it, so look at the blocks.
            _ => (from..surface).any(|y| self.is_solid([x, y, z])),
        }
    }
}
