//! The Wanderers' towns: a great centre and eight districts, each on its own island, joined by bridges.
use super::sculptor::{AIR, B, Bounds, DIRS, Dir, Noise, Rng, Sculptor, around, dist, polar, round};
use super::theme::{GLASS, Theme};
use super::villages::{CANOPIES, CORNERS, FENCE, JOBS, WATER, fountain, house, stall};
use mod_api::{LegacyRandom, RandomSource};
use std::f64::consts::TAU;

/// `structure_set/errant_town.json`, checked by a test.
const SPACING: i32 = 32;
const SEPARATION: i32 = 18;
const SALT: i64 = 60_431_977;
/// How far a town reaches from its centre: a structure may not pass 8 chunks.
pub const REACH: i32 = 112;

const CENTRE: f64 = 38.0;
const DISTRICT: f64 = 24.0;
/// How far bridges run onto the islands they join.
const OVERLAP: f64 = 3.0;
/// The most a district stands above or below the centre: more, and its bridge would be too steep to walk.
const RISE: i32 = 8;
const PARTS: [&str; 8] =
    ["town_homes", "town_market", "town_farm", "town_forge", "town_towers", "town_docks", "town_library", "town_theatre"];

/// The chunk of a grid cell where the game may start a town (vanilla `RandomSpreadStructurePlacement`).
fn candidate(seed: i64, cell: [i32; 2], [spacing, separation]: [i32; 2], salt: i64) -> [i32; 2] {
    let mixed = i64::from(cell[0])
        .wrapping_mul(341_873_128_712)
        .wrapping_add(i64::from(cell[1]).wrapping_mul(132_897_987_541))
        .wrapping_add(seed)
        .wrapping_add(salt);
    let mut random = LegacyRandom::new(mixed);
    cell.map(|c| c * spacing + random.next_int_bound(spacing - separation).unwrap_or(0))
}
/// The chunks at most `far` from `chunk` where the game may start a structure of this set.
pub fn candidates(seed: i64, chunk: [i32; 2], far: i32, spread: [i32; 2], salt: i64) -> Vec<[i32; 2]> {
    let cells = |c: i32| (c - far).div_euclid(spread[0])..=(c + far).div_euclid(spread[0]);
    let all = cells(chunk[0]).flat_map(|x| cells(chunk[1]).map(move |z| [x, z]));
    all.map(|cell| candidate(seed, cell, spread, salt)).filter(|at| (0..2).all(|i| (at[i] - chunk[i]).abs() <= far)).collect()
}
/// Whether something `radius` blocks wide around this chunk could stand in a town's way.
pub fn near(seed: i64, chunk: [i32; 2], radius: i32) -> bool {
    !candidates(seed, chunk, (REACH + radius) / 16 + 1, [SPACING, SEPARATION], SALT).is_empty()
}

/// The height of a town here, or `None` where it would not join several islands: some districts
/// must find land, and others stand over the void between.
pub fn site(cx: i32, cz: i32, mut ground: impl FnMut(i32, i32) -> Option<i32>) -> Option<i32> {
    let heights = around(8).filter_map(|a| {
        let (x, z) = polar(cx, cz, a, 81.0);
        ground(x, z)
    });
    let land: Vec<i32> = heights.collect();
    if !(2..=5).contains(&land.len()) {
        return None;
    }
    let mean = land.iter().sum::<i32>() / land.len() as i32;
    Some(ground(cx, cz).map_or(mean, |y| y.clamp(mean - RISE, mean + RISE)))
}

