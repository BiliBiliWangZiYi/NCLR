//! The Builders' city, and the great floating city with its vault and its gate to the Dawn.
use super::relics::gate_arch;
use super::sculptor::{AIR, B, DIRS, Dir, Noise, Sculptor, Spawn, around, dist, polar, round};
use super::theme::{GLASS, Theme};
use super::villages::{CANOPIES, stall};
use std::f64::consts::TAU;

const PURPUR: B = "minecraft:purpur_block";
const PILLAR: B = "minecraft:purpur_pillar";
const BRICKS: B = "builder_bricks";
const RUNES: B = "chiseled_builder_bricks";
const LANTERN: B = "purpur_lantern";
const POST: B = "minecraft:end_stone_brick_wall";
const LADDER: B = "minecraft:ladder[facing=west]";
const SENTINEL: &str = "builder_sentinel";
const SPECTER: &str = "builder_specter";
const SHULKER: &str = "minecraft:shulker";

#[derive(Clone, Copy, PartialEq)]
enum Room {
    Hall,
    Library,
    Forge,
    Nest,
    Quarters,
    Treasury,
}
const UPPER: [Room; 5] = [Room::Library, Room::Forge, Room::Nest, Room::Quarters, Room::Treasury];

fn checker(a: B, b: B) -> impl Fn(i32, i32, i32) -> B + Copy {
    move |x, _, z| if (x + z) & 1 == 0 { a } else { b }
}

pub fn city(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, _: &'static Theme) {
    s.cylinder(cx, cy - 7, cy - 2, cz, 11.5, "minecraft:end_stone");
    let tiles = checker(PURPUR, "polished_end_stone");
    s.cylinder(cx, cy - 1, cy - 1, cz, 11.5, |x: i32, y: i32, z: i32| match dist(x - cx, z - cz) {
        d if d > 10.5 => "polished_veiled_obsidian",
        d if d > 8.5 && d <= 9.5 => RUNES,
        _ => tiles(x, y, z),
    });
    s.cylinder(cx, cy, cy + 10, cz, 11.5, AIR);
    let height = 30 + s.rng.below(12);
    tower(s, cx, cy, cz, 6, height, true);
    door(s, cx, cy, cz, 6, Dir::South);
    let sides = 2 + s.rng.below(2);
    let start = s.rng.unit() * TAU;
    for a in around(sides) {
        let (tx, tz) = polar(cx, cz, start + a, 16.0);
        let height = 17 + s.rng.below(10);
        // Its own rock pillar, in case the island is smaller.
        s.cylinder(tx, cy - 12, cy - 1, tz, 4.5, "minecraft:end_stone");
        tower(s, tx, cy, tz, 4, height, false);
        door(s, tx, cy, tz, 4, door_side((tx, tz), (cx, cz)));
        bridge(s, (cx, cz), 6, (tx, tz), 4, cy + 11);
    }
    for a in around(6) {
        let (lx, lz) = polar(cx, cz, a + 0.3, 10.0);
        s.fill(lx, cy, lz, lx, cy + 1, lz, POST);
        s.set(lx, cy + 2, lz, LANTERN);
    }
    s.mob(cx + 3, cy, cz + 9, SENTINEL);
    s.mob(cx - 3, cy, cz + 9, SENTINEL);
    ship(s, cx + 24, cy + 26, cz);
}

