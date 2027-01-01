//! The Wanderers' villages and hamlets.
use super::sculptor::{AIR, B, DIRS, Dir, Sculptor, around, dist, polar};
use super::theme::{GLASS, Theme};
use crate::facing;
use std::f64::consts::TAU;

pub const FENCE: B = "chorus_fence";
pub const WATER: B = "minecraft:water";
pub const JOBS: [B; 3] = ["minecraft:cartography_table", "minecraft:smithing_table", "minecraft:composter"];
pub const CORNERS: [(i32, i32); 4] = [(-1, -1), (1, -1), (-1, 1), (1, 1)];
pub const CANOPIES: [B; 6] = [
    "minecraft:magenta_wool",
    "minecraft:cyan_wool",
    "minecraft:purple_wool",
    "minecraft:yellow_wool",
    "minecraft:light_blue_wool",
    "minecraft:pink_wool",
];

/// A stall: four posts, a cloth, and a barrel or a sample of the goods.
pub fn stall(s: &mut Sculptor, x: i32, y: i32, z: i32, cloth: B, goods: B) {
    for (px, pz) in CORNERS {
        s.fill(x + px, y, z + pz, x + px, y + 2, z + pz, FENCE);
    }
    s.fill(x - 1, y + 3, z - 1, x + 1, y + 3, z + 1, cloth);
    s.set(x, y, z, goods);
}

pub fn village(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    let (radius, n) = (28.5, s.noise);
    s.cylinder(cx, cy - 7, cy - 2, cz, radius, t.rock);
    s.cylinder(cx, cy - 1, cy - 1, cz, radius, |x: i32, y: i32, z: i32| {
        let (dx, dz) = (x - cx, z - cz);
        let d = dist(dx, dz);
        if d <= 6.5 {
            if (d.round() as i32) % 3 == 0 { t.trim } else { t.floor }
        } else if ((d > 11.5 && d <= 13.5) || dx.abs() <= 1 || dz.abs() <= 1) && !n.chance(x, y, z, 6) {
            t.floor
        } else {
            t.ground
        }
    });
    s.cylinder(cx, cy, cy + 18, cz, radius, AIR);
    fountain(s, cx, cy, cz, t);
    // Houses on a ring, doors towards the plaza.
    let houses = 7 + s.rng.below(3);
    let start = s.rng.unit() * TAU;
    let mut doorsteps = vec![];
    for (i, a) in around(houses).enumerate() {
        let angle = start + a + (s.rng.unit() - 0.5) * 0.2;
        let (hx, hz) = polar(cx, cz, angle, 21.0);
        let face = Dir::towards((hx, hz), (cx, cz));
        let job = JOBS[i % 3];
        let kind = s.rng.below(4);
        doorsteps.push(house(s, kind, [hx, cy, hz], face, t, job));
    }
    for (i, canopy) in CANOPIES.iter().enumerate().take(4) {
        let (sx, sz) = polar(cx, cz, TAU / 8.0 + TAU / 4.0 * i as f64, 8.5);
        stall(s, sx, cy, sz, canopy, if i % 2 == 0 { "minecraft:barrel[facing=up]" } else { t.accent });
        if i < 2 {
            s.errant(sx + (cx - sx).signum() * 2, cy, sz + (cz - sz).signum() * 2, None);
        }
    }
    // Chorus beds and lamp posts between the houses.
    for (i, a) in around(houses).enumerate() {
        let (bx, bz) = polar(cx, cz, start + a + TAU / f64::from(houses) / 2.0, 17.0);
        if i % 2 == 0 {
            s.fill(bx - 1, cy - 1, bz - 1, bx + 1, cy - 1, bz + 1, "minecraft:end_stone");
            s.set(bx, cy - 1, bz, WATER);
            for (px, pz) in CORNERS {
                s.set(bx + px, cy, bz + pz, "minecraft:chorus_flower");
            }
        } else {
            s.fill(bx, cy, bz, bx, cy + 1, bz, FENCE);
            s.set(bx, cy + 2, bz, t.light);
        }
    }
    for a in around(8) {
        let (lx, lz) = polar(cx, cz, a + TAU / 16.0, 10.5);
        s.fill(lx, cy, lz, lx, cy + 1, lz, "minecraft:end_stone_brick_wall");
        s.set(lx, cy + 2, lz, "purpur_lantern");
    }
    // The owners last, each on a clear doorstep whatever was planted there.
    for (i, (x, z)) in doorsteps.into_iter().enumerate() {
        s.fill(x, cy, z, x, cy + 2, z, AIR);
        s.errant(x, cy, z, Some(i));
    }
}

