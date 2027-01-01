//! What a click with a block in hand places: vanilla's `getStateForPlacement` for the blocks of the
//! game, worked out here because the mod API answers that question only on the server.
//!
//! A block whose placement isn't known here (a mod's own block that turns, a hanging sign...) gives
//! None: the printer and easy place then leave it to the player instead of guessing.

use crate::world::World;
use horizonmatica_core::NamedState;
use mod_api::{BlockFace, HostBlockStates, SupportType};

/// A click: the block and face hit, where on it, and the look it is made with.
#[derive(Clone, Copy, Debug)]
pub struct Click {
    pub pos: [i32; 3],
    pub face: [i32; 3],
    pub point: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub sneak: bool,
}

/// What the rules ask of the world.
pub trait Around {
    /// The block at `p` (air where nothing is loaded).
    fn state(&self, p: [i32; 3]) -> NamedState;
    /// Whether anything placed at `p` replaces what is there (air, grass, water...).
    fn replaceable(&self, p: [i32; 3]) -> bool;
    /// Whether the side `face` of the block at `p` holds something up: all of it, or its middle.
    fn sturdy(&self, p: [i32; 3], face: Dir, whole: bool) -> bool;
    /// A full cube of collision.
    fn full(&self, p: [i32; 3]) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Down,
    Up,
    North,
    South,
    West,
    East,
}
use Dir::*;

impl Dir {
    pub fn of(step: [i32; 3]) -> Dir {
        match step {
            [0, -1, 0] => Down,
            [0, 1, 0] => Up,
            [0, 0, -1] => North,
            [0, 0, 1] => South,
            [-1, 0, 0] => West,
            _ => East,
        }
    }
    pub fn step(self) -> [i32; 3] {
        match self {
            Down => [0, -1, 0],
            Up => [0, 1, 0],
            North => [0, 0, -1],
            South => [0, 0, 1],
            West => [-1, 0, 0],
            East => [1, 0, 0],
        }
    }
    pub fn opposite(self) -> Dir {
        match self {
            Down => Up,
            Up => Down,
            North => South,
            South => North,
            West => East,
            East => West,
        }
    }
    fn flat(self) -> bool {
        !matches!(self, Up | Down)
    }
    /// Turned right, seen from above.
    fn clockwise(self) -> Dir {
        match self {
            North => East,
            East => South,
            South => West,
            West => North,
            d => d,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Down => "down",
            Up => "up",
            North => "north",
            South => "south",
            West => "west",
            East => "east",
        }
    }
    fn axis(self) -> &'static str {
        match self {
            Down | Up => "y",
            North | South => "z",
            West | East => "x",
        }
    }
}

fn add(p: [i32; 3], d: Dir) -> [i32; 3] {
    let s = d.step();
    [p[0] + s[0], p[1] + s[1], p[2] + s[2]]
}

/// `Direction.fromYRot`.
fn heading(yaw: f32) -> Dir {
    [South, West, North, East][((f64::from(yaw) / 90.0 + 0.5).floor() as i64 & 3) as usize]
}

/// `Direction.orderedByNearest`: the directions from the one looked along most to the least.
fn by_look(yaw: f32, pitch: f32) -> [Dir; 6] {
    let (sp, cp) = pitch.to_radians().sin_cos();
    let (sy, cy) = (-yaw).to_radians().sin_cos();
    let x = if sy > 0.0 { East } else { West };
    let y = if sp < 0.0 { Up } else { Down };
    let z = if cy > 0.0 { South } else { North };
    let (ax, ay, az) = (sy.abs(), sp.abs(), cy.abs());
    let (mx, mz) = (ax * cp, az * cp);
    let (a, b, c) = if ax > az {
        if ay > mx {
            (y, x, z)
        } else if mz > ay {
            (x, z, y)
        } else {
            (x, y, z)
        }
    } else if ay > mz {
        (y, z, x)
    } else if mx > ay {
        (z, x, y)
    } else {
        (z, y, x)
    };
    [a, b, c, c.opposite(), b.opposite(), a.opposite()]
}

/// The standing block's wall form.
fn wall_form(name: &str) -> Option<String> {
    for (end, wall) in [
        ("torch", "wall_torch"),
        ("_sign", "_wall_sign"),
        ("_banner", "_wall_banner"),
        ("_skull", "_wall_skull"),
        ("_head", "_wall_head"),
        ("_coral_fan", "_coral_wall_fan"),
    ] {
        if let Some(stem) = name.strip_suffix(end)
            && !stem.ends_with("_wall")
            && !stem.ends_with("wall_")
            && !name.ends_with("_hanging_sign")
            && name != "minecraft:piston_head"
        {
            return Some(format!("{stem}{wall}"));
        }
    }
    None
}

