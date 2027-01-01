//! The six giant dungeons around the bosses' arenas. The arenas themselves are in `dungeons`.
use super::biomes::end_biome;
use super::dungeons::{self, DARK, LAMP, RUNES};
use super::sculptor::{AIR, B, Dir, Sculptor, around, dist, polar, round};
use super::theme::Theme;
use super::towns::candidates;
use std::f64::consts::TAU;

const LOOT: &str = "chests/lair_room";
const VAULT: &str = "chests/lair_vault";
const BONE: B = "minecraft:bone_block[axis=y]";

/// The angle of a column around the axis, 0..1 from `start`, in full turns.
fn turn_of(dx: i32, dz: i32, start: f64) -> f64 {
    ((f64::from(dz).atan2(f64::from(dx)) - start) / TAU).rem_euclid(1.0)
}

struct Ramp {
    /// Its inner and outer edge, from the axis.
    ring: [f64; 2],
    start: f64,
    turns: f64,
    /// How far one turn climbs. At least `head` + 2.
    pitch: f64,
    head: i32,
    floor: B,
    slab: B,
}
/// A walkway winding up around the axis in half steps, clear above; `y` is where its foot stands.
fn ramp(s: &mut Sculptor, [cx, y, cz]: [i32; 3], ramp: &Ramp) {
    let r = ramp.ring[1].ceil() as i32;
    for (x, z) in s.columns(cx - r, cz - r, cx + r, cz + r) {
        let d = dist(x - cx, z - cz);
        if d <= ramp.ring[0] || d > ramp.ring[1] {
            continue;
        }
        let around = turn_of(x - cx, z - cz, ramp.start);
        for k in 0..=ramp.turns.ceil() as i32 {
            let turn = around + f64::from(k);
            if turn > ramp.turns {
                break;
            }
            let halves = round(turn * ramp.pitch * 2.0);
            let feet = y + halves / 2;
            s.set(x, feet - 1, z, ramp.floor);
            s.fill(x, feet, z, x, feet + ramp.head, z, AIR);
            if halves % 2 == 1 {
                s.set(x, feet, z, ramp.slab);
            }
        }
    }
}
/// A leaning spike, thick at its foot.
fn spike(s: &mut Sculptor, [x, y, z]: [i32; 3], angle: f64, lean: f64, height: i32, width: f64, block: B) {
    for up in -3..height {
        let r = width * (1.0 - f64::from(up.max(0)) / f64::from(height));
        let (px, pz) = polar(x, z, angle, f64::from(up) * lean);
        s.cylinder(px, y + up, y + up, pz, (r * r + 0.3).sqrt(), block);
    }
}
/// What waits in a room: treasure in one of four, guards in two.
fn dweller(s: &mut Sculptor, [x, y, z]: [i32; 3], pick: i32, face: Dir, guards: [&'static str; 2]) {
    match pick % 4 {
        0 => s.chest(x, y, z, face, LOOT),
        1 => s.mob(x, y, z, guards[0]),
        2 => {
            s.mob(x, y, z, guards[1]);
            s.set(x, y + 3, z, "purpur_lantern");
        }
        _ => {}
    }
}
/// The ground a lair brings where the island ends: rock below, one layer of `ground` on top.
fn island(s: &mut Sculptor, [cx, cy, cz]: [i32; 3], radius: f64, rock: B, ground: B) {
    s.floating_rock(cx, cy - 2, cz, radius, round(radius * 0.45), rock);
    s.cylinder(cx, cy - 1, cy - 1, cz, radius, ground);
}

// ------------------------------------------------------------ the Void Worm

/// A round fortress, a worm's skeleton coiled around the pit, and two rings of catacombs off its stair.
pub fn chasm(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    let n = s.noise;
    let bricks = n.mix("builder_bricks", "cracked_builder_bricks", 4);
    island(s, [cx, cy + 1, cz], 60.0, "void_slate", "void_soil");
    s.cylinder(cx, cy + 1, cy + 24, cz, 56.0, AIR);
    // The wall, its gates to the four winds, its towers.
    s.ring(cx, cy + 1, cy + 11, cz, 51.0, 55.0, bricks);
    s.ring(cx, cy + 9, cy + 11, cz, 51.0, 54.0, |_: i32, y: i32, _: i32| if y == cy + 9 { DARK } else { AIR });
    s.ring(cx, cy + 12, cy + 12, cz, 54.0, 55.0, |x: i32, _: i32, z: i32| if (x + z) & 1 == 0 { RUNES } else { AIR });
    for a in around(8) {
        let (x, z) = polar(cx, cz, a + TAU / 16.0, 53.0);
        s.tower(x, cy, cy + 19, z, 5.5, bricks, DARK);
        s.cylinder(x, cy + 9, cy + 9, z, 4.5, DARK);
        s.cone(x, cy + 20, z, 6.5, 9, "void_slate");
        let (dx, dz) = polar(0, 0, a + TAU / 16.0, 5.0);
        // One door to the yard, one to the wall's walk on either side.
        s.fill(x - dx - 1, cy + 1, z - dz - 1, x - dx + 1, cy + 3, z - dz + 1, AIR);
        for side in [-1, 1] {
            let (wx, wz) = (x - dz * side, z + dx * side);
            s.fill(wx - 1, cy + 10, wz - 1, wx + 1, cy + 12, wz + 1, AIR);
        }
        s.fill(x, cy + 1, z, x, cy + 10, z, "minecraft:purpur_pillar");
        s.fill(x - 1, cy + 1, z, x - 1, cy + 9, z, "minecraft:ladder[facing=west]");
        s.set(x, cy + 14, z, LAMP);
        let k = s.rng.below(4);
        dweller(s, [x + 2, cy + 1, z], k, Dir::East, ["builder_sentinel", "builder_specter"]);
        s.chest(x + 2, cy + 10, z, Dir::East, LOOT);
    }
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let (x, z) = (cx + dx * 53, cz + dz * 53);
        s.fill(x - 3, cy + 1, z - 3, x + 3, cy + 7, z + 3, AIR);
        for side in [-4, 4] {
            s.fill(x + dz * side, cy + 1, z + dx * side, x + dz * side, cy + 8, z + dx * side, "void_mushroom_stem");
            s.set(x + dz * side, cy + 9, z + dx * side, t.light);
        }
    }
    // Ribs over the walk around the pit, tied by a spine. Its skull faces the east gate.
    for a in around(26) {
        if a.cos() > 0.93 {
            continue;
        }
        for i in 0..=40 {
            let bend = f64::from(i) / 40.0 * TAU / 2.0;
            let (x, z) = polar(cx, cz, a, 26.0 + 10.0 * bend.cos());
            let y = cy + round(16.0 * bend.sin());
            s.fill(x, y, z, x + 1, y, z + 1, BONE);
        }
    }
    s.ring(cx, cy + 16, cy + 18, cz, 24.5, 27.5, |x: i32, y: i32, z: i32| {
        let vertebra = (turn_of(x - cx, z - cz, 0.0) * 52.0) as i32 % 2 == 0;
        if vertebra || y == cy + 17 { BONE } else { AIR }
    });
    skull(s, [cx + 31, cy + 1, cz]);
    dungeons::chasm(s, cx, cy, cz, t);
    // The stair of the pit passes the east side ten and twenty blocks down.
    for (level, depth) in [10, 20].into_iter().enumerate() {
        let y = cy - depth;
        s.ring(cx, y - 1, y + 6, cz, 13.5, 32.0, bricks);
        s.ring(cx, y + 1, y + 5, cz, 14.5, 19.5, AIR);
        s.ring(cx, y, y, cz, 14.5, 19.5, DARK);
        for (i, a) in around(12).enumerate() {
            let (x, z) = polar(cx, cz, a, 25.5);
            s.cylinder(x, y + 1, y + 5, z, 4.3, AIR);
            s.cylinder(x, y, y, z, 4.3, "void_soil");
            for r in 19..23 {
                let (dx, dz) = polar(cx, cz, a, f64::from(r));
                s.fill(dx - 1, y + 1, dz - 1, dx + 1, y + 3, dz + 1, AIR);
            }
            let (lx, lz) = polar(cx, cz, a + TAU / 24.0, 19.0);
            s.set(lx, y + 4, lz, LAMP);
            for side in [-0.09, 0.09] {
                let (px, pz) = polar(cx, cz, a + side, 28.0);
                s.fill(px, y + 1, pz, px, y + 5, pz, BONE);
            }
            if i == 6 {
                s.chest(x, y + 1, z, Dir::East, VAULT);
            } else {
                let k = i as i32 + level as i32 + s.rng.below(3);
                dweller(s, [x, y + 1, z], k, Dir::towards((x, z), (cx, cz)), ["void_creeper", "builder_specter"]);
            }
        }
        s.fill(cx + 11, y + 1, cz - 1, cx + 15, y + 3, cz + 1, AIR);
        s.fill(cx + 12, y, cz - 1, cx + 15, y, cz + 1, DARK);
    }
}
/// A skull one walks into, jaws open to the east.
fn skull(s: &mut Sculptor, [x, y, z]: [i32; 3]) {
    for (px, pz) in s.columns(x - 6, z - 8, x + 14, z + 8) {
        let (dx, dz) = (f64::from(px - x) / if px > x { 14.0 } else { 6.5 }, f64::from(pz - z) / 8.0);
        for up in 0..=13 {
            let dy = f64::from(up - 4) / 9.5;
            let shell = dx * dx + dy * dy + dz * dz;
            if shell <= 1.0 && (shell > 0.62 || up == 6) {
                s.set(px, y + up, pz, BONE);
            }
        }
    }
    // The throat, the jaws, the eyes and the teeth.
    s.fill(x - 7, y, z - 2, x + 15, y + 4, z + 2, AIR);
    for side in [-1, 1] {
        s.fill(x + 3, y + 8, z + side * 5 - 1, x + 6, y + 10, z + side * 8 + 1, AIR);
        s.set(x + 4, y + 9, z + side * 4, "void_mushroom_block");
        for tooth in [8, 10, 12] {
            s.fill(x + tooth, y + 3, z + side * 2, x + tooth, y + 4, z + side * 2, "minecraft:end_stone_brick_wall");
        }
    }
}

