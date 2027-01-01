//! The smaller structures, each hiding one relic, the gates to the Dawn and the Dawn's ruins.
use super::sculptor::{AIR, B, DIRS, Dir, Sculptor, around, dist, polar, round};
use super::theme::{GLASS, Theme};
use std::f64::consts::TAU;

const LADDER: B = "minecraft:ladder[facing=west]";
const RUNES: B = "chiseled_builder_bricks";
const LAMP: B = "aurorite_lamp";

fn corners(r: i32) -> [(i32, i32); 4] {
    [(-r, -r), (r, -r), (-r, r), (r, r)]
}
fn door(s: &mut Sculptor, x: i32, y: i32, z: i32, face: Dir, depth: i32) {
    let (dx, dz) = face.step();
    s.fill(x + dx * depth, y, z + dz * depth, x + dx * depth, y + 2, z + dz * depth, AIR);
}

/// Crystal fields, star glacier: the star spyglass.
pub fn observatory(s: &mut Sculptor, x: i32, y: i32, z: i32, t: &'static Theme) {
    s.fill(x - 5, y - 4, z - 5, x + 5, y - 2, z + 5, t.rock);
    s.room(x - 4, y - 1, z - 4, x + 4, y + 5, z + 4, t.floor, t.wall, t.wall);
    for (dx, dz) in corners(4) {
        s.fill(x + dx, y - 1, z + dz, x + dx, y + 6, z + dz, t.pillar);
    }
    s.dome(x, y + 5, z, 4.5, 1.0, GLASS);
    s.dome(x, y + 6, z, 3.4, 0.0, AIR);
    s.line([x - 1, y + 6, z + 1], [x + 2, y + 9, z - 2], 0, "polished_veiled_obsidian");
    s.set(x + 2, y + 9, z - 2, "frozen_star");
    s.set(x - 1, y + 6, z + 1, "minecraft:lodestone");
    s.fill(x + 3, y, z, x + 3, y + 5, z, LADDER);
    door(s, x, y, z, Dir::South, 4);
    s.fill(x - 3, y, z - 3, x - 3, y, z - 2, "minecraft:bookshelf");
    s.set(x - 3, y + 1, z - 3, "minecraft:bookshelf");
    s.set(x, y, z - 2, "minecraft:lectern[facing=south]");
    s.set(x, y + 4, z, t.light);
    s.chest(x - 3, y, z + 1, Dir::East, "chests/observatory");
}

/// Chorus forest: golden chorus fruit.
pub fn greenhouse(s: &mut Sculptor, x: i32, y: i32, z: i32, t: &'static Theme) {
    s.fill(x - 7, y - 4, z - 5, x + 7, y - 2, z + 5, t.rock);
    s.fill(x - 6, y - 1, z - 4, x + 6, y - 1, z + 4, "polished_end_stone");
    s.fill(x - 5, y, z - 3, x + 5, y + 8, z + 3, AIR);
    s.walls(x - 6, y, z - 4, x + 6, y + 3, z + 4, |px: i32, _: i32, _: i32| if (px - x) % 3 == 0 { "chorus_log" } else { GLASS });
    for k in 0..=4 {
        for side in [-1, 1] {
            s.fill(
                x - 6,
                y + 4 + k,
                z + side * (4 - k),
                x + 6,
                y + 4 + k,
                z + side * (4 - k),
                if k == 4 { "chorus_planks" } else { GLASS },
            );
            if k < 4 {
                s.fill(x + side * 6, y + 4 + k, z - 3 + k, x + side * 6, y + 4 + k, z + 3 - k, GLASS);
            }
        }
    }
    for dx in -5..=5 {
        let even = dx % 2 == 0;
        s.set(x + dx, y - 1, z - 2, if even { "end_moss" } else { "amber_moss" });
        s.set(x + dx, y - 1, z + 2, "end_moss");
        s.set(x + dx, y - 1, z - 3, "chorus_planks");
        s.set(x + dx, y - 1, z + 3, "chorus_planks");
        s.set(x + dx, y, z - 2, if even { "chorus_grass" } else { "amber_bloom" });
        s.set(x + dx, y, z + 2, if dx % 3 == 0 { AIR } else { "chorus_grass" });
    }
    for dx in [-4, 0, 4] {
        s.set(x + dx, y + 7, z, "chorus_bloom");
    }
    s.fill(x + 6, y, z, x + 6, y + 1, z, AIR);
    s.set(x - 5, y, z, "minecraft:composter");
    s.set(x - 5, y, z + 1, "minecraft:water_cauldron[level=3]");
    s.chest(x - 5, y, z - 1, Dir::East, "chests/greenhouse");
}