/// Properties that tell how a block was placed. One left over that no rule sets: unknown block.
const TURNED: &[&str] = &["facing", "axis", "rotation", "half", "face", "attachment", "orientation", "hinge", "vertical_direction", "type"];

const COUNTS: [(&str, u32); 6] =
    [("pickles", 4), ("candles", 4), ("layers", 8), ("eggs", 4), ("flower_amount", 4), ("segment_amount", 4)];

fn multiface(name: &str) -> bool {
    matches!(name, "minecraft:glow_lichen" | "minecraft:sculk_vein" | "minecraft:resin_clump" | "minecraft:vine")
}

/// Whether another `block` in hand goes into the same block already at the cell instead of next to it.
fn stacks(at: &NamedState, block: &str, c: &Click, clicked: bool) -> bool {
    if at.name != block {
        return false;
    }
    if at.name.ends_with("_slab") {
        let upper = c.point[1] - f64::from(c.pos[1]) > 0.5;
        let face = Dir::of(c.face);
        return match at.prop("type") {
            Some("bottom") => !clicked || face == Up || (upper && face.flat()),
            Some("top") => !clicked || face == Down || (!upper && face.flat()),
            _ => false,
        };
    }
    if multiface(&at.name) {
        return all_faces().iter().any(|f| at.prop(f) == Some("false"));
    }
    COUNTS.iter().any(|(key, max)| {
        at.prop(key).and_then(|v| v.parse::<u32>().ok()).is_some_and(|n| {
            n < *max && if *key == "layers" { !clicked || c.face == [0, 1, 0] } else { !c.sneak }
        })
    })
}

fn all_faces() -> [&'static str; 6] {
    ["north", "east", "south", "west", "up", "down"]
}