// ------------------------------------------------------------ the Shulker Queen

/// How far a pyramid reaches from its axis at a height above its foot.
fn slope(height: i32) -> i32 {
    50 - 4 * height.div_euclid(3)
}
/// A pyramid with three floors of maze, a vault under its tip and the throne hall under its foot.
pub fn citadel(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    let n = s.noise;
    island(s, [cx, cy + 1, cz], 70.0, "end_sandstone", "end_sand");
    // The forecourt: an avenue from the west between two rows of obelisks.
    s.fill(cx - 68, cy + 1, cz - 12, cx - 40, cy + 14, cz + 12, AIR);
    s.fill(cx - 68, cy, cz - 3, cx - 44, cy, cz + 3, n.mix(DARK, RUNES, 7));
    for i in 0..4 {
        for side in [-8, 8] {
            let (x, z) = (cx - 66 + i * 5, cz + side);
            s.fill(x - 1, cy, z - 1, x + 1, cy + 1, z + 1, DARK);
            s.fill(x, cy + 2, z, x, cy + 9 + i, z, "violet_basalt");
            s.set(x, cy + 10 + i, z, t.light);
        }
    }
    let wall = n.mix("end_sandstone", "smooth_violet_basalt", 6);
    for h in 0..=37 {
        let half = slope(h);
        let step = h % 3;
        s.fill(cx - half, cy + h, cz - half, cx + half, cy + h, cz + half, move |x: i32, y: i32, z: i32| {
            let edge = half - (x - cx).abs().max((z - cz).abs());
            let corner = (half - (x - cx).abs()).max(half - (z - cz).abs()) < 2;
            match (edge, step) {
                (0..2, _) if corner => "violet_basalt",
                (0, 2) => "polished_veiled_obsidian",
                (0..4, _) => wall(x, y, z),
                _ => "end_sandstone",
            }
        });
    }
    s.fill(cx - 1, cy + 38, cz - 1, cx + 1, cy + 40, cz + 1, "aurorite_block");
    s.set(cx, cy + 41, cz, LAMP);

    let foot = cy + 1;
    let skip = [(-33, 0), (33, 0), (22, 0), (-22, 22), (11, -11), (0, 0)];
    for (floor, cells) in [7, 5, 3].into_iter().enumerate() {
        maze(s, [cx, foot + 8 * floor as i32, cz], cells, &skip, t);
    }
    // The way in, tall enough to be seen from the far end of the avenue.
    s.fill(cx - 51, foot, cz - 2, cx - 37, foot + 5, cz + 2, AIR);
    for side in [-3, 3] {
        s.fill(cx - 51, foot, cz + side, cx - 50, foot + 7, cz + side, "violet_basalt");
    }
    s.fill(cx - 51, foot + 6, cz - 3, cx - 50, foot + 7, cz + 3, RUNES);
    // Two ladders between the floors, a third to the vault.
    s.fill(cx - 5, foot + 24, cz - 5, cx + 5, foot + 28, cz + 5, AIR);
    s.fill(cx - 5, foot + 23, cz - 5, cx + 5, foot + 23, cz + 5, "chiseled_purpur");
    for (dx, dz, floor) in [(-22, 22, 0), (11, -11, 1), (0, 0, 2)] {
        let (x, y) = (cx + dx - 4, foot + 8 * floor);
        s.fill(x - 1, y - 1, cz + dz, x - 1, y + 8, cz + dz, DARK);
        s.fill(x, y, cz + dz, x, y + 7, cz + dz, "minecraft:ladder[facing=east]");
        s.fill(x + 1, y, cz + dz, x + 1, y + 1, cz + dz, AIR);
        s.set(x + 4, y + 5, cz + dz, "purpur_lantern");
    }
    s.set(cx, foot + 28, cz, LAMP);
    for side in [-1, 1] {
        s.chest(cx + 3, foot + 24, cz + 3 * side, Dir::West, VAULT);
        s.mob(cx + 2, foot + 24, cz + side, "builder_sentinel");
    }
    dungeons::citadel(s, cx, cy, cz, t);
}
/// `cells`² rooms carved in solid stone, each reached from every other by exactly one way.
fn maze(s: &mut Sculptor, [cx, y, cz]: [i32; 3], cells: i32, skip: &[(i32, i32)], t: &Theme) {
    const PITCH: i32 = 11;
    let at = |i: i32| (i - cells / 2) * PITCH;
    let mut seen = vec![false; (cells * cells) as usize];
    let mut path = vec![(0, cells / 2)];
    seen[(cells / 2 * cells) as usize] = true;
    for i in 0..cells {
        for k in 0..cells {
            let (x, z) = (cx + at(i), cz + at(k));
            s.fill(x - 4, y, z - 4, x + 4, y + 5, z + 4, AIR);
            s.fill(x - 4, y - 1, z - 4, x + 4, y - 1, z + 4, |x: i32, _: i32, z: i32| if (x + z) & 3 == 0 { RUNES } else { t.floor });
            for (dx, dz) in [(-4, -4), (4, -4), (-4, 4), (4, 4)] {
                s.fill(x + dx, y, z + dz, x + dx, y + 5, z + dz, "violet_basalt");
            }
            s.set(x, y + 6, z, "purpur_lantern");
            let pick = s.rng.below(7);
            if !skip.contains(&(at(i), at(k))) {
                dweller(s, [x + 2, y, z - 2], pick, Dir::South, ["obsidian_beetle", "builder_specter"]);
            }
        }
    }
    while let Some(&(i, k)) = path.last() {
        let next: Vec<_> = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .filter(|(di, dk)| {
                let (a, b) = (i + di, k + dk);
                (0..cells).contains(&a) && (0..cells).contains(&b) && !seen[(b * cells + a) as usize]
            })
            .collect();
        if next.is_empty() {
            path.pop();
            continue;
        }
        let (di, dk) = next[s.rng.below(next.len() as i32) as usize];
        seen[((k + dk) * cells + i + di) as usize] = true;
        path.push((i + di, k + dk));
        // Through the two blocks of wall between the rooms.
        let (x, z) = (cx + at(i), cz + at(k));
        let (from, to) = ((x + di * 4, z + dk * 4), (x + di * 7, z + dk * 7));
        s.fill(from.0 - dk.abs(), y, from.1 - di.abs(), to.0 + dk.abs(), y + 3, to.1 + di.abs(), AIR);
        s.fill(from.0 - dk.abs(), y - 1, from.1 - di.abs(), to.0 + dk.abs(), y - 1, to.1 + di.abs(), DARK);
    }
}