/// One part of a town: its layout, where it stands and what it turns to.
pub struct Part {
    pub layout: &'static str,
    pub at: [i32; 3],
    pub toward: [i32; 3],
}
/// Every part around `centre`. `ground` is the height of the land at a place, if there is any.
pub fn plan(centre: [i32; 3], seed: i64, mut ground: impl FnMut(i32, i32) -> Option<i32>) -> Vec<Part> {
    let [cx, cy, cz] = centre;
    let mut rng = Rng::new(seed);
    let (start, first) = (rng.unit() * TAU, rng.below(8));
    let mut parts = vec![Part { layout: "town", at: centre, toward: centre }];
    let mut districts = vec![];
    for (i, angle) in around(8).enumerate() {
        let (x, z) = polar(cx, cz, start + angle + (rng.unit() - 0.5) * 0.08, 79.0 + rng.unit() * 5.0);
        // On the island that is there, else on one of its own.
        let own = cy + rng.below(2 * RISE - 3) - RISE + 2;
        let y = ground(x, z).filter(|y| *y > cy - 2 * RISE).map_or(own, |y| y.clamp(cy - RISE, cy + RISE));
        districts.push([x, y, z]);
        parts.push(Part { layout: PARTS[(first as usize + i * 3) % 8], at: [x, y, z], toward: centre });
    }
    let mut bridge = |a: [i32; 3], ra: f64, b: [i32; 3], rb: f64| {
        let length = dist(b[0] - a[0], b[2] - a[2]);
        let on = |from: [i32; 3], to: [i32; 3], r: f64| {
            let part = (r - OVERLAP) / length;
            [from[0] + round(f64::from(to[0] - from[0]) * part), from[1], from[2] + round(f64::from(to[2] - from[2]) * part)]
        };
        let (at, toward) = (on(a, b, ra), on(b, a, rb));
        // Half a block a step at the most: nobody has to jump.
        if dist(toward[0] - at[0], toward[2] - at[2]) >= f64::from(2 * (a[1] - b[1]).abs()) + 2.0 * OVERLAP {
            parts.push(Part { layout: "town_bridge", at, toward });
        }
    };
    for (i, &district) in districts.iter().enumerate() {
        bridge(centre, CENTRE, district, DISTRICT);
        bridge(district, DISTRICT, districts[(i + 1) % 8], DISTRICT);
    }
    parts
}

pub fn bridge_bounds(a: [i32; 3], b: [i32; 3]) -> Bounds {
    let edge = |i: usize, low: i32, high: i32| (a[i].min(b[i]) - low, a[i].max(b[i]) + high);
    let (x, y, z) = (edge(0, 3, 3), edge(1, 6, 6), edge(2, 3, 3));
    Bounds { min: [x.0, y.0, z.0], max: [x.1, y.1, z.1] }
}
/// A bridge five wide from one road to another, with a parapet over the void.
pub fn bridge(s: &mut Sculptor, x: i32, y: i32, z: i32, t: &'static Theme) {
    let to = s.toward;
    let (dx, dz) = (f64::from(to[0] - x), f64::from(to[2] - z));
    let length = dx.hypot(dz).max(1.0);
    let Bounds { min, max } = bridge_bounds([x, y, z], to);
    for (px, pz) in s.columns(min[0], min[2], max[0], max[2]) {
        let (ox, oz) = (f64::from(px - x), f64::from(pz - z));
        let along = (ox * dx + oz * dz) / length;
        let across = ((ox * dz - oz * dx) / length).abs();
        if !(-0.5..=length + 0.5).contains(&along) || across > 2.5 {
            continue;
        }
        let run = ((along - OVERLAP) / (length - 2.0 * OVERLAP)).clamp(0.0, 1.0);
        // The height of the walkway in half blocks.
        let halves = 2 * y + round(f64::from(2 * (to[1] - y)) * run);
        let floor = halves.div_euclid(2);
        let sag = 1 + round(3.0 * (1.0 - (run * TAU / 2.0).sin()));
        s.fill(px, floor - 1 - sag, pz, px, floor - 2, pz, t.rock);
        s.set(px, floor - 1, pz, t.floor);
        s.fill(px, floor, pz, px, floor + 4, pz, AIR);
        let open_air = along > OVERLAP && along < length - OVERLAP;
        if open_air && across > 1.6 {
            s.fill(px, floor, pz, px, floor + (halves & 1), pz, t.wall);
            if round(along) % 9 == 4 {
                s.set(px, floor + 1 + (halves & 1), pz, t.light);
            }
        } else if halves & 1 == 1 {
            s.set(px, floor, pz, "polished_end_stone_slab");
        }
    }
}

