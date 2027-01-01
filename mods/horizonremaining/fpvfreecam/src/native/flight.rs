// The game's side of `DroneFlightController` and `DronePhysicsModel` (horizon-mod.toml,
// [[native.module]] "fpvfreecam_flight"): the player, the keys and what the drone can hit.
use crate::game::{Game, Screen};
use horizon_client::actions::Action as Mapping;
use horizon_client::debug_entries::{DebugEntries, Status};
use horizon_world::fluid::FluidKind;
use mod_fpvfreecam::DEBUG_ENTRY;
use mod_fpvfreecam::config::CollisionSettings;
use mod_fpvfreecam::flight::{self, Frame, Player};
use mod_fpvfreecam::sim::{Aabb, V3, World};

struct Surroundings<'a, 'w>(&'a Game<'w>);

const VINES: [&str; 7] = [
    "minecraft:vine",
    "minecraft:weeping_vines",
    "minecraft:weeping_vines_plant",
    "minecraft:twisting_vines",
    "minecraft:twisting_vines_plant",
    "minecraft:cave_vines",
    "minecraft:cave_vines_plant",
];

fn cell(at: V3) -> [i32; 3] {
    at.map(|v| v.floor() as i32)
}

fn overlaps(a: &Aabb, b: &Aabb) -> bool {
    (0..3).all(|i| a[i] < b[i + 3] && a[i + 3] > b[i])
}

impl Surroundings<'_, '_> {
    fn fluid(&self, p: [i32; 3]) -> FluidKind {
        self.0.res.behaviours().fluid_kind(self.0.world.block(p[0], p[1], p[2]))
    }
    /// `ignoresCollision`, then the block's shape.
    fn block(&self, p: [i32; 3], settings: &CollisionSettings, out: &mut Vec<Aabb>) {
        let game = self.0;
        let state = game.world.block(p[0], p[1], p[2]);
        let facts = game.res.facts().get(state);
        let name: &str = &facts.name;
        if name == "minecraft:air" {
            return;
        }
        let tagged = |tag: &str| game.res.items().block_tags.get(tag).is_some_and(|s| s.contains(name));
        let leaves = tagged("minecraft:leaves");
        let vine = VINES.contains(&name);
        let grass = tagged("minecraft:replaceable_by_trees") && !leaves && !vine && self.fluid(p) == FluidKind::Empty;
        let glass = || {
            tagged("minecraft:impermeable") && name != "minecraft:barrier"
                || name == "minecraft:glass_pane"
                || name.ends_with("_stained_glass_pane")
        };
        if !settings.leaves && leaves
            || !settings.doors && tagged("minecraft:doors")
            || !settings.vines && vine
            || !settings.grass && grass
            || !settings.glass && glass()
        {
            return;
        }
        if vine || grass {
            out.extend(game.outline_boxes(p));
        } else {
            let at = p.map(f64::from);
            out.extend(game.block_collision_shape(p).boxes().iter().map(|b| {
                [b.min.x + at[0], b.min.y + at[1], b.min.z + at[2], b.max.x + at[0], b.max.y + at[1], b.max.z + at[2]]
            }));
        }
    }
}

impl World for Surroundings<'_, '_> {
    fn loaded(&mut self, at: V3) -> bool {
        let [x, _, z] = cell(at);
        self.0.world.chunks.get(&(x >> 4, z >> 4)).is_some()
    }
    fn water(&mut self, at: V3) -> bool {
        matches!(self.fluid(cell(at)), FluidKind::Water | FluidKind::FlowingWater)
    }
    fn lava(&mut self, at: V3) -> bool {
        matches!(self.fluid(cell(at)), FluidKind::Lava | FluidKind::FlowingLava)
    }
    fn boxes(&mut self, swept: Aabb, drone: Aabb, settings: &CollisionSettings) -> Vec<Aabb> {
        let game = self.0;
        let mut out = Vec::new();
        if settings.entities {
            let flat = |b: horizon_core::geometry::Aabb| [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z];
            let mut objects = Vec::new();
            game.camera_object_boxes(&mut objects);
            let mobs = game.mobs.iter().filter(|m| !m.removed && !m.extra.spectator && m.alive()).map(|m| m.bounds());
            out.extend(mobs.chain(objects.into_iter().map(|(_, b)| b)).map(flat).filter(|b| overlaps(b, &swept)));
            // The own player, once the drone has left it.
            if let Some(player) = game.player.as_ref().filter(|_| !game.spectator()) {
                out.extend(Some(flat(player.bounds())).filter(|b| !overlaps(b, &drone)));
            }
        }
        if let Ok(border) = game.border.geometry().collision_shape() {
            out.extend(border.boxes().iter().map(|b| [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z]));
        }
        // `getBlockCollisions` looks one block further, for shapes taller than their block.
        let low = cell([swept[0] - 1.0e-7, swept[1] - 1.0e-7, swept[2] - 1.0e-7]);
        let high = cell([swept[3] + 1.0e-7, swept[4] + 1.0e-7, swept[5] + 1.0e-7]);
        for x in low[0] - 1..=high[0] + 1 {
            for y in low[1] - 1..=high[1] + 1 {
                for z in low[2] - 1..=high[2] + 1 {
                    self.block([x, y, z], settings, &mut out);
                }
            }
        }
        out
    }
}

/// `ClientLifecycleBridge.onFrameUpdate`.
pub(crate) fn frame(game: &mut Game<'_>) {
    let player = game.player.as_ref().and_then(|p| {
        Some(Player {
            eye: game.eye_position()?,
            yaw: game.yaw,
            health: p.health.health(),
            dead: p.health.dead_or_dying(),
            dimension: game.dim.id().to_owned(),
        })
    });
    let key = |name| game.is_key_down(name);
    let playing = game.screen == Screen::Playing;
    let held = |mapping| playing && game.keys.held(mapping);
    let frame = Frame {
        player,
        screen_open: !playing,
        // Only the player's own camera is moved.
        own_camera: game.spectated_camera_snapshot().is_none(),
        escape: key("key.keyboard.escape"),
        up: key("key.keyboard.up"),
        down: key("key.keyboard.down"),
        movement: [
            Mapping::Forward,
            Mapping::Back,
            Mapping::Left,
            Mapping::Right,
            Mapping::Jump,
            Mapping::Sneak,
            Mapping::Sprint,
        ]
        .map(held),
    };
    if flight::update(frame, &mut Surroundings(game)) {
        // The frame rate limit of an idle player ("Reduce FPS when").
        game.last_input = std::time::Instant::now();
    }
}

/// `DebugScreenEntryListMixin`: the mod's F3 entry is in the overlay until the player chooses
/// otherwise. The list tells an entry without a choice from one that is off only when printed.
fn debug_status(entries: &DebugEntries) -> Status {
    match entries.status(DEBUG_ENTRY) {
        Status::Never if !format!("{entries:?}").contains(DEBUG_ENTRY) => Status::InOverlay,
        status => status,
    }
}

/// The F3 options open: they show and change what the list holds.
pub(crate) fn keep_debug_status(game: &mut Game<'_>) {
    let status = debug_status(&game.debug_entries);
    if status != game.debug_entries.status(DEBUG_ENTRY) {
        game.debug_entries.set_status(DEBUG_ENTRY, status);
    }
}

/// Whether F3 shows the mod's lines now.
pub(crate) fn debug_shown(game: &Game<'_>) -> bool {
    !game.reduced_debug_info()
        && match debug_status(&game.debug_entries) {
            Status::AlwaysOn => true,
            Status::InOverlay => game.debug,
            Status::Never => false,
        }
}