// ------------------------------------------------------------ the ancient dragons

/// A crystal tower of six floors in a wood of giant shards; a road winds up its outside to the nest.
pub fn aurora_nest(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    const FLOORS: i32 = 6;
    let (n, top) = (s.noise, cy + 1 + 8 * FLOORS);
    let bricks = n.mix("aurorite_bricks", "moonstone_bricks", 5);
    island(s, [cx, cy + 1, cz], 56.0, "moonstone", "frosted_end_stone");
    s.cylinder(cx, cy + 1, top + 3, cz, 32.0, AIR);
    for (i, a) in around(20).enumerate() {
        let (x, z) = polar(cx, cz, a + s.rng.unit() * 0.15, 38.0 + s.rng.unit() * 12.0);
        let (height, width) = (14 + s.rng.below(26), 2.0 + s.rng.unit() * 2.0);
        // The first ones would stand in the way to the road.
        if i % 20 > 1 {
            let block = ["aurorite_block", "aurorite_glass", "star_ice", "aurorite_block"][i % 4];
            spike(s, [x, cy + 1, z], a, 0.22, height, width, block);
        }
    }
    s.cylinder(cx, cy + 1, top - 1, cz, 23.0, bricks);
    for k in 0..FLOORS {
        let y = cy + 1 + 8 * k;
        s.ring(cx, y, y + 6, cz, 3.5, 21.5, |x: i32, _: i32, z: i32| {
            let ((dx, dz), d) = (((x - cx).abs(), (z - cz).abs()), dist(x - cx, z - cz));
            // Two walls across make four rooms, with a door in each.
            if (dx - dz).abs() <= 1 && !(10.0..15.0).contains(&d) { "moonstone_bricks" } else { AIR }
        });
        s.ring(cx, y - 1, y - 1, cz, 3.5, 21.5, n.mix("polished_end_stone", "moonstone", 4));
        s.cylinder(cx, y + 2, y + 3, cz, 3.5, LAMP);
        for (i, a) in around(4).enumerate() {
            let (x, z) = polar(cx, cz, a, 15.0);
            for side in [-0.35, 0.35] {
                let (px, pz) = polar(cx, cz, a + side, 18.0);
                s.fill(px, y, pz, px, y + 6, pz, "aurorite_block");
            }
            s.set(x, y + 6, z, LAMP);
            // Windows, but not in the room one comes in by.
            if i > 0 {
                let (wx, wz) = polar(cx, cz, a, 22.0);
                s.fill(wx - 1, y + 2, wz - 1, wx + 1, y + 4, wz + 1, "aurorite_glass");
            }
            match (k, i) {
                (5, 2) => s.chest(x, y, z, Dir::East, VAULT),
                (_, 0) => {}
                _ => {
                    let pick = s.rng.below(4);
                    dweller(s, [x, y, z], pick, Dir::towards((x, z), (cx, cz)), ["crystal_enderman", "builder_sentinel"]);
                }
            }
        }
    }
    s.ring(cx, top - 2, top - 1, cz, 21.0, 31.0, "aurorite_bricks");
    s.cylinder(cx, top - 1, top - 1, cz, 23.0, "frosted_end_stone");
    let road = Ramp {
        ring: [23.0, 28.5],
        start: 0.0,
        turns: f64::from(FLOORS),
        pitch: 8.0,
        head: 4,
        floor: "polished_end_stone",
        slab: "polished_end_stone_slab",
    };
    ramp(s, [cx, cy + 1, cz], &road);
    // A parapet along the road, open at its foot, and lamps every eighth of a turn.
    for (x, z) in s.columns(cx - 30, cz - 30, cx + 30, cz + 30) {
        let (d, turn) = (dist(x - cx, z - cz), turn_of(x - cx, z - cz, 0.0));
        if d <= 28.5 || d > 29.5 {
            continue;
        }
        for k in 0..FLOORS {
            let y = cy + 1 + 8 * k + round((turn * 16.0).floor() / 2.0);
            if k > 0 || turn > 0.1 {
                s.fill(x, y - 1, z, x, y + 1, z, "moonstone_bricks");
                if (turn * 8.0).fract() < 0.03 {
                    s.set(x, y + 2, z, LAMP);
                }
            }
        }
    }
    for k in 0..FLOORS {
        let y = cy + 1 + 8 * k;
        s.fill(cx + 20, y, cz - 1, cx + 23, y + 3, cz + 1, AIR);
        s.fill(cx + 20, y - 1, cz - 1, cx + 23, y - 1, cz + 1, "polished_end_stone");
    }
    for a in around(9) {
        let (x, z) = polar(cx, cz, a + TAU / 18.0, 29.5);
        spike(s, [x, top, z], a + TAU / 18.0, 0.15, 13, 1.6, "aurorite_block");
    }
    dungeons::aurora_nest(s, cx, top, cz, t);
}