/// An island of `radius` with its square, its ring road, an avenue to the centre, a parapet and lamps.
fn island(s: &mut Sculptor, [cx, cy, cz]: [i32; 3], radius: f64, square: f64, t: &'static Theme) {
    let (n, to): (Noise, _) = (s.noise, s.toward);
    s.floating_rock(cx, cy - 2, cz, radius, round(radius * 0.6), t.rock);
    let (tx, tz) = (f64::from(to[0] - cx), f64::from(to[2] - cz));
    let far = tx.hypot(tz);
    s.cylinder(cx, cy - 1, cy - 1, cz, radius, |x: i32, y: i32, z: i32| {
        let (dx, dz) = (x - cx, z - cz);
        let d = dist(dx, dz);
        let avenue = if far < 1.0 {
            dx.abs() <= 1 || dz.abs() <= 1
        } else {
            let (ox, oz) = (f64::from(dx), f64::from(dz));
            ox * tx + oz * tz > 0.0 && ((ox * tz - oz * tx) / far).abs() <= 1.6
        };
        if d <= square {
            if (d.round() as i32) % 4 == 0 { t.trim } else { t.floor }
        } else if (avenue || (d > radius - 6.5 && d <= radius - 1.5)) && !n.chance(x, y, z, 9) {
            t.floor
        } else {
            t.ground
        }
    });
    s.cylinder(cx, cy, cy + 34, cz, radius, |x: i32, y: i32, z: i32| {
        let d = dist(x - cx, z - cz);
        if y > cy || d <= square + 1.0 || d > radius - 6.5 {
            return AIR;
        }
        if n.chance(x, 7, z, 9) { "chorus_grass" } else { AIR }
    });
    s.ring(cx, cy, cy, cz, radius - 1.0, radius, t.wall);
    for a in around(round(radius / 2.0)) {
        let (x, z) = polar(cx, cz, a, radius - 7.0);
        lamp(s, x, cy, z, t);
    }
}
fn lamp(s: &mut Sculptor, x: i32, y: i32, z: i32, t: &Theme) {
    s.fill(x, y, z, x, y + 2, z, FENCE);
    s.set(x, y + 3, z, t.light);
}
/// `n` homes `radius` from the middle, clear of the avenue, doors to the square; each has its owner.
#[allow(clippy::too_many_arguments)]
fn homes(s: &mut Sculptor, [cx, cy, cz]: [i32; 3], n: i32, radius: f64, start: f64, kinds: &[i32], t: &'static Theme) {
    let mut doorsteps = vec![];
    for (i, a) in around(n).enumerate() {
        let (x, z) = polar(cx, cz, start + a + TAU / f64::from(n) / 2.0, radius);
        let face = Dir::towards((x, z), (cx, cz));
        doorsteps.push(house(s, kinds[i % kinds.len()], [x, cy, z], face, t, JOBS[i % 3]));
    }
    for (i, (x, z)) in doorsteps.into_iter().enumerate() {
        s.fill(x, cy, z, x, cy + 2, z, AIR);
        if i % 2 == 0 {
            s.errant(x, cy, z, Some(i / 2));
        }
    }
}
/// The angle of the avenue.
fn heading(s: &Sculptor, cx: i32, cz: i32) -> f64 {
    f64::from(s.toward[2] - cz).atan2(f64::from(s.toward[0] - cx))
}