/// Void marsh: the void amulet, in a vault under a mausoleum.
pub fn crypt(s: &mut Sculptor, x: i32, y: i32, z: i32, _: &'static Theme) {
    let slate = s.noise.mix("void_slate", "builder_bricks", 4);
    s.room(x - 3, y - 1, z - 3, x + 3, y + 5, z + 3, "polished_veiled_obsidian", slate, slate);
    s.cone(x, y + 6, z, 4.0, 4, "void_slate");
    door(s, x, y, z, Dir::South, 3);
    s.set(x - 2, y + 4, z - 2, "minecraft:soul_lantern[hanging=true]");
    let floor = y - 13;
    s.room(x - 6, floor, z - 6, x + 6, y - 8, z + 6, "void_slate", slate, slate);
    s.fill(x + 1, floor + 1, z, x + 1, y - 2, z, "builder_bricks");
    s.fill(x, floor + 1, z, x, y - 1, z, LADDER);
    for (dx, dz) in corners(3) {
        s.fill(x + dx, floor + 1, z + dz, x + dx, y - 9, z + dz, "polished_veiled_obsidian");
        s.set(x + dx, floor + 1, z + dz - dz.signum(), "minecraft:soul_lantern");
    }
    for dz in [-4, 0, 4] {
        for side in [-1, 1] {
            s.fill(x + 4 * side, floor + 1, z + dz, x + 5 * side, floor + 1, z + dz, "builder_brick_slab");
        }
    }
    for (dx, dz) in [(-2, 4), (2, -4), (3, 1)] {
        s.set(x + dx, floor, z + dz, "void_goo");
    }
    s.fill(x - 1, floor + 1, z - 5, x + 1, floor + 1, z - 5, RUNES);
    s.chest(x, floor + 2, z - 5, Dir::South, "chests/crypt");
    for (dx, dz) in [(-2, 2), (2, 2), (-2, -2)] {
        s.mob(x + dx, floor + 1, z + dz, "void_creeper");
    }
    s.mob(x + 2, floor + 2, z - 2, "builder_specter");
}

/// Obsidian desert, ember wastes: the runic hammer.
pub fn forge(s: &mut Sculptor, x: i32, y: i32, z: i32, t: &'static Theme) {
    s.fill(x - 7, y - 4, z - 6, x + 7, y - 2, z + 6, t.rock);
    s.fill(x - 6, y - 1, z - 5, x + 6, y - 1, z + 5, t.floor);
    s.fill(x - 6, y, z - 5, x + 6, y + 7, z + 5, AIR);
    let wall = s.noise.mix(t.wall, "cracked_builder_bricks", 6);
    s.fill(x - 6, y, z - 5, x + 6, y + 5, z - 5, wall);
    s.fill(x - 6, y, z - 5, x - 6, y + 5, z + 5, wall);
    for dz in [-5, 0, 5] {
        s.fill(x + 6, y, z + dz, x + 6, y + 5, z + dz, t.pillar);
    }
    s.fill(x - 6, y + 6, z - 5, x + 6, y + 6, z + 5, "builder_brick_slab");
    // The hearth: lava in an obsidian basin with a rim, under a chimney.
    s.fill(x - 4, y - 2, z - 3, x - 1, y - 1, z, "minecraft:obsidian");
    s.fill(x - 3, y - 1, z - 2, x - 2, y - 1, z - 1, "minecraft:lava");
    s.walls(x - 4, y, z - 3, x - 1, y, z, "minecraft:obsidian");
    s.fill(x - 5, y + 7, z - 4, x - 4, y + 12, z - 3, t.wall);
    s.set(x - 5, y + 13, z - 4, "minecraft:campfire");
    s.set(x + 2, y, z - 4, "minecraft:anvil[facing=east]");
    s.set(x + 4, y, z - 4, "minecraft:smithing_table");
    s.fill(x - 5, y, z + 2, x - 5, y, z + 3, "minecraft:blast_furnace[facing=east]");
    s.set(x - 5, y, z + 4, "minecraft:grindstone[face=floor]");
    s.set(x + 1, y, z + 3, "voidite_ore");
    s.set(x, y, z + 3, "veiled_obsidian");
    s.set(x, y + 4, z, t.light);
    s.chest(x - 5, y, z - 1, Dir::East, "chests/builder_forge");
    s.mob(x + 3, y, z + 2, "obsidian_beetle");
    s.mob(x + 4, y, z, "obsidian_beetle");
}