/// A half fallen arena for giants: a ring of cells and a gallery under its tiers.
pub fn void_nest(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    let n = s.noise;
    let bricks = n.mix("builder_bricks", "cracked_builder_bricks", 4);
    let floor = cy + 1;
    island(s, [cx, floor, cz], 62.0, "void_slate", "void_soil");
    s.cylinder(cx, floor, cy + 40, cz, 58.0, AIR);
    // One side has come down, in a bite out of the south.
    let height = move |x: i32, z: i32, whole: i32| {
        let fallen = (turn_of(x - cx, z - cz, TAU / 4.0) - 0.5).abs() * 2.0;
        let cut = ((fallen - 0.72) / 0.28).clamp(0.0, 1.0) * 0.75;
        whole - round(f64::from(whole) * cut) - if cut > 0.0 { n.hash(x, 5, z) % 3 } else { 0 }
    };
    for (x, z) in s.columns(cx - 57, cz - 57, cx + 57, cz + 57) {
        let d = dist(x - cx, z - cz);
        if d <= 28.0 || d > 57.0 {
            continue;
        }
        if d <= 52.0 {
            let up = height(x, z, round((d - 28.0) * 0.85)).max(0);
            s.fill(x, floor - 1, z, x, cy + up, z, bricks);
            let lamp = d as i32 % 8 == 0 && (turn_of(x - cx, z - cz, 0.0) * 24.0).fract() * d < 3.0;
            s.set(
                x,
                cy + up,
                z,
                if lamp {
                    "void_mushroom_block"
                } else if up % 4 == 3 {
                    "void_slate"
                } else {
                    DARK
                },
            );
        } else {
            // Three storeys of arches.
            let along = turn_of(x - cx, z - cz, 0.0) * 40.0;
            let gap = (along.fract() - 0.5).abs() < 0.28;
            let top = height(x, z, 30);
            s.fill(x, floor - 1, z, x, cy + top, z, move |x: i32, y: i32, z: i32| match (y - floor).rem_euclid(10) {
                0..=6 if gap && y >= floor => AIR,
                9 => RUNES,
                4 if along.fract() < 0.05 => LAMP,
                _ => bricks(x, y, z),
            });
        }
    }
    for (i, a) in around(20).enumerate() {
        let (x, z) = polar(cx, cz, a + TAU / 40.0, 55.0);
        let top = height(x, z, 30);
        if top > 26 {
            s.fill(x - 1, cy + top, z - 1, x + 1, cy + top + 6, z + 1, DARK);
            s.set(x, cy + top + 7, z, if i % 2 == 0 { "void_mushroom_block" } else { LAMP });
        }
    }
    // The gallery runs all around under the tiers, the cells open into it.
    s.ring(cx, floor, floor + 4, cz, 44.0, 49.0, AIR);
    s.ring(cx, floor - 1, floor - 1, cz, 36.0, 49.0, DARK);
    for (i, a) in around(16).enumerate() {
        let a = a + TAU / 32.0;
        let (x, z) = polar(cx, cz, a, 40.0);
        s.fill(x - 2, floor, z - 2, x + 2, floor + 3, z + 2, AIR);
        for r in 41..46 {
            let (dx, dz) = polar(cx, cz, a, f64::from(r));
            s.fill(dx, floor, dz, dx + 1, floor + 2, dz + 1, AIR);
        }
        let (lx, lz) = polar(cx, cz, a, 49.5);
        s.set(lx, floor + 3, lz, LAMP);
        let face = Dir::towards((cx, cz), (x, z));
        if i % 8 == 3 {
            s.chest(x, floor, z, face, VAULT);
        } else {
            let k = s.rng.below(4);
            dweller(s, [x, floor, z], k, face, ["void_creeper", "builder_sentinel"]);
        }
    }
    for a in around(24) {
        let (x, z) = polar(cx, cz, a, 46.5);
        s.set(x, floor + 5, z, LAMP);
        let (x, z) = polar(cx, cz, a + TAU / 48.0, 27.0);
        s.fill(x, floor, z, x, floor + 1, z, DARK);
        s.set(x, floor + 2, z, LAMP);
    }
    // Four tunnels from the outside to the sand.
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let (a, b) = ((cx + dx * 26, cz + dz * 26), (cx + dx * 58, cz + dz * 58));
        s.fill(a.0 - 2 * dz, floor, a.1 - 2 * dx, b.0 + 2 * dz, floor + 4, b.1 + 2 * dx, AIR);
        s.fill(a.0 - 2 * dz, floor - 1, a.1 - 2 * dx, b.0 + 2 * dz, floor - 1, b.1 + 2 * dx, DARK);
    }
    dungeons::void_nest(s, cx, cy, cz, t);
}