pub fn great_city(s: &mut Sculptor, cx: i32, py: i32, cz: i32, theme: &'static Theme) {
    let (radius, n) = (52, s.noise);
    s.cylinder(cx, py, py + 48, cz, 52.0, AIR);
    s.floating_rock(cx, py - 2, cz, 52.0, 30, n.mix("minecraft:end_stone", "weathered_end_stone", 4));
    // Paving, never natural ground, so no giant plant grows in the streets.
    s.cylinder(cx, py - 1, py - 1, cz, 52.0, |x: i32, y: i32, z: i32| {
        let (dx, dz) = (x - cx, z - cz);
        let d = dist(dx, dz) as i32;
        if d <= 13 {
            if d % 4 == 0 { RUNES } else { "polished_end_stone" }
        } else if dx.abs() <= 2 || dz.abs() <= 2 {
            if dx == 0 || dz == 0 { "aurorite_bricks" } else { PURPUR }
        } else if d % 9 == 0 {
            "minecraft:end_stone_bricks"
        } else if n.chance(x, y, z, 5) {
            theme.wall
        } else {
            "polished_end_stone"
        }
    });
    // Outer wall, four gates and eight watchtowers.
    s.ring(cx, py, py + 6, cz, 49.5, 52.0, n.mix(BRICKS, "cracked_builder_bricks", 8));
    s.ring(cx, py + 7, py + 7, cz, 49.5, 52.0, checker("builder_brick_wall", AIR));
    for gate in DIRS {
        let ((gx, gz), (ax, az)) = (gate.step(), gate.clockwise().step());
        let (near, far) = (radius - 4, radius + 1);
        s.fill(cx + gx * near - ax * 2, py, cz + gz * near - az * 2, cx + gx * far + ax * 2, py + 4, cz + gz * far + az * 2, AIR);
        let (mx, mz) = (cx + gx * (radius - 7), cz + gz * (radius - 7));
        s.mob(mx + ax * 3, py, mz + az * 3, SENTINEL);
        s.mob(mx - ax * 3, py, mz - az * 3, SENTINEL);
        for k in (18..radius - 4).step_by(8) {
            for sign in [-4, 4] {
                let (lx, lz) = (cx + gx * k + ax * sign, cz + gz * k + az * sign);
                s.fill(lx, py, lz, lx, py + 2, lz, POST);
                s.set(lx, py + 3, lz, theme.light);
            }
        }
    }
    for a in around(8) {
        let (tx, tz) = polar(cx, cz, TAU / 16.0 + a, 51.0);
        tower(s, tx, py, tz, 4, 14, false);
    }
    spire(s, cx, py, cz);
    // Six districts around the spire, shuffled.
    let mut order = [0, 1, 2, 3, 4, 5];
    for i in (1..6).rev() {
        order.swap(i, s.rng.below(i as i32 + 1) as usize);
    }
    for (a, district) in around(6).zip(order) {
        let (x, z) = polar(cx, cz, TAU / 12.0 + a, 31.0);
        let face = Dir::towards((x, z), (cx, cz));
        match district {
            0 => market(s, x, py, z, theme),
            1 => {
                tower(s, x, py, z, 6, 26, true);
                door(s, x, py, z, 6, door_side((x, z), (cx, cz)));
                bridge(s, (cx, cz), 10, (x, z), 6, py + 17);
            }
            2 => forge_hall(s, x, py, z, face),
            3 => gardens(s, x, py, z),
            4 => barracks(s, x, py, z, face),
            _ => sanctum(s, x, py, z),
        }
    }
    for a in around(6) {
        let (x, z) = polar(cx, cz, TAU / 24.0 + a, 43.0);
        let height = 12 + s.rng.below(10);
        tower(s, x, py, z, 4, height, false);
        door(s, x, py, z, 4, door_side((x, z), (cx, cz)));
    }
}

/// Purpur banded with builder bricks at every floor.
fn tower_wall(n: Noise, base: i32) -> impl Fn(i32, i32, i32) -> B + Copy {
    let purpur = n.mix(PURPUR, "cracked_purpur_block", 10);
    move |x, y, z| if (y - base + 1).rem_euclid(6) == 0 { BRICKS } else { purpur(x, y, z) }
}