/// The middle of the town: the great hall, a market around it and twelve homes.
pub fn centre(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    island(s, [cx, cy, cz], CENTRE, 16.0, t);
    homes(s, [cx, cy, cz], 12, 23.0, 0.0, &[1, 2, 0], t);
    for (i, a) in around(8).enumerate() {
        let (x, z) = polar(cx, cz, a + TAU / 16.0, 13.0);
        stall(s, x, cy, z, CANOPIES[i % 6], if i % 2 == 0 { "minecraft:barrel[facing=up]" } else { t.accent });
        let (x, z) = polar(cx, cz, a + TAU / 16.0, 10.0);
        s.errant(x, cy, z, Some(i));
    }
    // The great hall: four floors, a ladder up the east wall and a lit spire.
    let (r, floors) = (7.5, 4);
    s.tower(cx, cy - 1, cy + 6 * floors, cz, r, t.wall, t.floor);
    for a in around(8) {
        let (x, z) = polar(cx, cz, a + TAU / 16.0, r - 0.5);
        s.fill(x, cy, z, x, cy + 6 * floors, z, t.pillar);
    }
    s.ring(cx, cy + 6 * floors, cy + 6 * floors, cz, r - 1.0, r + 1.0, t.trim);
    s.cone(cx, cy + 6 * floors + 1, cz, r + 1.0, 9, t.roof);
    s.set(cx, cy + 6 * floors + 10, cz, t.light);
    for k in 0..floors {
        let y = cy + 6 * k;
        if k > 0 {
            s.cylinder(cx, y - 1, y - 1, cz, r - 1.0, t.floor);
        }
        for side in DIRS {
            let (dx, dz) = side.step();
            if k > 0 {
                s.fill(cx + dx * 7, y + 1, cz + dz * 7, cx + dx * 7, y + 2, cz + dz * 7, GLASS);
            } else if side != Dir::East {
                let (wx, wz) = (dz.abs(), dx.abs());
                s.fill(cx + dx * 7 - wx, y, cz + dz * 7 - wz, cx + dx * 7 + wx, y + 2, cz + dz * 7 + wz, AIR);
            }
        }
        for (px, pz) in CORNERS {
            s.set(cx + px * 3, y + 4, cz + pz * 3, t.light);
            let shelf = [t.accent, "minecraft:bookshelf", "minecraft:cartography_table", "minecraft:barrel[facing=up]"][k as usize];
            s.set(cx + px * 4, y, cz + pz * 4, shelf);
        }
    }
    s.set(cx, cy, cz, "minecraft:lodestone");
    s.set(cx, cy + 6, cz, "minecraft:lectern");
    s.set(cx, cy + 12, cz, "minecraft:lectern");
    s.chest(cx, cy + 18, cz - 5, Dir::South, "chests/town_hall");
    s.fill(cx + 6, cy, cz, cx + 6, cy + 18, cz, "minecraft:ladder[facing=west]");
}

pub fn homes_district(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    island(s, [cx, cy, cz], DISTRICT, 5.5, t);
    fountain(s, cx, cy, cz, t);
    let start = heading(s, cx, cz);
    homes(s, [cx, cy, cz], 5, 12.5, start, &[1, 0, 1, 2, 1], t);
}

pub fn market(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    island(s, [cx, cy, cz], DISTRICT, 15.5, t);
    fountain(s, cx, cy, cz, t);
    let start = heading(s, cx, cz);
    for (ring, n) in [(7.5, 6), (13.5, 10)] {
        for (i, a) in around(n).enumerate() {
            let (x, z) = polar(cx, cz, start + a + TAU / f64::from(n) / 2.0, ring);
            stall(s, x, cy, z, CANOPIES[(i + n as usize) % 6], if i % 3 == 0 { t.accent } else { "minecraft:barrel[facing=up]" });
        }
    }
    for (i, a) in around(5).enumerate() {
        let (x, z) = polar(cx, cz, start + a, 10.5);
        s.errant(x, cy, z, Some(i));
    }
}