/// The volcano's outside, above its foot, `d` blocks from the axis.
fn cone(d: f64) -> f64 {
    if d >= 30.0 { 36.0 * ((62.0 - d).max(0.0) / 32.0).powf(1.4) } else { 36.0 - (30.0 - d) * 4.5 }
}
/// Height of the crater's floor above the volcano's foot.
const CRATER: i32 = 18;
/// A volcano: a tunnel in from the west, a great forge under the crater, a road around it up to the nest.
pub fn obsidian_nest(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    let (n, foot) = (s.noise, cy + 1);
    island(s, [cx, foot, cz], 64.0, "end_sandstone", "end_sand");
    s.cylinder(cx, foot, cy + 45, cz, 30.0, AIR);
    let rock = move |x: i32, y: i32, z: i32| match n.hash(x, y, z) % 40 {
        0..8 => "veiled_obsidian",
        8 => "smoldering_stone",
        9..18 => "violet_basalt",
        _ => "smooth_violet_basalt",
    };
    for (x, z) in s.columns(cx - 62, cz - 62, cx + 62, cz + 62) {
        let d = dist(x - cx, z - cz);
        if d > 62.0 {
            continue;
        }
        let rough = f64::from(n.hash(x >> 2, 9, z >> 2) % 5) - 2.0;
        let up = round(cone(d) + if d > 30.0 { rough * 0.6 } else { 0.0 }).max(if d < 30.0 { CRATER } else { 0 });
        s.fill(x, foot - 1, z, x, cy + up, z, rock);
        // Five tongues of lava down the slopes, each in a bed of its own.
        let tongue = (turn_of(x - cx, z - cz, 0.3 + (d * 0.11).sin() * 0.06) * 5.0).fract() * TAU / 5.0 * d;
        if d > 30.0 && d < 56.0 && tongue < 2.2 {
            s.set(x, cy + up, z, "smoldering_stone");
        }
    }
    let floor = cy + CRATER;
    s.ring(cx, floor, floor, cz, 19.0, 23.0, |x: i32, _: i32, z: i32| {
        let across = (x - cx).abs() <= 3 || (z - cz).abs() <= 3;
        if across { "veiled_obsidian" } else { "minecraft:lava" }
    });
    // The great forge, 25 blocks wide on each side of a molten heart.
    s.cylinder(cx, foot, foot + 9, cz, 25.0, AIR);
    s.cylinder(cx, foot - 1, foot - 1, cz, 25.0, n.mix(DARK, RUNES, 9));
    s.ring(cx, foot, foot, cz, 4.0, 5.5, DARK);
    s.cylinder(cx, foot - 1, foot - 1, cz, 4.0, "minecraft:lava");
    s.cylinder(cx, foot - 2, foot - 2, cz, 5.0, "veiled_obsidian");
    for (i, a) in around(12).enumerate() {
        let (x, z) = polar(cx, cz, a + TAU / 24.0, 14.0);
        s.fill(x - 1, foot, z - 1, x + 1, foot + 9, z + 1, "violet_basalt");
        s.fill(x - 1, foot + 4, z - 1, x + 1, foot + 4, z + 1, "purpur_lantern");
        let (x, z) = polar(cx, cz, a + TAU / 24.0, 21.0);
        s.set(x, foot, z, ["minecraft:anvil", "minecraft:blast_furnace", "minecraft:smithing_table"][i % 3]);
        let (x, z) = polar(cx, cz, a, 20.0);
        match i {
            4 | 8 => s.chest(x, foot, z, Dir::towards((x, z), (cx, cz)), VAULT),
            0 | 6 => {}
            _ => {
                let k = s.rng.below(4);
                dweller(s, [x, foot, z], k, Dir::towards((x, z), (cx, cz)), ["obsidian_beetle", "builder_sentinel"]);
            }
        }
    }
    // One and a half turns from the east side of the forge to the west side of the crater.
    let road = Ramp { ring: [30.0, 34.5], start: 0.0, turns: 1.5, pitch: 12.0, head: 4, floor: DARK, slab: "polished_end_stone_slab" };
    ramp(s, [cx, foot, cz], &road);
    for (i, a) in around(16).enumerate() {
        let (x, z) = polar(cx, cz, a, 35.0);
        for k in 0..2 {
            let turn = f64::from(k) + i as f64 / 16.0;
            if turn < 1.45 {
                s.set(x, foot + round(turn * 12.0) + 2, z, "purpur_lantern");
            }
        }
    }
    let bore = |s: &mut Sculptor, from: i32, to: i32, y: i32| {
        s.fill(cx + from, y, cz - 2, cx + to, y + 4, cz + 2, AIR);
        s.fill(cx + from, y - 1, cz - 2, cx + to, y - 1, cz + 2, DARK);
    };
    bore(s, 23, 34, foot);
    bore(s, -34, -24, foot + CRATER);
    // The way in passes under the road, which is six blocks higher here.
    bore(s, -63, -24, foot);
    for side in [-4, 4] {
        s.fill(cx - 62, foot - 1, cz + side - 1, cx - 59, foot + 9, cz + side + 1, "violet_basalt");
        s.set(cx - 60, foot + 10, cz + side, t.light);
    }
    dungeons::obsidian_nest(s, cx, foot + CRATER, cz, t);
}
// ------------------------------------------------------------ the Void Guardian