/// A basin around a lantern column.
pub fn fountain(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &Theme) {
    s.ring(cx, cy, cy, cz, 2.5, 3.5, t.trim);
    s.cylinder(cx, cy, cy, cz, 2.5, WATER);
    s.cylinder(cx, cy - 1, cy - 1, cz, 2.5, t.floor);
    s.fill(cx, cy, cz, cx, cy + 3, cz, t.pillar);
    s.set(cx, cy + 4, cz, t.light);
}
/// One of the four kinds of house. Answers where its doorstep is.
pub fn house(s: &mut Sculptor, kind: i32, [x, y, z]: [i32; 3], face: Dir, t: &Theme, job: B) -> (i32, i32) {
    let depth = match kind {
        0 => hut(s, x, y, z, face, t, job),
        1 => cottage(s, x, y, z, face, t, job, 4),
        2 => tower_house(s, x, y, z, face, t, job),
        _ => cottage(s, x, y, z, face, t, job, 6),
    };
    let (fx, fz) = face.step();
    (x + fx * (depth + 2), z + fz * (depth + 2))
}

/// Each house returns how far its door is from its centre.
fn hut(s: &mut Sculptor, x: i32, y: i32, z: i32, face: Dir, t: &Theme, job: B) -> i32 {
    s.tower(x, y - 1, y + 3, z, 3.5, t.wall, t.floor);
    s.cone(x, y + 4, z, 4.5, 5, t.roof);
    s.set(x, y + 9, z, t.light);
    for side in DIRS.into_iter().filter(|&d| d != face) {
        let (dx, dz) = side.step();
        s.set(x + dx * 3, y + 1, z + dz * 3, GLASS);
    }
    doorway(s, x, y, z, face, 3);
    s.set(x, y + 3, z, t.light);
    let (fx, fz) = face.step();
    s.set(x - fx * 2, y, z - fz * 2, job);
    3
}

/// A gabled house seven wide and `2 * half_depth + 1` deep.
#[allow(clippy::too_many_arguments)]
fn cottage(s: &mut Sculptor, x: i32, y: i32, z: i32, face: Dir, t: &Theme, job: B, half_depth: i32) -> i32 {
    let half_width = 3;
    let along_x = face.along_x();
    let (hx, hz) = if along_x { (half_depth, half_width) } else { (half_width, half_depth) };
    let wall = |px: i32, _: i32, pz: i32| if (px - x).abs() == hx && (pz - z).abs() == hz { t.pillar } else { t.wall };
    s.room(x - hx, y - 1, z - hz, x + hx, y + 4, z + hz, t.floor, wall, t.wall);
    for k in 0..=half_width + 1 {
        let across = half_width + 1 - k;
        let block = if across == 0 { t.trim } else { t.roof };
        let (rx, rz) = if along_x { (hx + 1, across) } else { (across, hz + 1) };
        s.fill(x - rx, y + 4 + k, z - rz, x + rx, y + 4 + k, z + rz, block);
    }
    for d in (-half_depth + 2..=half_depth - 2).step_by(2) {
        for side in [-1, 1] {
            let (wx, wz) = if along_x { (d, side * hz) } else { (side * hx, d) };
            s.set(x + wx, y + 2, z + wz, GLASS);
        }
    }
    doorway(s, x, y, z, face, half_depth);
    s.set(x, y + 3, z, t.light);
    let ((fx, fz), side) = (face.step(), face.clockwise());
    let (ax, az) = side.step();
    s.set(x - fx * (half_depth - 1), y, z - fz * (half_depth - 1), job);
    let (bx, bz) = (x + ax * 2 - fx * (half_depth - 2), z + az * 2 - fz * (half_depth - 2));
    s.set(bx, y, bz, facing!(face.opposite(), "minecraft:purple_bed", ",part=head"));
    s.set(bx + fx, y, bz + fz, facing!(face.opposite(), "minecraft:purple_bed", ",part=foot"));
    s.chest(x - ax * 2, y, z - az * 2, side, "chests/errant_house");
    half_depth
}