/// A floor every 6 blocks, a ladder up the east wall, windows and a pointed roof. Grand towers
/// furnish each floor as a room.
fn tower(s: &mut Sculptor, x: i32, y: i32, z: i32, radius: i32, height: i32, grand: bool) {
    let (levels, n) = (height / 6, s.noise);
    let (height, r) = (levels * 6, f64::from(radius));
    s.tower(x, y - 1, y + height, z, r, tower_wall(n, y), PURPUR);
    let offset = s.rng.below(UPPER.len() as i32) as usize;
    for k in 0..levels {
        let floor = y - 1 + 6 * k;
        if k > 0 {
            s.cylinder(x, floor, floor, z, r - 1.0, PURPUR);
        }
        for (dx, dz) in DIRS.map(Dir::step) {
            s.fill(x + dx * radius, floor + 2, z + dz * radius, x + dx * radius, floor + 3, z + dz * radius, GLASS);
        }
        s.set(x, floor + 5, z, LANTERN);
        if grand {
            furnish(s, x, floor, z, radius - 2, if k == 0 { Room::Hall } else { UPPER[(offset + k as usize) % UPPER.len()] });
        } else if k == if levels == 3 { 1 } else { levels - 1 } {
            // Never on the third floor, where the bridges come in.
            s.chest(x - radius + 2, floor + 1, z, Dir::East, "chests/builder_city");
        }
        if k > 0 && n.chance(x, floor, z, 2) {
            s.mob(x - 1, floor + 2, z - 1, SPECTER);
        }
    }
    let lx = x + radius - 2;
    s.fill(lx, y, z, lx, y + height - 1, z, LADDER);
    s.fill(lx + 1, y, z, lx + 1, y + height - 1, z, BRICKS);
    s.set(lx, y + height, z, AIR);
    s.ring(x, y + height + 1, y + height + 1, z, r - 1.0, r, checker(PILLAR, AIR));
    let spike = radius * 2 + 2;
    s.cone(x, y + height + 2, z, r - 1.5, spike, |_: i32, py: i32, _: i32| if (py - y) % 3 == 0 { "chiseled_purpur" } else { PURPUR });
    s.set(x, y + height + 2 + spike, z, "minecraft:end_rod");
    if n.chance(x, y, z, 2) {
        s.mob(x, y + height + 1, z - radius + 2, SHULKER);
    }
}

/// `w` is how far the furniture stands from the middle.
fn furnish(s: &mut Sculptor, x: i32, floor: i32, z: i32, w: i32, room: Room) {
    let y = floor + 1;
    match room {
        Room::Hall => {
            s.fill(x - w, y, z - 1, x - w, y, z + 1, RUNES);
            s.set(x - w, y + 1, z, "aurorite_lamp");
            s.mob(x - 1, y, z, SENTINEL);
        }
        Room::Library => {
            for (dx, dz) in [(-w, 0), (0, -w), (0, w)] {
                let (ex, ez) = if dx == 0 { (2, 0) } else { (0, 2) };
                s.fill(x + dx - ex, y, z + dz - ez, x + dx + ex, y + 2, z + dz + ez, "minecraft:bookshelf");
            }
            s.set(x, y, z, "minecraft:lectern[facing=east]");
            s.chest(x - w + 1, y, z + 2, Dir::East, "chests/builder_city_library");
        }
        Room::Forge => {
            s.set(x - w, y, z - 1, "minecraft:smithing_table");
            s.set(x - w, y, z, "minecraft:blast_furnace[facing=east]");
            s.set(x - w, y, z + 1, "minecraft:anvil[facing=north]");
            s.set(x, y, z - w, "minecraft:lava_cauldron");
            s.set(x, y, z + w, "voidite_block");
            s.chest(x - w + 1, y, z + 2, Dir::East, "chests/builder_city_forge");
        }
        Room::Nest => {
            s.fill(x - 1, floor, z - 1, x + 1, floor, z + 1, "void_soil");
            s.mob(x - w, y, z - 1, SHULKER);
            s.mob(x - 1, y, z + w, SHULKER);
            s.mob(x - 1, y, z - w, SHULKER);
            s.chest(x, y, z, Dir::South, "chests/builder_city");
        }
        Room::Quarters => {
            s.set(x - w, y, z - 1, "minecraft:purple_bed[facing=west,part=head]");
            s.set(x - w + 1, y, z - 1, "minecraft:purple_bed[facing=west,part=foot]");
            s.set(x - w, y, z + 1, "minecraft:purple_carpet");
            s.set(x - w, y, z + 2, "minecraft:barrel[facing=up]");
            s.mob(x, y + 1, z, SPECTER);
        }
        Room::Treasury => {
            s.fill(x - 1, floor, z - 1, x + 1, floor, z + 1, RUNES);
            s.chest(x - w + 1, y, z - 1, Dir::East, "chests/builder_city_treasure");
            s.chest(x - w + 1, y, z + 1, Dir::East, "chests/builder_city_treasure");
            s.set(x, y, z, "aurorite_cluster");
            s.mob(x + 1, y + 1, z + 1, SPECTER);
            s.mob(x - 1, y + 1, z - 1, SPECTER);
        }
    }
}