/// Star glacier: the frost bow, inside a stepped pyramid.
pub fn frost_temple(s: &mut Sculptor, x: i32, y: i32, z: i32, _: &'static Theme) {
    let ice = s.noise.mix("star_ice", "moonstone_bricks", 3);
    s.fill(x - 11, y - 5, z - 11, x + 11, y - 2, z + 11, "star_ice");
    for k in 0..=4 {
        let h = 10 - 2 * k;
        s.fill(x - h, y - 1 + 3 * k, z - h, x + h, y + 1 + 3 * k, z + h, ice);
    }
    s.fill(x - 6, y, z - 6, x + 6, y + 5, z + 6, AIR);
    s.fill(x - 6, y - 1, z - 6, x + 6, y - 1, z + 6, "moonstone_bricks");
    for (dx, dz) in corners(4) {
        s.fill(x + dx, y, z + dz, x + dx, y + 5, z + dz, "star_ice");
        s.set(x + dx, y + 3, z + dz - dz.signum(), "frozen_star");
    }
    s.fill(x - 1, y, z + 6, x + 1, y + 2, z + 11, AIR);
    s.fill(x - 1, y, z - 5, x + 1, y, z - 3, "moonstone_bricks");
    s.set(x, y + 1, z - 5, "frozen_star");
    s.chest(x, y + 1, z - 4, Dir::South, "chests/frost_temple");
    s.set(x, y + 14, z, "frozen_star");
    for (dx, dz) in [(-3, 0), (3, 0), (0, 2)] {
        s.mob(x + dx, y, z + dz, "frost_stalker");
    }
}

/// Amber grove: amber honey.
pub fn amber_hive(s: &mut Sculptor, x: i32, y: i32, z: i32, _: &'static Theme) {
    let n = s.noise;
    s.fill(x - 8, y - 4, z - 8, x + 8, y - 2, z + 8, "amber_stone");
    s.cylinder(x, y - 1, y - 1, z, 9.0, n.mix("amber_moss", "amber_stone", 5));
    s.dome(x, y - 1, z, 7.5, 1.3, |px: i32, py: i32, pz: i32| match n.hash(px, py, pz) {
        h if h % 4 == 0 => "amber_planks",
        h if h % 7 == 0 => "minecraft:honeycomb_block",
        _ => "amber_block",
    });
    s.dome(x, y - 1, z, 6.2, 0.0, AIR);
    s.cylinder(x, y - 1, y - 1, z, 6.2, "amber_planks");
    s.cylinder(x, y + 6, y + 7, z, 2.0, "minecraft:honey_block");
    s.fill(x, y, z + 6, x, y + 2, z + 8, AIR);
    for (dx, dz) in [(-4, -2), (4, -2), (-2, 3), (3, 3)] {
        s.set(x + dx, y, z + dz, "minecraft:beehive[facing=south]");
    }
    s.set(x, y + 5, z, "amber_block");
    s.chest(x, y, z - 4, Dir::South, "chests/amber_hive");
    s.mob(x + 1, y, z + 1, "amber_golem");
    for _ in 0..12 {
        let (dx, dz) = (s.rng.below(19) - 9, s.rng.below(19) - 9);
        if (8.0..9.0).contains(&dist(dx, dz)) {
            s.decorate(x + dx, y, z + dz, "amber_bloom");
        }
    }
}