pub fn farm(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    island(s, [cx, cy, cz], DISTRICT, 0.0, t);
    let start = heading(s, cx, cz);
    // Three fields away from the avenue: rows of chorus between two canals.
    for a in [TAU / 4.0, TAU / 2.0, TAU * 0.75] {
        let (x, z) = polar(cx, cz, start + a, 11.5);
        s.fill(x - 4, cy - 1, z - 3, x + 4, cy - 1, z + 3, "minecraft:end_stone");
        for row in [-2, 2] {
            s.fill(x - 3, cy - 1, z + row, x + 3, cy - 1, z + row, WATER);
        }
        for dx in (-3..=3).step_by(3) {
            for row in [-3, 0, 3] {
                s.set(x + dx, cy, z + row, "minecraft:chorus_flower");
            }
        }
    }
    let (fx, fz) = polar(cx, cz, start, 10.0);
    let face = Dir::towards((cx, cz), (fx, fz));
    let (x, z) = house(s, 1, [cx, cy, cz], face, t, JOBS[2]);
    for (i, a) in around(2).enumerate() {
        let (hx, hz) = polar(cx, cz, start + TAU / 8.0 + a / 2.0, 9.0);
        s.set(hx, cy, hz, if i == 0 { "minecraft:beehive" } else { "minecraft:composter" });
    }
    s.fill(x, cy, z, x, cy + 2, z, AIR);
    s.errant(x, cy, z, Some(2));
}

/// A long hall open to the square: `inside` sets what stands along its back wall.
fn hall(s: &mut Sculptor, [cx, cy, cz]: [i32; 3], t: &'static Theme, inside: [B; 4]) -> (Dir, i32, i32) {
    let face = Dir::towards((cx, cz), (s.toward[0], s.toward[2]));
    let ((fx, fz), (ax, az)) = (face.step(), face.clockwise().step());
    let (hx, hz) = (4 * fx.abs() + 7 * ax.abs(), 4 * fz.abs() + 7 * az.abs());
    let wall = |x: i32, _: i32, z: i32| if (x - cx + z - cz).rem_euclid(4) == 3 { t.pillar } else { t.wall };
    s.room(cx - hx, cy - 1, cz - hz, cx + hx, cy + 6, cz + hz, t.floor, wall, t.wall);
    for k in 0..4 {
        s.fill(
            cx - hx - 1 + k * fx.abs(),
            cy + 6 + k,
            cz - hz - 1 + k * fz.abs(),
            cx + hx + 1 - k * fx.abs(),
            cy + 6 + k,
            cz + hz + 1 - k * fz.abs(),
            t.roof,
        );
    }
    let door = |i: i32, y: i32| (cx + fx * 4 + ax * i, cy + y, cz + fz * 4 + az * i);
    for i in -1..=1 {
        let (x, y, z) = door(i, 0);
        s.fill(x, y, z, x, y + 3, z, AIR);
    }
    for i in [-5, -3, 3, 5] {
        let (x, y, z) = door(i, 2);
        s.fill(x, y, z, x, y + 1, z, GLASS);
    }
    for i in -5..=5 {
        let (x, z) = (cx - fx * 3 + ax * i, cz - fz * 3 + az * i);
        s.set(x, cy, z, inside[i.rem_euclid(4) as usize]);
    }
    for i in [-4, 0, 4] {
        s.set(cx + ax * i, cy + 5, cz + az * i, t.light);
    }
    (face, cx + fx * 6, cz + fz * 6)
}

pub fn forge(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    island(s, [cx, cy, cz], DISTRICT, 11.5, t);
    let goods = ["minecraft:anvil", "minecraft:blast_furnace", "minecraft:lava_cauldron", "minecraft:smithing_table"];
    let (face, x, z) = hall(s, [cx, cy, cz], t, goods);
    let ((fx, fz), (ax, az)) = (face.step(), face.clockwise().step());
    for side in [-1, 1] {
        let (px, pz) = (cx - fx * 7 + ax * 5 * side, cz - fz * 7 + az * 5 * side);
        s.fill(px - 1, cy, pz - 1, px + 1, cy + 13, pz + 1, t.pillar);
        s.set(px, cy + 14, pz, "minecraft:campfire");
        s.errant(x + ax * 2 * side, cy, z + az * 2 * side, Some(1));
    }
    s.set(cx, cy, cz, "minecraft:grindstone[face=floor]");
}