/// A doorway through a round wall, with a step out and two lamps.
fn door(s: &mut Sculptor, x: i32, y: i32, z: i32, radius: i32, side: Dir) {
    let ((dx, dz), (ax, az)) = (side.step(), side.clockwise().step());
    for depth in radius - 2..=radius + 1 {
        let half = i32::from(depth > radius);
        for w in -half..=half {
            let (px, pz) = (x + dx * depth + ax * w, z + dz * depth + az * w);
            s.fill(px, y, pz, px, y + 2, pz, AIR);
            if depth >= radius {
                s.set(px, y - 1, pz, "polished_veiled_obsidian");
            }
        }
    }
    for w in [-2, 2] {
        s.set(x + dx * (radius + 1) + ax * w, y + 2, z + dz * (radius + 1) + az * w, LANTERN);
    }
}

/// A bridge between two round towers, cutting a doorway through both walls.
fn bridge(s: &mut Sculptor, a: (i32, i32), ra: i32, b: (i32, i32), rb: i32, floor: i32) {
    let len = dist(b.0 - a.0, b.1 - a.1);
    let (ux, uz) = (f64::from(b.0 - a.0) / len, f64::from(b.1 - a.1) / len);
    let from = |p: (i32, i32), r: i32| (round(f64::from(p.0) + ux * f64::from(r)), round(f64::from(p.1) + uz * f64::from(r)));
    let ((ax, az), (bx, bz)) = (from(a, ra - 2), from(b, 2 - rb));
    let paving = s.noise.mix(PURPUR, "polished_end_stone", 5);
    s.line([ax, floor, az], [bx, floor, bz], 1, paving);
    for up in 1..=3 {
        s.line([ax, floor + up, az], [bx, floor + up, bz], 0, AIR);
    }
}

/// Never east: the east wall of every tower holds its ladder.
fn door_side(from: (i32, i32), to: (i32, i32)) -> Dir {
    match Dir::towards(from, to) {
        Dir::East if to.1 >= from.1 => Dir::South,
        Dir::East => Dir::North,
        side => side,
    }
}

/// The flying ship: the elytra on its stern bulkhead, two chests in the hold.
fn ship(s: &mut Sculptor, sx: i32, sy: i32, sz: i32) {
    let hull = s.noise.mix(PURPUR, PILLAR, 6);
    for dx in -10..=10i32 {
        let w = 3.8 * (1.0 - (f64::from(dx) / 10.5).powi(2)).sqrt();
        for dz in -4..=4i32 {
            let (x, z, a) = (sx + dx, sz + dz, f64::from(dz.abs()));
            if a <= w - 2.0 {
                s.set(x, sy, z, hull);
            }
            for (layer, inset) in [(1, 1.0), (2, 0.3)] {
                if a <= w - inset {
                    let wall = a > w - inset - 1.0 || dx == -6 || dx == 7 || dx.abs() >= 8;
                    s.set(x, sy + layer, z, if wall { hull(x, sy + layer, z) } else { AIR });
                }
            }
            if a <= w - 0.3 {
                s.set(x, sy + 3, z, PURPUR);
                if a > w - 1.3 {
                    s.set(x, sy + 4, z, "minecraft:purpur_slab");
                }
            }
        }
    }
    s.fill(sx + 6, sy + 1, sz, sx + 6, sy + 3, sz, LADDER);
    s.fill(sx - 1, sy + 4, sz, sx - 1, sy + 13, sz, PILLAR);
    for y in 6..=12i32 {
        let half = 3 - (y - 9).abs() / 2;
        for dz in (-half..=half).filter(|&d| d != 0) {
            s.set(sx - 2, sy + y, sz + dz, "minecraft:magenta_stained_glass");
        }
    }
    s.set(sx + 10, sy + 4, sz, "minecraft:dragon_head[rotation=12]");
    s.spawn(sx - 5, sy + 2, sz, Spawn::Elytra(Dir::East));
    s.chest(sx + 3, sy + 1, sz - 1, Dir::South, "chests/builder_city_ship");
    s.chest(sx + 3, sy + 1, sz + 1, Dir::North, "chests/builder_city_ship");
    s.set(sx, sy + 2, sz, LANTERN);
    s.mob(sx - 4, sy + 4, sz - 1, SHULKER);
    s.mob(sx - 4, sy + 4, sz + 1, SHULKER);
    s.mob(sx + 2, sy + 5, sz, SPECTER);
}