/// A cathedral on a flying island, four bell towers on islands of their own, a road in the air from the ground.
pub fn sanctuary(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    let (n, plat) = (s.noise, cy + 30);
    let bricks = n.mix("aurorite_bricks", "moonstone_bricks", 4);
    s.floating_rock(cx, plat - 1, cz, 37.0, 22, n.mix("moonstone", "frosted_end_stone", 3));
    s.cylinder(cx, plat, plat, cz, 37.0, |x: i32, _: i32, z: i32| match dist(x - cx, z - cz) {
        d if d > 36.0 => "aurorite_bricks",
        d if (d as i32) % 7 == 0 => "chiseled_purpur",
        _ if (x - cx).abs() <= 1 || (z - cz).abs() <= 1 => "polished_end_stone",
        _ => "frosted_end_stone",
    });
    // The nave: sixteen tall arches and a dome the sky has broken into.
    s.ring(cx, plat + 1, plat + 20, cz, 28.5, 31.0, move |x: i32, y: i32, z: i32| {
        let across = ((turn_of(x - cx, z - cz, 0.0) * 16.0 + 0.5).fract() - 0.5).abs() * 12.0;
        let up = f64::from(y - plat);
        let arch = if up <= 12.0 { across < 3.6 } else { across.hypot(up - 12.0) < 3.6 };
        if arch { AIR } else { bricks(x, y, z) }
    });
    s.ring(cx, plat + 21, plat + 21, cz, 28.5, 32.0, RUNES);
    let r = 31.0f64;
    s.dome(cx, plat + 21, cz, r, 1.6, move |x: i32, y: i32, z: i32| {
        let (turn, high) = (turn_of(x - cx, z - cz, 0.0), f64::from(y - plat - 21) / r);
        let rib = ((turn * 16.0).fract() - 0.5).abs() > 0.44;
        let open = high > 0.86 || n.hash(x >> 2, y >> 2, z >> 2) % 100 < round(high * 90.0);
        if rib && high < 0.9 {
            "aurorite_block"
        } else if open {
            AIR
        } else {
            "aurorite_glass"
        }
    });
    for (i, a) in around(16).enumerate() {
        let (x, z) = polar(cx, cz, a + TAU / 32.0, 33.0);
        s.fill(x, plat + 1, z, x, plat + 9, z, "aurorite_bricks");
        s.set(x, plat + 10, z, LAMP);
        let (x, z) = polar(cx, cz, a + TAU / 32.0, 25.0);
        s.fill(x, plat + 1, z, x, plat + 2, z, if i % 2 == 0 { "aurorite_block" } else { "frozen_star" });
    }
    for (i, a) in around(4).enumerate() {
        let a = a + TAU / 8.0;
        let (x, z) = polar(cx, cz, a, 60.0);
        s.floating_rock(x, plat - 1, z, 13.0, 14, "moonstone");
        s.cylinder(x, plat, plat, z, 13.0, "frosted_end_stone");
        // Four floors up a ladder, a lamp for a bell.
        s.tower(x, plat, plat + 24, z, 6.5, bricks, "polished_end_stone");
        s.cone(x, plat + 25, z, 7.5, 14, "star_ice");
        for k in 1..4 {
            s.cylinder(x, plat + 6 * k, plat + 6 * k, z, 5.5, "polished_end_stone");
        }
        let face = Dir::towards((x, z), (cx, cz));
        let (fx, fz) = face.step();
        s.fill(x + fx * 6 - fz.abs(), plat + 1, z + fz * 6 - fx.abs(), x + fx * 6 + fz.abs(), plat + 3, z + fz * 6 + fx.abs(), AIR);
        s.fill(x + 5, plat + 1, z + 1, x + 5, plat + 18, z + 1, "minecraft:ladder[facing=west]");
        s.fill(x + 6, plat + 1, z + 1, x + 6, plat + 18, z + 1, "aurorite_bricks");
        s.set(x, plat + 24, z, LAMP);
        for k in 0..3 {
            s.set(x - 3, plat + 6 * k + 5, z - 3, LAMP);
            let pick = k + 1 + i as i32;
            dweller(s, [x - 2, plat + 6 * k + 1, z], pick, face, ["builder_specter", "crystal_enderman"]);
        }
        s.chest(x - 3, plat + 19, z, Dir::East, VAULT);
    }
    // One turn of road in the air, from the ground on the east side back to the same side.
    s.floating_rock(cx + 43, cy - 1, cz, 7.0, 9, "moonstone");
    let road = Ramp {
        ring: [40.9, 45.0],
        start: 0.0,
        turns: 1.0,
        pitch: 31.0,
        head: 4,
        floor: "polished_end_stone",
        slab: "polished_end_stone_slab",
    };
    ramp(s, [cx, cy, cz], &road);
    for i in 1..32 {
        let (x, z) = polar(cx, cz, TAU * f64::from(i) / 32.0, 43.0);
        s.set(x, cy - 2 + i * 31 / 32, z, LAMP);
    }
    // The bridges to the towers, over the road.
    for a in around(4) {
        let ((ix, iz), (ox, oz)) = (polar(cx, cz, a + TAU / 8.0, 35.0), polar(cx, cz, a + TAU / 8.0, 48.0));
        s.line([ix, plat, iz], [ox, plat, oz], 1, "polished_end_stone");
    }
    s.fill(cx + 36, plat, cz - 1, cx + 44, plat, cz + 1, "polished_end_stone");
    dungeons::sanctuary(s, cx, cy, cz, t);
}