pub fn library(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    island(s, [cx, cy, cz], DISTRICT, 11.5, t);
    let shelf = "minecraft:bookshelf";
    let (face, x, z) = hall(s, [cx, cy, cz], t, [shelf, shelf, "minecraft:lectern", shelf]);
    let (ax, az) = face.clockwise().step();
    for side in [-1, 1] {
        let (px, pz) = (cx + ax * 6 * side, cz + az * 6 * side);
        s.fill(px, cy, pz, px, cy + 3, pz, shelf);
        s.set(cx + ax * 3 * side, cy, cz + az * 3 * side, "minecraft:cartography_table");
        s.errant(x + ax * 2 * side, cy, z + az * 2 * side, Some(0));
    }
}

pub fn towers(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    island(s, [cx, cy, cz], DISTRICT, 6.5, t);
    let start = heading(s, cx, cz);
    homes(s, [cx, cy, cz], 5, 13.0, start, &[2], t);
    lookout(s, [cx, cy, cz], 22, t);
}
/// A slim tower, a ladder inside its east wall, a platform on top with a gap where the ladder comes out.
fn lookout(s: &mut Sculptor, [x, y, z]: [i32; 3], height: i32, t: &Theme) {
    s.tower(x, y - 1, y + height, z, 2.5, t.wall, t.floor);
    s.cylinder(x, y + height, y + height, z, 4.5, t.floor);
    s.ring(x, y + height + 1, y + height + 1, z, 3.5, 4.5, t.wall);
    s.fill(x - 2, y, z, x - 2, y + 1, z, AIR);
    s.fill(x + 1, y, z, x + 1, y + height, z, "minecraft:ladder[facing=west]");
    s.set(x - 1, y + height + 1, z, t.light);
}

/// An airship moored to a tall mast.
pub fn docks(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    island(s, [cx, cy, cz], DISTRICT, 6.5, t);
    let start = heading(s, cx, cz);
    homes(s, [cx, cy, cz], 3, 14.0, start, &[0, 1, 0], t);
    lookout(s, [cx, cy, cz], 14, t);
    let (dx, dz) = Dir::towards((s.toward[0], s.toward[2]), (cx, cz)).step();
    let deck = cy + 14;
    // Over the back of the island: a hull eleven long, and the gangway to the mast.
    let (hx, hz) = (cx + dx * 12, cz + dz * 12);
    let (lx, lz) = (5 * dz.abs() + 2 * dx.abs(), 5 * dx.abs() + 2 * dz.abs());
    s.fill(cx + dx * 4, deck, cz + dz * 4, hx, deck, hz, "chorus_planks");
    s.fill(cx + dx * 4, deck + 1, cz + dz * 4, cx + dx * 4, deck + 2, cz + dz * 4, AIR);
    s.fill(hx - lx + 1, deck - 2, hz - lz + 1, hx + lx - 1, deck - 2, hz + lz - 1, "chorus_planks");
    s.fill(hx - lx, deck - 1, hz - lz, hx + lx, deck, hz + lz, "chorus_planks");
    s.walls(hx - lx, deck + 1, hz - lz, hx + lx, deck + 1, hz + lz, "chorus_planks");
    s.fill(hx - dx * 2, deck + 1, hz - dz * 2, hx - dx * 2, deck + 2, hz - dz * 2, AIR);
    for (px, pz) in CORNERS {
        s.fill(hx + px * lx, deck + 2, hz + pz * lz, hx + px * lx, deck + 7, hz + pz * lz, FENCE);
    }
    let cloth = CANOPIES[(s.noise.hash(cx, cy, cz) % 6) as usize];
    let (long, wide) = (8.5, 5.0);
    for (x, z) in s.columns(hx - 9, hz - 9, hx + 9, hz + 9) {
        let (a, b) = if dx == 0 { (x - hx, z - hz) } else { (z - hz, x - hx) };
        let left = 1.0 - (f64::from(a) / long).powi(2) - (f64::from(b) / wide).powi(2);
        if left > 0.0 {
            let half = round(4.0 * left.sqrt());
            s.fill(x, deck + 11 - half, z, x, deck + 11 + half, z, if a % 4 == 0 { "minecraft:purple_wool" } else { cloth });
        }
    }
    s.set(hx, deck + 1, hz, t.light);
    s.errant(hx - dx, deck + 1, hz - dz, Some(0));
}