/// Three narrowing sections; the vault and its colossus are on the top floor.
fn spire(s: &mut Sculptor, cx: i32, py: i32, cz: i32) {
    let wall = tower_wall(s.noise, py);
    for (radius, from, to) in [(10, 0, 30), (8, 30, 54), (6, 54, 72)] {
        let r = f64::from(radius);
        s.tower(cx, py - 1 + from, py + to, cz, r, wall, PURPUR);
        for k in (from + 6..to).step_by(6) {
            s.cylinder(cx, py - 1 + k, py - 1 + k, cz, r - 1.0, PURPUR);
            for (dx, dz) in DIRS.map(Dir::step) {
                s.fill(cx + dx * radius, py + k + 1, cz + dz * radius, cx + dx * radius, py + k + 2, cz + dz * radius, GLASS);
            }
            s.set(cx, py + k + 4, cz, "aurorite_lamp");
        }
        s.ring(cx, py - 1 + from, py - 1 + from, cz, r - 1.0, r + 2.0, "polished_veiled_obsidian");
    }
    s.fill(cx + 4, py, cz, cx + 4, py + 71, cz, LADDER);
    s.fill(cx + 5, py, cz, cx + 5, py + 71, cz, BRICKS);
    door(s, cx, py, cz, 10, Dir::South);
    door(s, cx, py, cz, 10, Dir::North);
    s.ring(cx, py + 73, py + 73, cz, 4.0, 6.0, checker("aurorite_brick_wall", AIR));
    s.cone(cx, py + 73, cz, 4.5, 14, |_: i32, y: i32, _: i32| if y % 3 == 0 { "aurorite_block" } else { GLASS });
    s.set(cx, py + 87, cz, "minecraft:end_rod");
    let vault = py + 65;
    s.fill(cx - 2, vault, cz - 2, cx + 2, vault, cz + 2, RUNES);
    s.chest(cx - 3, vault + 1, cz, Dir::East, "chests/great_city_vault");
    s.chest(cx, vault + 1, cz - 3, Dir::South, "chests/builder_city_treasure");
    s.chest(cx, vault + 1, cz + 3, Dir::North, "chests/builder_city_treasure");
    s.mob(cx, vault + 1, cz, "builder_colossus");
    for k in (1..11).step_by(3) {
        s.mob(cx - 2, py + 6 * k, cz + 2, SPECTER);
    }
}

/// Stalls around a lantern fountain, where the Wanderers still come to trade.
fn market(s: &mut Sculptor, x: i32, y: i32, z: i32, theme: &Theme) {
    s.cylinder(x, y - 1, y - 1, z, 10.0, "polished_end_stone");
    s.cylinder(x, y - 1, y - 1, z, 2.5, "aurorite_bricks");
    s.fill(x, y, z, x, y + 2, z, "polished_violet_basalt");
    s.set(x, y + 3, z, "aurorite_lamp");
    for (i, a) in around(6).enumerate() {
        let (sx, sz) = polar(x, z, a, 7.0);
        stall(s, sx, y, sz, CANOPIES[i], if i % 2 == 0 { "minecraft:barrel[facing=up]" } else { theme.accent });
        s.errant(sx + (x - sx).signum() * 2, y, sz + (z - sz).signum() * 2, Some(i));
    }
}