/// Ember wastes: the ember heart.
pub fn ember_altar(s: &mut Sculptor, x: i32, y: i32, z: i32, _: &'static Theme) {
    let floor = s.noise.mix("ember_bricks", "ember_stone", 4);
    s.fill(x - 9, y - 4, z - 9, x + 9, y - 2, z + 9, "ember_stone");
    s.cylinder(x, y - 1, y - 1, z, 8.5, floor);
    s.ring(x, y - 1, y - 1, z, 3.5, 4.5, "smoldering_stone");
    s.cylinder(x, y, y + 8, z, 8.5, AIR);
    for a in around(8) {
        let (px, pz) = polar(x, z, a, 7.0);
        let height = 2 + s.rng.below(5);
        s.fill(px, y, pz, px, y + height, pz, "ember_bricks");
        s.set(px, y + height + 1, pz, "smoldering_stone");
    }
    s.fill(x - 1, y, z - 1, x + 1, y, z + 1, "ember_bricks");
    s.set(x, y + 1, z, "smoldering_stone");
    s.set(x, y + 2, z, "minecraft:soul_campfire");
    s.chest(x, y + 1, z + 1, Dir::South, "chests/ember_altar");
    s.mob(x + 4, y + 1, z, "cinder_wraith");
    s.mob(x - 4, y + 1, z, "cinder_wraith");
}

/// Anywhere: the ray feather, in a ship half buried by its stern.
pub fn shipwreck(s: &mut Sculptor, x: i32, y: i32, z: i32, _: &'static Theme) {
    let (keel, n) = (y - 3, s.noise);
    let hull = n.mix("minecraft:purpur_block", "cracked_purpur_block", 6);
    for dx in -10..=10i32 {
        let w = 3.8 * (1.0 - (f64::from(dx) / 10.5).powi(2)).sqrt();
        let by = keel + round(f64::from(dx + 10) * 0.3);
        for dz in -4..=4i32 {
            let (px, pz, a) = (x + dx, z + dz, f64::from(dz.abs()));
            if n.chance(px, 0, pz, 9) {
                continue;
            }
            if a <= w - 2.0 {
                s.set(px, by, pz, hull);
            }
            for (layer, inset) in [(1, 1.0), (2, 0.3)] {
                if a <= w - inset {
                    let wall = a > w - inset - 1.0 || dx.abs() >= 8;
                    s.set(px, by + layer, pz, if wall { hull(px, by + layer, pz) } else { AIR });
                }
            }
            if a <= w - 0.3 && !n.chance(px, 1, pz, 4) {
                s.set(px, by + 3, pz, "minecraft:purpur_slab");
            }
        }
    }
    s.fill(x - 1, y, z + 2, x - 1, y, z + 9, "minecraft:purpur_pillar[axis=z]");
    s.fill(x - 2, y, z + 6, x - 2, y, z + 7, "minecraft:magenta_stained_glass");
    let hold = keel + 4;
    s.set(x, hold - 1, z, hull);
    s.chest(x, hold, z, Dir::South, "chests/shipwreck");
    s.set(x + 1, hold + 1, z, "purpur_lantern");
    s.mob(x + 4, y + 3, z, "builder_specter");
    s.mob(x - 3, y + 4, z + 2, "void_ray");
}

pub fn watchtower(s: &mut Sculptor, x: i32, y: i32, z: i32, t: &'static Theme) {
    let wall = s.noise.mix(t.wall, t.trim, 5);
    s.cylinder(x, y - 4, y - 2, z, 3.5, t.rock);
    s.tower(x, y - 1, y + 12, z, 3.5, wall, t.floor);
    s.cylinder(x, y + 13, y + 13, z, 4.5, t.floor);
    s.ring(x, y + 14, y + 14, z, 3.5, 4.5, |px: i32, _: i32, pz: i32| if (px + pz) & 1 == 0 { t.trim } else { AIR });
    s.fill(x + 2, y, z, x + 2, y + 13, z, LADDER);
    for (dx, dz) in DIRS.map(Dir::step) {
        s.set(x + dx * 3, y + 7, z + dz * 3, GLASS);
    }
    door(s, x, y, z, Dir::North, 3);
    // On the platform's rim; the original hung them in the air one block outside it.
    s.set(x - 3, y + 14, z - 2, t.light);
    s.set(x + 3, y + 14, z + 2, t.light);
    s.chest(x - 2, y + 14, z, Dir::East, "chests/watchtower");
}