/// Boxes of the lairs, for `layouts`: radius, below, above, footprint.
pub const CHASM: [i32; 4] = [62, 50, 32, 12];
pub const CITADEL: [i32; 4] = [72, 36, 44, 12];
pub const SPIRE: [i32; 4] = [68, 30, 72, 12];
pub const COLOSSEUM: [i32; 4] = [64, 32, 46, 12];
pub const VOLCANO: [i32; 4] = [66, 34, 46, 12];
pub const SANCTUARY: [i32; 4] = [76, 14, 86, 0];

pub const SPACING: i32 = 24;
pub const SEPARATION: i32 = 10;
/// Layout, structure set, its salt, radius, and its biome's place in `END_BIOMES`.
pub const PLACES: [(&str, &str, i64, i32, usize); 6] = [
    ("chasm", "void_chasm", 61_427_361, CHASM[0], 2),
    ("citadel", "sunken_citadel", 51_882_047, CITADEL[0], 3),
    ("sanctuary", "floating_sanctuary", 70_316_641, SANCTUARY[0], 1),
    ("aurora_nest", "aurora_nest", 31_447_219, SPIRE[0], 1),
    ("void_nest", "void_nest", 92_015_573, COLOSSEUM[0], 2),
    ("obsidian_nest", "obsidian_nest", 47_731_909, VOLCANO[0], 3),
];
/// Whether `layout`, `radius` blocks wide, would stand in the way of a lair. Between two lairs the
/// first in the list wins.
pub fn near(seed: i64, chunk: [i32; 2], layout: &str, radius: i32) -> bool {
    PLACES.iter().take_while(|place| place.0 != layout).any(|&(_, _, salt, reach, biome)| {
        let far = (reach + radius) / 16 + 1;
        candidates(seed, chunk, far, [SPACING, SEPARATION], salt)
            .into_iter()
            .any(|[x, z]| end_biome(x * 4 + 2, z * 4 + 2, seed) == Some(biome))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_and_the_data_place_lairs_alike() {
        for (_, set, salt, ..) in PLACES {
            let path = format!("{}/data/papillon_end/worldgen/structure_set/{set}.json", env!("CARGO_MANIFEST_DIR"));
            let set: mod_api::serde_json::Value = mod_api::serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            let of = |key: &str| set["placement"][key].as_i64().unwrap();
            assert_eq!((of("spacing"), of("separation"), of("salt")), (i64::from(SPACING), i64::from(SEPARATION), salt));
        }
    }

    #[test]
    fn small_things_give_way_to_a_lair_and_lairs_are_not_everywhere() {
        let blocked = (0..60).flat_map(|x| (0..60).map(move |z| [x * 7, z * 7])).filter(|&c| near(5, c, "hamlet", 15)).count();
        assert!((200..1800).contains(&blocked), "{blocked} of 3600");
        assert!(!near(5, [100, 100], "chasm", 62), "the first in the list never gives way");
    }
}