/// Where the click places `default` (the default state of the held item's block), and as what.
pub fn place(w: &dyn Around, c: &Click, default: &NamedState, wall_default: &dyn Fn(&str) -> Option<NamedState>) -> Option<([i32; 3], NamedState)> {
    let name = default.name.as_str();
    let face = Dir::of(c.face);
    let hit = w.state(c.pos);
    let same = |s: &NamedState| s.name == name && (name.ends_with("_slab") || multiface(name) || COUNTS.iter().any(|(k, _)| s.prop(k).is_some()));
    let into = |p: [i32; 3], s: &NamedState, clicked: bool| if same(s) { stacks(s, name, c, clicked) } else { w.replaceable(p) && s.name != name };
    // `BlockPlaceContext`: into the block clicked when it gives way, else next to it.
    let clicked = into(c.pos, &hit, true);
    let pos = if clicked { c.pos } else { add(c.pos, face) };
    let there = w.state(pos);
    if !clicked && !into(pos, &there, false) {
        return None;
    }

    let h = heading(c.yaw);
    let looks = by_look(c.yaw, c.pitch);
    let nearest = looks[0];
    // `getNearestLookingDirections`: against a block, what was clicked comes first.
    let order: Vec<Dir> = if clicked {
        looks.to_vec()
    } else {
        std::iter::once(face.opposite()).chain(looks.into_iter().filter(|&d| d != face.opposite())).collect()
    };
    let upper = c.point[1] - f64::from(pos[1]) > 0.5;
    let floor = |whole| w.sturdy(add(pos, Down), Up, whole);
    let holds = |d: Dir, whole| w.sturdy(add(pos, d), d.opposite(), whole);

    let mut s = default.clone();
    let has = |k: &str| default.properties.contains_key(k);
    let mut set = |k: &str, v: &str| {
        if let Some(p) = s.properties.get_mut(k) {
            *p = v.to_owned();
        }
    };
    if has("waterlogged") {
        set("waterlogged", if there.name == "minecraft:water" && there.prop("level") == Some("0") { "true" } else { "false" });
    }
    let short = match name.strip_prefix("minecraft:") {
        Some(short) => short,
        // Another mod's: its slabs and stairs are the game's kind, and what has no direction is
        // simply there.
        None if name.ends_with("_slab") || name.ends_with("_stairs") => name,
        None if TURNED.iter().any(|k| has(k)) => return None,
        None => return Some((pos, s)),
    };
    let half_by_click = if face == Down || (face != Up && upper) { "top" } else { "bottom" };

    // One more of what is there.
    if there.name == name {
        if name.ends_with("_slab") {
            set("type", "double");
            set("waterlogged", "false");
            return Some((pos, s));
        }
        if !multiface(name)
            && let Some((key, n)) = COUNTS.iter().find_map(|(k, _)| Some((*k, there.prop(k)?.parse::<u32>().ok()?)))
        {
            let mut s = there.clone();
            s.properties.insert(key.into(), (n + 1).to_string());
            return Some((pos, s));
        }
    }

    if let Some(wall) = wall_form(name) {
        let head = short.ends_with("_skull") || short.ends_with("_head");
        let sign = short.ends_with("_sign") || short.ends_with("_banner");
        for d in order.iter().copied().filter(|&d| d != Up) {
            if d == Down {
                if !(head || floor(false) || (sign && !w.replaceable(add(pos, Down)))) {
                    continue;
                }
                // Signs and banners face the player, heads look the way the player does.
                let turn = if sign { f64::from(c.yaw) + 180.0 } else { f64::from(c.yaw) };
                set("rotation", &((turn * 16.0 / 360.0 + 0.5).floor() as i64 & 15).to_string());
                return Some((pos, s));
            }
            let Some(mut on_wall) = wall_default(&wall) else { continue };
            // The wall form looks for its own wall, the nearest looked at first.
            for d in order.iter().copied().filter(|d| d.flat()) {
                let ok = if head || sign { !w.replaceable(add(pos, d)) } else { holds(d, true) };
                if ok {
                    on_wall.properties.insert("facing".into(), d.opposite().name().into());
                    if let Some(v) = s.properties.get("waterlogged") {
                        on_wall.properties.insert("waterlogged".into(), v.clone());
                    }
                    return Some((pos, on_wall));
                }
            }
        }
        return None;
    }

    if multiface(name) {
        let mut s = if there.name == name { there.clone() } else { s };
        if there.name != name {
            for f in all_faces() {
                if let Some(p) = s.properties.get_mut(f) {
                    *p = "false".into();
                }
            }
        }
        let d = order.into_iter().find(|&d| s.prop(d.name()) == Some("false") && holds(d, true))?;
        s.properties.insert(d.name().into(), "true".into());
        return Some((pos, s));
    }

    let ends = |list: &[&str]| list.iter().any(|e| short.ends_with(e));
    match short {
        "hopper" => set("facing", if face.flat() { face.opposite().name() } else { "down" }),
        "piston" | "sticky_piston" | "dispenser" | "dropper" | "barrel" | "command_block" | "chain_command_block" | "repeating_command_block" => {
            set("facing", nearest.opposite().name());
        }
        "observer" => set("facing", nearest.name()),
        "crafter" => {
            let front = nearest.opposite();
            let top = match front {
                Down => h.opposite(),
                Up => h,
                _ => Up,
            };
            set("orientation", &format!("{}_{}", front.name(), top.name()));
        }
        "end_rod" => set("facing", if hit.name == name && !clicked && hit.prop("facing") == Some(face.name()) { face.opposite().name() } else { face.name() }),
        "amethyst_cluster" | "small_amethyst_bud" | "medium_amethyst_bud" | "large_amethyst_bud" => {
            if !holds(face.opposite(), true) {
                return None;
            }
            set("facing", face.name());
        }
        "ladder" | "tripwire_hook" => {
            if short == "ladder" && !clicked && hit.name == name && hit.prop("facing") == Some(face.name()) {
                return None;
            }
            let d = order.into_iter().find(|&d| d.flat() && holds(d, true))?;
            set("facing", d.opposite().name());
        }
        "cocoa" => {
            let d = order.into_iter().find(|&d| {
                let n = w.state(add(pos, d)).name;
                d.flat() && n.contains("jungle_") && (n.ends_with("_log") || n.ends_with("_wood"))
            })?;
            set("facing", d.name());
        }
        "bell" => {
            if face.flat() {
                let both = holds(face, true) && holds(face.opposite(), true);
                set("facing", face.opposite().name());
                set("attachment", if both { "double_wall" } else { "single_wall" });
                if !both && !holds(face.opposite(), true) {
                    return None;
                }
            } else {
                set("facing", h.name());
                set("attachment", if face == Down { "ceiling" } else { "floor" });
            }
        }
        "lever" | "grindstone" => attach(&order, h, short == "grindstone", &holds, &mut set)?,
        "anvil" | "chipped_anvil" | "damaged_anvil" => set("facing", h.clockwise().name()),
        "campfire" | "soul_campfire" | "calibrated_sculk_sensor" | "decorated_pot" => set("facing", h.name()),
        "repeater" | "comparator" => {
            if !floor(false) {
                return None;
            }
            set("facing", h.opposite().name());
        }
        "furnace" | "blast_furnace" | "smoker" | "ender_chest" | "loom" | "stonecutter" | "lectern" | "beehive" | "bee_nest" | "carved_pumpkin"
        | "jack_o_lantern" | "end_portal_frame" | "chiseled_bookshelf" | "big_dripleaf" | "pink_petals" | "wildflowers" | "leaf_litter"
        | "attached_melon_stem" | "attached_pumpkin_stem" | "vault" => set("facing", h.opposite().name()),
        "small_dripleaf" => {
            set("facing", h.opposite().name());
            set("half", "lower");
        }
        "redstone_wire" => {
            if !floor(true) && w.state(add(pos, Down)).name != "minecraft:hopper" {
                return None;
            }
        }
        "scaffolding" => {
            let below = add(pos, Down);
            let ground = floor(true) || w.state(below).name == name;
            set("bottom", if ground { "false" } else { "true" });
        }
        _ if ends(&["_button"]) => attach(&order, h, false, &holds, &mut set)?,
        _ if ends(&["glazed_terracotta", "copper_golem_statue", "_shelf"]) => set("facing", h.opposite().name()),
        _ if ends(&["shulker_box", "lightning_rod"]) => set("facing", face.name()),
        _ if ends(&["_slab"]) => set("type", half_by_click),
        _ if ends(&["_stairs"]) => {
            set("facing", h.name());
            set("half", half_by_click);
        }
        _ if ends(&["_trapdoor"]) => {
            if !clicked && face.flat() {
                set("facing", face.name());
                set("half", if upper { "top" } else { "bottom" });
            } else {
                set("facing", h.opposite().name());
                set("half", if face == Up { "bottom" } else { "top" });
            }
        }
        _ if ends(&["_door"]) => {
            if !w.replaceable(add(pos, Up)) || !floor(true) {
                return None;
            }
            set("facing", h.name());
            set("half", "lower");
            set("hinge", if hinge_left(w, pos, h, c.point) { "left" } else { "right" });
        }
        _ if ends(&["_fence_gate"]) => set("facing", h.name()),
        _ if ends(&["_bed"]) => {
            if !w.replaceable(add(pos, h)) {
                return None;
            }
            set("facing", h.name());
            set("part", "foot");
        }
        _ if ends(&["chest"]) => {
            let facing = h.opposite();
            set("facing", facing.name());
            let joins = |d: Dir| {
                let n = w.state(add(pos, d));
                n.name == name && n.prop("type") == Some("single") && n.prop("facing") == Some(facing.name())
            };
            // `ChestBlock.getStateForPlacement`; a sneaking click joins only the chest clicked.
            let kind = if c.sneak {
                None
            } else if joins(facing.clockwise()) {
                Some("left")
            } else if joins(facing.clockwise().opposite()) {
                Some("right")
            } else {
                None
            };
            set("type", kind.unwrap_or("single"));
        }
        _ if ends(&["rail"]) => {
            if !floor(false) {
                return None;
            }
            // The neighbours turn it once it is there.
            set("shape", if matches!(h, East | West) { "east_west" } else { "north_south" });
        }
        _ if ends(&["lantern"]) && has("hanging") => {
            let d = order.into_iter().find(|&d| !d.flat() && holds(d, false))?;
            set("hanging", if d == Up { "true" } else { "false" });
        }
        _ if ends(&["_pressure_plate"]) => {
            if !floor(false) {
                return None;
            }
        }
        _ if has("axis") => set("axis", face.axis()),
        // Two blocks high: the lower half is what is placed.
        _ if default.prop("half") == Some("lower") => {
            if !w.replaceable(add(pos, Up)) {
                return None;
            }
        }
        _ if TURNED.iter().any(|k| has(k)) => return None,
        _ => {}
    }
    Some((pos, s))
}