/// The way to the Dawn.
pub fn dawn_gate(s: &mut Sculptor, x: i32, y: i32, z: i32, t: &'static Theme) {
    let paving = s.noise.mix(t.floor, "aurorite_bricks", 5);
    s.cylinder(x, y - 4, y - 2, z, 6.5, t.rock);
    s.cylinder(x, y - 1, y - 1, z, 6.5, paving);
    s.ring(x, y - 1, y - 1, z, 5.5, 6.5, RUNES);
    s.cylinder(x, y, y + 9, z, 6.5, AIR);
    for a in around(6) {
        let (px, pz) = polar(x, z, TAU / 12.0 + a, 6.0);
        let height = 1 + s.rng.below(5);
        s.fill(px, y, pz, px, y + height, pz, "aurorite_bricks");
        if height >= 4 {
            s.set(px, y + height + 1, pz, LAMP);
        }
    }
    gate_arch(s, x, y, z, t.trim);
}
/// Three wide and four high, in the plane x = `x`.
pub fn gate_arch(s: &mut Sculptor, x: i32, y: i32, z: i32, frame: B) {
    s.fill(x, y - 1, z - 2, x, y - 1, z + 2, RUNES);
    s.fill(x, y, z - 2, x, y + 4, z + 2, frame);
    s.fill(x, y, z - 1, x, y + 3, z + 1, "dawn_portal");
    s.set(x, y + 5, z, RUNES);
    s.set(x, y + 5, z - 2, LAMP);
    s.set(x, y + 5, z + 2, LAMP);
}

pub fn dawn_palace(s: &mut Sculptor, x: i32, y: i32, z: i32, _: &'static Theme) {
    let (half, n) = (27, s.noise);
    let ruined = move |px: i32, py: i32, pz: i32| match n.hash(px, py, pz) {
        h if h % 14 == 0 => AIR,
        h if h % 5 == 0 => "sunstone",
        _ => "dawnstone_bricks",
    };
    s.fill(x - half, y - 5, z - half, x + half, y - 2, z + half, "dawnstone");
    s.fill(x - half, y - 1, z - half, x + half, y - 1, z + half, |px: i32, _: i32, pz: i32| {
        let (ax, az) = ((px - x).abs(), (pz - z).abs());
        if (ax + az) % 6 == 0 {
            "sunstone"
        } else if ax <= 2 || az <= 2 {
            "dawnstone_bricks"
        } else {
            "dawn_grass"
        }
    });
    s.fill(x - half, y, z - half, x + half, y + 20, z + half, AIR);
    s.walls(x - half, y, z - half, x + half, y + 6, z + half, ruined);
    s.walls(
        x - half,
        y + 7,
        z - half,
        x + half,
        y + 7,
        z + half,
        |px: i32, py: i32, pz: i32| {
            if (px - x + pz - z) % 2 == 0 { ruined(px, py, pz) } else { AIR }
        },
    );
    for side in [-half, half] {
        s.fill(x - 2, y, z + side, x + 2, y + 4, z + side, AIR);
    }
    for (dx, dz) in corners(half) {
        let (tx, tz) = (x + dx, z + dz);
        s.tower(tx, y - 1, y + 14, tz, 4.5, ruined, "dawnstone_bricks");
        s.cone(tx, y + 15, tz, 5.0, 9, "sunstone");
        s.set(tx, y + 24, tz, "solarite_block");
    }
    for (dx, dz) in corners(14) {
        s.cylinder(x + dx, y - 1, y - 1, z + dz, 4.0, "minecraft:water");
        s.ring(x + dx, y - 1, y - 1, z + dz, 4.0, 5.0, "dawnstone_bricks");
    }
    for (dx, dz) in [(-20, 0), (20, 0), (-8, -20), (8, 20), (-8, 20), (8, -20)] {
        s.dome(x + dx, y + 4, z + dz, 3.2, 0.0, "opal_leaves[persistent=true]");
        s.fill(x + dx, y, z + dz, x + dx, y + 5, z + dz, "opal_log");
    }
    // The keep, under a golden dome, with the throne and its treasure.
    s.room(x - 8, y - 1, z - 8, x + 8, y + 10, z + 8, "opal_planks", ruined, "dawnstone_bricks");
    s.dome(x, y + 10, z, 8.5, 1.2, "sunstone");
    s.dome(x, y + 10, z, 7.3, 0.0, AIR);
    s.set(x, y + 19, z, "solarite_block");
    for (dx, dz) in corners(5) {
        s.fill(x + dx, y, z + dz, x + dx, y + 9, z + dz, "opal_log");
        s.set(x + dx, y + 6, z + dz - dz.signum(), "solarite_block");
    }
    s.fill(x - 1, y, z + 8, x + 1, y + 3, z + 8, AIR);
    s.fill(x - 2, y, z - 7, x + 2, y, z - 5, "dawnstone_bricks");
    s.set(x, y + 1, z - 6, "dawnstone_brick_stairs[facing=north]");
    s.set(x, y + 1, z - 7, "sunstone");
    s.set(x, y + 2, z - 7, "solarite_block");
    s.chest(x - 2, y + 1, z - 6, Dir::South, "chests/dawn_palace");
    s.chest(x + 2, y + 1, z - 6, Dir::South, "chests/dawn_palace");
    s.mob(x - 2, y, z + 10, "builder_sentinel");
    s.mob(x + 2, y, z + 10, "builder_sentinel");
    s.mob(x, y + 3, z, "builder_specter");
    s.mob(x + 3, y + 3, z - 3, "builder_specter");
    if s.rng.below(2) == 0 {
        s.mob(x - 10, y, z - 8, "aurochs");
    }
}