/// Workshop downstairs, bed upstairs, ladder on the east wall (so its door is never east).
fn tower_house(s: &mut Sculptor, x: i32, y: i32, z: i32, face: Dir, t: &Theme, job: B) -> i32 {
    let face = if face == Dir::East { Dir::North } else { face };
    s.tower(x, y - 1, y + 9, z, 3.5, t.wall, t.floor);
    s.cylinder(x, y + 4, y + 4, z, 2.5, t.floor);
    s.cylinder(x, y + 10, y + 10, z, 2.5, t.roof);
    s.ring(x, y + 10, y + 10, z, 2.5, 3.5, |px: i32, _: i32, pz: i32| if (px + pz) & 1 == 0 { t.trim } else { AIR });
    s.fill(x + 2, y, z, x + 2, y + 4, z, "minecraft:ladder[facing=west]");
    for side in DIRS {
        let (dx, dz) = side.step();
        s.set(x + dx * 3, y + 6, z + dz * 3, GLASS);
    }
    doorway(s, x, y, z, face, 3);
    s.set(x, y + 3, z, t.light);
    s.set(x, y + 8, z, t.light);
    let (fx, fz) = face.step();
    s.set(x - fx * 2, y, z - fz * 2, job);
    s.set(x - 1, y + 5, z, "minecraft:purple_bed[facing=north,part=head]");
    s.set(x - 1, y + 5, z + 1, "minecraft:purple_bed[facing=north,part=foot]");
    s.chest(x, y + 5, z - 2, Dir::South, "chests/errant_house");
    3
}

fn doorway(s: &mut Sculptor, x: i32, y: i32, z: i32, face: Dir, depth: i32) {
    let (fx, fz) = face.step();
    let (px, pz) = (x + fx * depth, z + fz * depth);
    s.fill(px, y, pz, px, y + 1, pz, AIR);
    s.set(px + fx, y - 1, pz + fz, "polished_end_stone");
}

/// Four chorus huts around a lantern plaza.
pub fn hamlet(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, _: &'static Theme) {
    s.cylinder(cx, cy - 5, cy - 2, cz, 14.5, "minecraft:end_stone");
    s.cylinder(cx, cy - 1, cy - 1, cz, 14.5, |x: i32, _: i32, z: i32| {
        let (dx, dz) = (x - cx, z - cz);
        if dist(dx, dz) <= 4.5 || dx.abs() <= 1 || dz.abs() <= 1 { "polished_end_stone" } else { "end_moss" }
    });
    s.cylinder(cx, cy, cy + 9, cz, 14.5, AIR);
    s.fill(cx, cy, cz, cx, cy + 3, cz, "polished_violet_basalt");
    s.set(cx, cy + 4, cz, "purpur_lantern");
    let blooms = ["azure_chorus_bloom", "golden_chorus_bloom", "white_chorus_bloom", "crimson_chorus_bloom"];
    for ((px, pz), bloom) in CORNERS.into_iter().zip(blooms) {
        s.set(cx + px * 2, cy, cz + pz * 2, bloom);
    }
    for (i, (side, job)) in DIRS.into_iter().zip([JOBS[2], JOBS[0], "minecraft:lectern", JOBS[1]]).enumerate() {
        let (dx, dz) = side.step();
        chorus_hut(s, cx + dx * 9, cy, cz + dz * 9, side.opposite(), job);
        s.errant(cx + dx * 3, cy, cz + dz * 3, if i < 3 { Some(i) } else { None });
    }
}

/// A 7x7 chorus-wood hut with a stepped purpur roof.
fn chorus_hut(s: &mut Sculptor, x: i32, y: i32, z: i32, door: Dir, job: B) {
    s.room(
        x - 3,
        y - 1,
        z - 3,
        x + 3,
        y + 4,
        z + 3,
        "chorus_planks",
        |px: i32, py: i32, pz: i32| {
            let (ax, az) = ((px - x).abs(), (pz - z).abs());
            if ax == 3 && az == 3 {
                "stripped_chorus_log"
            } else if py == y + 1 && (ax == 0 || az == 0) {
                GLASS
            } else {
                "chorus_planks"
            }
        },
        "chorus_planks",
    );
    for k in 0..4 {
        let r = 4 - k;
        s.walls(x - r, y + 4 + k, z - r, x + r, y + 4 + k, z + r, "minecraft:purpur_block");
    }
    s.fill(x - 1, y + 7, z - 1, x + 1, y + 7, z + 1, "chiseled_purpur");
    let (dx, dz) = door.step();
    s.fill(x + dx * 3, y, z + dz * 3, x + dx * 3, y + 1, z + dz * 3, AIR);
    s.set(x, y + 3, z, "aurorite_lamp");
    s.set(x - dx * 2, y, z - dz * 2, job);
}