fn forge_hall(s: &mut Sculptor, x: i32, y: i32, z: i32, face: Dir) {
    let bricks = s.noise.mix(BRICKS, "cracked_builder_bricks", 6);
    s.room(x - 7, y - 1, z - 5, x + 7, y + 7, z + 5, "polished_veiled_obsidian", bricks, "builder_brick_slab");
    // The channel is lined, so the lava never drips through the island.
    s.fill(x - 5, y - 2, z - 1, x + 5, y - 1, z + 1, "minecraft:obsidian");
    s.fill(x - 4, y - 1, z, x + 4, y - 1, z, "minecraft:lava");
    for dx in (-5..=5).step_by(2) {
        s.set(x + dx, y, z - 4, "minecraft:blast_furnace[facing=south]");
        s.set(x + dx, y, z + 4, if dx % 4 == 1 { "minecraft:smithing_table" } else { "minecraft:anvil[facing=east]" });
    }
    for dx in (-6..=6).step_by(4) {
        s.set(x + dx, y + 5, z, "aurorite_lamp");
    }
    s.fill(x + 5, y + 7, z - 3, x + 6, y + 12, z - 2, BRICKS);
    open_side(s, x, y, z, 7, 5, face);
    s.chest(x - 6, y, z - 3, Dir::East, "chests/builder_city_forge");
    s.chest(x - 6, y, z + 3, Dir::East, "chests/builder_city_forge");
    s.mob(x + 3, y, z + 2, SENTINEL);
}

/// A 3x3 doorway in the wall of a rectangular hall.
fn open_side(s: &mut Sculptor, x: i32, y: i32, z: i32, half_x: i32, half_z: i32, face: Dir) {
    let ((dx, dz), (ax, az)) = (face.step(), face.clockwise().step());
    let (px, pz) = (x + dx * half_x, z + dz * half_z);
    s.fill(px - ax, y, pz - az, px + ax, y + 2, pz + az, AIR);
}

fn gardens(s: &mut Sculptor, x: i32, y: i32, z: i32) {
    let moss = s.noise.mix("end_moss", "amber_moss", 3);
    s.cylinder(x, y - 1, y - 1, z, 10.0, moss);
    s.cylinder(x, y - 2, y - 2, z, 3.5, "polished_end_stone");
    s.cylinder(x, y - 1, y - 1, z, 3.0, "minecraft:water");
    let crowns =
        ["chorus_bloom", "amber_leaves[persistent=true]", "golden_chorus_bloom", "amber_leaves[persistent=true]", "azure_chorus_bloom"];
    for (i, a) in around(5).enumerate() {
        let (tx, tz) = polar(x, z, a, 7.0);
        s.dome(tx, y + 4, tz, 2.5, 0.0, crowns[i]);
        s.fill(tx, y, tz, tx, y + 4, tz, if i % 2 == 1 { "amber_log" } else { "chorus_log" });
    }
    for i in 0..18 {
        let (dx, dz) = (s.rng.below(19) - 9, s.rng.below(19) - 9);
        if (4.1..9.5).contains(&dist(dx, dz)) {
            s.decorate(x + dx, y, z + dz, if i % 2 == 0 { "chorus_grass" } else { "amber_bloom" });
        }
    }
}

/// Where the sentinels wait for orders that will never come.
fn barracks(s: &mut Sculptor, x: i32, y: i32, z: i32, face: Dir) {
    let walls = s.noise.mix(PURPUR, "cracked_purpur_block", 6);
    s.room(x - 6, y - 1, z - 6, x + 6, y + 8, z + 6, BRICKS, walls, "minecraft:purpur_slab");
    for (px, pz) in [(-4, -4), (4, -4), (-4, 4), (4, 4)] {
        s.fill(x + px, y, z + pz, x + px, y + 7, z + pz, PILLAR);
    }
    s.set(x, y + 6, z, LANTERN);
    open_side(s, x, y, z, 6, 6, face);
    s.mob(x - 2, y, z - 2, SENTINEL);
    s.mob(x + 2, y, z + 2, SENTINEL);
    s.mob(x + 2, y, z - 2, SENTINEL);
    s.mob(x, y + 3, z, SPECTER);
    s.chest(x - 5, y, z, Dir::East, "chests/builder_city_treasure");
}

/// A round temple with a working gate to the Dawn.
fn sanctum(s: &mut Sculptor, x: i32, y: i32, z: i32) {
    s.cylinder(x, y - 1, y - 1, z, 8.0, "aurorite_bricks");
    s.ring(x, y - 1, y - 1, z, 6.0, 7.0, RUNES);
    for a in around(8) {
        let (px, pz) = polar(x, z, a, 7.0);
        s.fill(px, y, pz, px, y + 6, pz, "aurorite_bricks");
        s.set(px, y + 7, pz, "aurorite_lamp");
    }
    gate_arch(s, x, y, z, RUNES);
}