/// `FaceAttachedHorizontalDirectionalBlock.getStateForPlacement`.
fn attach(order: &[Dir], h: Dir, anywhere: bool, holds: &dyn Fn(Dir, bool) -> bool, set: &mut dyn FnMut(&str, &str)) -> Option<()> {
    let d = order.iter().copied().find(|&d| anywhere || holds(d, true))?;
    match d {
        Up | Down => {
            set("face", if d == Up { "ceiling" } else { "floor" });
            set("facing", h.name());
        }
        _ => {
            set("face", "wall");
            set("facing", d.opposite().name());
        }
    }
    Some(())
}

/// `DoorBlock.getHinge`.
fn hinge_left(w: &dyn Around, pos: [i32; 3], facing: Dir, point: [f64; 3]) -> bool {
    let up = add(pos, Up);
    let left = facing.clockwise().opposite();
    let right = facing.clockwise();
    let full = |p, d| i32::from(w.full(add(p, d)));
    let i = full(pos, right) + full(up, right) - full(pos, left) - full(up, left);
    let door = |d| {
        let s = w.state(add(pos, d));
        s.name.ends_with("_door") && s.prop("half") == Some("lower")
    };
    let (dl, dr) = (door(left), door(right));
    if (dl && !dr) || i > 0 {
        return false;
    }
    if (dr && !dl) || i < 0 {
        return true;
    }
    let [j, _, k] = facing.step();
    let (x, z) = (point[0] - f64::from(pos[0]), point[2] - f64::from(pos[2]));
    (j >= 0 || z >= 0.5) && (j <= 0 || z <= 0.5) && (k >= 0 || x <= 0.5) && (k <= 0 || x >= 0.5)
}