pub fn dawn_ruins(s: &mut Sculptor, x: i32, y: i32, z: i32, _: &'static Theme) {
    let n = s.noise;
    s.cylinder(x, y - 1, y - 1, z, 7.5, |px: i32, py: i32, pz: i32| {
        if n.chance(px, py, pz, 3) {
            "dawn_grass"
        } else if (px + pz) % 3 == 0 {
            "sunstone"
        } else {
            "dawnstone_bricks"
        }
    });
    for a in around(7) {
        let (px, pz) = polar(x, z, a, 6.0);
        let height = 1 + s.rng.below(6);
        s.fill(px, y, pz, px, y + height, pz, "opal_log");
        s.set(px, y + height + 1, pz, if height > 3 { "sunstone" } else { "dawnstone_brick_slab" });
    }
    s.fill(x - 3, y, z - 2, x + 3, y + 2, z - 2, n.mix("dawnstone_bricks", AIR, 3));
    s.set(x, y, z + 1, "solarite_block");
    s.chest(x, y, z, Dir::North, "chests/dawn_ruins");
    let guard = if s.rng.below(3) == 0 { "builder_sentinel" } else { "dawn_sprite" };
    s.mob(x + 2, y, z + 3, guard);
}

/// Obsidian desert: broken walls half swallowed by the sand.
pub fn ruin(s: &mut Sculptor, x: i32, y: i32, z: i32, _: &'static Theme) {
    let n = s.noise;
    s.fill(x - 3, y - 4, z - 3, x + 3, y - 2, z + 3, "veiled_obsidian");
    s.fill(x - 3, y - 1, z - 3, x + 3, y - 1, z + 3, |px: i32, py: i32, pz: i32| match n.hash(px, py, pz) % 4 {
        0 => "builder_bricks",
        1 => "polished_veiled_obsidian",
        _ => "cracked_builder_bricks",
    });
    s.fill(x - 3, y, z - 3, x + 3, y + 5, z + 3, AIR);
    let brick = n.mix("builder_bricks", "cracked_builder_bricks", 3);
    s.walls(x - 3, y, z - 3, x + 3, y + 2, z + 3, |px: i32, py: i32, pz: i32| {
        let doorway = px == x || pz == z;
        if !doorway && py - y < n.hash(px, 0, pz) % 4 { brick(px, py, pz) } else { AIR }
    });
    for side in [-2, 2] {
        let top = 3 + s.rng.below(2);
        s.fill(x + side, y, z, x + side, y + top - 1, z, "polished_violet_basalt");
        s.set(x + side, y + top, z, RUNES);
        if s.rng.below(2) == 0 {
            s.set(x + side, y + top + 1, z, LAMP);
        }
    }
    s.chest(x, y, z - 1, Dir::South, "chests/builder_ruin");
    for _ in 0..6 {
        let (dx, dz) = (s.rng.below(7) - 3, s.rng.below(7) - 3);
        s.decorate(x + dx, y, z + dz, "end_sand");
    }
}