/// Three rings of seats around a stage, open towards the avenue.
pub fn theatre(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, t: &'static Theme) {
    island(s, [cx, cy, cz], DISTRICT, 6.5, t);
    let start = heading(s, cx, cz);
    for (i, r) in [9.0, 11.0, 13.0].into_iter().enumerate() {
        let aisle = |x: i32, _: i32, z: i32| {
            let angle = f64::from(z - cz).atan2(f64::from(x - cx)) - start;
            // The quarter by the avenue stays free.
            if angle.cos() > 0.7 { AIR } else { t.trim }
        };
        s.ring(cx, cy, cy + i as i32, cz, r - 1.0, r + 1.0, aisle);
    }
    s.cylinder(cx, cy, cy, cz, 3.5, t.floor);
    for a in around(4) {
        let (x, z) = polar(cx, cz, start + a + TAU / 8.0, 4.0);
        s.fill(x, cy, z, x, cy + 4, z, t.pillar);
        s.set(x, cy + 5, z, t.light);
    }
    s.errant(cx, cy + 1, cz, None);
    let (x, z) = polar(cx, cz, start, 12.0);
    s.errant(x, cy, z, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_and_the_data_place_towns_alike() {
        let set = include_str!("../../data/papillon_end/worldgen/structure_set/errant_town.json");
        let set: mod_api::serde_json::Value = mod_api::serde_json::from_str(set).unwrap();
        let of = |key: &str| set["placement"][key].as_i64().unwrap();
        assert_eq!((of("spacing"), of("separation"), of("salt")), (i64::from(SPACING), i64::from(SEPARATION), SALT));
    }

    #[test]
    fn a_town_wants_land_and_void() {
        assert_eq!(site(0, 0, |_, _| Some(60)), None, "one great island");
        assert_eq!(site(0, 0, |_, _| None), None, "nothing but void");
        assert_eq!(site(0, 0, |x, _| (x > 20).then_some(64)), Some(64), "a shore");
    }

    #[test]
    fn a_town_spans_nine_islands_all_joined_and_within_reach() {
        for seed in 0..200 {
            // Hilly land on one side only: some districts find an island, the others bring theirs.
            let land = |x: i32, _: i32| (x > 40).then_some(64 + x % 30);
            let parts = plan([8, 60, 8], seed, land);
            let districts: Vec<_> = parts.iter().filter(|p| !["town", "town_bridge"].contains(&p.layout)).collect();
            let kinds: std::collections::HashSet<_> = districts.iter().map(|p| p.layout).collect();
            assert_eq!(kinds.len(), 8, "seed {seed}");
            for (i, a) in districts.iter().enumerate() {
                assert!((a.at[1] - 60).abs() <= RISE);
                assert!([0, 2].iter().all(|&k| (a.at[k] - 8).abs() + 24 <= REACH), "seed {seed}: {:?}", a.at);
                for b in &districts[..i] {
                    assert!(dist(a.at[0] - b.at[0], a.at[2] - b.at[2]) > 2.0 * DISTRICT, "seed {seed}: districts overlap");
                }
            }
            let bridges = parts.iter().filter(|p| p.layout == "town_bridge");
            let from_centre = bridges.filter(|p| (dist(p.at[0] - 8, p.at[2] - 8) - 35.0).abs() < 1.0).count();
            assert_eq!(from_centre, 8, "seed {seed}: every district can be walked to");
        }
    }
}