/// The client's world for the rules.
pub struct Here<'a, 'b>(pub &'a World<'b>);

impl Around for Here<'_, '_> {
    fn state(&self, p: [i32; 3]) -> NamedState {
        let Some(id) = self.0.block(p) else { return NamedState::air() };
        crate::runtime::with(|s| s.blocks.state(self.0, id))
    }
    fn replaceable(&self, p: [i32; 3]) -> bool {
        let Some(id) = self.0.block(p) else { return false };
        crate::runtime::with(|s| s.blocks.replaceable(self.0, id))
    }
    fn sturdy(&self, p: [i32; 3], face: Dir, whole: bool) -> bool {
        let face = match face {
            Down => BlockFace::Down,
            Up => BlockFace::Up,
            North => BlockFace::North,
            South => BlockFace::South,
            West => BlockFace::West,
            East => BlockFace::East,
        };
        let kind = if whole { SupportType::Full } else { SupportType::Center };
        self.0.level.and_then(|l| l.block_face_sturdy(self.0.host, p, face, kind)) == Some(true)
    }
    fn full(&self, p: [i32; 3]) -> bool {
        self.0.block(p).is_some_and(|id| {
            self.0.host.block_states().is_solid_render(id) == Some(true)
                || self.0.host.state_outline(id).is_some_and(|b| b == [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake(HashMap<[i32; 3], NamedState>);
    impl Around for Fake {
        fn state(&self, p: [i32; 3]) -> NamedState {
            self.0.get(&p).cloned().unwrap_or_else(NamedState::air)
        }
        fn replaceable(&self, p: [i32; 3]) -> bool {
            self.state(p).is_air()
        }
        fn sturdy(&self, p: [i32; 3], _: Dir, _: bool) -> bool {
            self.state(p).name == "minecraft:stone"
        }
        fn full(&self, p: [i32; 3]) -> bool {
            self.state(p).name == "minecraft:stone"
        }
    }

    fn b(text: &str) -> NamedState {
        NamedState::parse(text).unwrap()
    }
    fn world(blocks: &[([i32; 3], &str)]) -> Fake {
        Fake(blocks.iter().map(|(p, t)| (*p, b(t))).collect())
    }
    /// A click on `pos`'s `face` at height `y` in the block, looking along `yaw`/`pitch`.
    fn click(pos: [i32; 3], face: [i32; 3], y: f64, yaw: f32, pitch: f32) -> Click {
        let mut point = [0, 1, 2].map(|i| f64::from(pos[i]) + 0.5 + f64::from(face[i]) * 0.5);
        if face[1] == 0 {
            point[1] = f64::from(pos[1]) + y;
        }
        Click { pos, face, point, yaw, pitch, sneak: false }
    }
    fn put(w: &Fake, c: Click, default: &str) -> Option<([i32; 3], String)> {
        let wall = |n: &str| Some(NamedState::new(n, &[("facing", "north")]));
        place(w, &c, &b(default), &wall).map(|(p, s)| (p, s.to_string_full()))
    }
    const FLOOR: &[([i32; 3], &str)] = &[([0, 0, 0], "minecraft:stone")];
    const UP: [i32; 3] = [0, 1, 0];

    #[test]
    fn turned_blocks() {
        let w = world(FLOOR);
        let stairs = "minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]";
        assert_eq!(put(&w, click([0; 3], UP, 0.0, 0.0, 40.0), stairs).unwrap(), ([0, 1, 0], stairs.replace("north", "south")));
        // On a side's upper half: upside down.
        assert!(put(&w, click([0; 3], [0, 0, -1], 0.8, 0.0, 0.0), stairs).unwrap().1.contains("half=top"));
        let furnace = "minecraft:furnace[facing=north,lit=false]";
        assert!(put(&w, click([0; 3], UP, 0.0, 0.0, 40.0), furnace).unwrap().1.contains("facing=north"));
        assert!(put(&w, click([0; 3], UP, 0.0, 90.0, 40.0), furnace).unwrap().1.contains("facing=east"));
        let observer = "minecraft:observer[facing=south,powered=false]";
        assert!(put(&w, click([0; 3], UP, 0.0, 0.0, 80.0), observer).unwrap().1.contains("facing=down"));
        assert!(put(&w, click([0; 3], UP, 0.0, 180.0, 10.0), observer).unwrap().1.contains("facing=north"));
        let log = "minecraft:oak_log[axis=y]";
        assert_eq!(put(&w, click([0; 3], [1, 0, 0], 0.5, 90.0, 0.0), log).unwrap(), ([1, 0, 0], "minecraft:oak_log[axis=x]".into()));
        let hopper = "minecraft:hopper[enabled=true,facing=down]";
        assert!(put(&w, click([0; 3], [1, 0, 0], 0.5, 90.0, 0.0), hopper).unwrap().1.contains("facing=west"));
    }

    #[test]
    fn slabs() {
        let slab = "minecraft:stone_slab[type=bottom,waterlogged=false]";
        let w = world(&[([0, 0, 0], "minecraft:stone"), ([0, 1, 0], slab)]);
        // The top of a lower half: it becomes double.
        assert_eq!(put(&w, click([0, 1, 0], UP, 0.0, 0.0, 60.0), slab).unwrap(), ([0, 1, 0], slab.replace("bottom", "double")));
        let lone = world(FLOOR);
        assert!(put(&lone, click([0; 3], [0, 0, 1], 0.7, 180.0, 0.0), slab).unwrap().1.contains("type=top"));
        assert!(put(&lone, click([0; 3], [0, 0, 1], 0.2, 180.0, 0.0), slab).unwrap().1.contains("type=bottom"));
    }

    #[test]
    fn torches_and_buttons_need_a_wall() {
        let w = world(FLOOR);
        assert_eq!(put(&w, click([0; 3], UP, 0.0, 0.0, 60.0), "minecraft:torch").unwrap().1, "minecraft:torch");
        assert_eq!(put(&w, click([0; 3], [0, 0, -1], 0.5, 0.0, 0.0), "minecraft:torch").unwrap(), ([0, 0, -1], "minecraft:wall_torch[facing=north]".into()));
        let button = "minecraft:stone_button[face=wall,facing=north,powered=false]";
        assert!(put(&w, click([0; 3], UP, 0.0, 90.0, 60.0), button).unwrap().1.contains("face=floor,facing=west"));
        assert!(put(&w, click([0; 3], [0, -1, 0], 0.0, 90.0, -60.0), button).unwrap().1.contains("face=ceiling"));
        assert!(put(&world(&[([0, 0, 0], "minecraft:glass")]), click([0; 3], UP, 0.0, 0.0, 60.0), button).is_none());
    }

    #[test]
    fn unknown_turning_blocks_are_left_alone() {
        let w = world(FLOOR);
        assert!(put(&w, click([0; 3], UP, 0.0, 0.0, 60.0), "create:shaft[axis=y]").is_none());
        assert!(put(&w, click([0; 3], UP, 0.0, 0.0, 60.0), "minecraft:pointed_dripstone[vertical_direction=up]").is_none());
        assert!(put(&w, click([0; 3], UP, 0.0, 0.0, 60.0), "minecraft:dirt").is_some());
    }

    #[test]
    fn more_candles() {
        let w = world(&[([0, 0, 0], "minecraft:stone"), ([0, 1, 0], "minecraft:candle[candles=2,lit=false]")]);
        let c = put(&w, click([0, 1, 0], UP, 0.0, 0.0, 60.0), "minecraft:candle[candles=1,lit=false]").unwrap();
        assert_eq!(c, ([0, 1, 0], "minecraft:candle[candles=3,lit=false]".into()));
    }
}
