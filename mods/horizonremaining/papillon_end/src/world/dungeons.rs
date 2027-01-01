//! The bosses' arenas, where their fights are tuned; `lairs` builds the giant dungeons around them.
use super::sculptor::{AIR, B, Dir, Sculptor, Spawn, around, dist, polar, round};
use super::theme::Theme;

pub const DARK: B = "polished_veiled_obsidian";
pub const RUNES: B = "chiseled_builder_bricks";
pub const LAMP: B = "aurorite_lamp";

/// A walled pit through the marsh, a spiral stair and a broken ring over the void: the Void Worm.
pub fn chasm(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, _: &'static Theme) {
    let (arena, bottom, n) = (cy - 30, cy - 46, s.noise);
    s.cylinder(cx, bottom, cy + 3, cz, 11.5, AIR);
    s.ring(cx, bottom, cy, cz, 11.5, 13.5, n.mix("builder_bricks", "cracked_builder_bricks", 5));
    s.ring(cx, cy + 1, cy + 1, cz, 11.5, 13.5, |x: i32, _: i32, z: i32| if (x - cx + z - cz) % 4 == 0 { RUNES } else { DARK });
    s.ring(cx, arena, arena, cz, 10.5, 11.5, DARK);
    s.ring(cx, arena, arena, cz, 4.5, 10.5, |x: i32, y: i32, z: i32| match n.hash(x, y, z) {
        h if h % 11 == 0 => AIR,
        h if h % 3 == 0 => "void_goo",
        _ => "void_soil",
    });
    // Three turns from the rim down to the arena.
    for step in 0..=270 {
        let angle = f64::from(step * 4).to_radians();
        let y = cy - round(f64::from(step) / 270.0 * f64::from(cy - arena));
        for r in [9.6, 10.2, 10.8, 11.4] {
            let (x, z) = polar(cx, cz, angle, r);
            s.set(x, y, z, DARK);
        }
    }
    for a in around(8) {
        let (x, z) = polar(cx, cz, a, 12.0);
        for down in [6, 16, 26] {
            s.set(x, cy - down, z, LAMP);
        }
    }
    s.chest(cx + 9, arena + 1, cz, Dir::West, "chests/void_chasm");
    s.chest(cx - 9, arena + 1, cz, Dir::East, "chests/void_chasm");
    s.mob(cx, arena - 8, cz, "void_worm");
}

/// A buried throne hall under a long stair: the Shulker Queen and her four crystals.
pub fn citadel(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, _: &'static Theme) {
    let (floor, n) = (cy - 16, s.noise);
    let top = floor + 11;
    let bricks = n.mix("builder_bricks", "cracked_builder_bricks", 5);
    s.cylinder(cx, floor - 1, top, cz, 13.5, |x: i32, y: i32, z: i32| {
        let d = dist(x - cx, z - cz);
        if y == floor - 1 {
            if (x - cx + z - cz) & 3 == 0 { RUNES } else { DARK }
        } else if y >= (floor + 8 + ((13.5 - d) / 2.5) as i32).min(top) || d > 12.5 {
            bricks(x, y, z)
        } else {
            AIR
        }
    });
    for a in around(6) {
        let (x, z) = polar(cx, cz, a, 7.0);
        s.set(x, floor + 9, z, "purpur_lantern");
    }
    s.fill(cx - 2, floor, cz - 2, cx + 2, floor, cz + 2, "minecraft:purpur_block");
    s.walls(cx - 2, floor, cz - 2, cx + 2, floor, cz + 2, "chiseled_purpur");
    for (dx, dz) in [(7, 7), (-7, 7), (7, -7), (-7, -7)] {
        s.fill(cx + dx, floor, cz + dz, cx + dx, floor + 4, cz + dz, "veiled_obsidian");
        s.spawn(cx + dx, floor + 5, cz + dz, Spawn::Crystal([cx, floor + 3, cz]));
    }
    // The entrance stair climbs east up to the desert.
    for i in 0..=21 {
        let (x, step) = (cx + 12 + i, floor + (i - 4).max(0));
        s.fill(x, step - 1, cz - 2, x, step + 4, cz + 2, "builder_bricks");
        s.fill(x, step, cz - 1, x, step + 3, cz + 1, AIR);
        if (4..21).contains(&i) {
            s.fill(x, step, cz - 1, x, step, cz + 1, "builder_brick_stairs[facing=east]");
        }
    }
    let (ex, sill) = (cx + 34, floor + 17);
    for dz in [-2, 2] {
        s.fill(ex, sill, cz + dz, ex, sill + 5, cz + dz, "violet_basalt");
    }
    s.fill(ex, sill, cz - 1, ex, sill + 5, cz + 1, AIR);
    s.fill(ex, sill + 6, cz - 2, ex, sill + 6, cz + 2, RUNES);
    s.chest(cx - 10, floor, cz + 3, Dir::East, "chests/sunken_citadel");
    s.chest(cx - 10, floor, cz - 3, Dir::East, "chests/sunken_citadel");
    s.mob(cx, floor + 1, cz, "shulker_queen");
}

/// A crystal platform in the sky: the altar that calls the Void Guardian.
pub fn sanctuary(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, _: &'static Theme) {
    let plat = cy + 30;
    s.cylinder(cx, plat, plat, cz, 14.5, |x: i32, _: i32, z: i32| match dist(x - cx, z - cz) {
        d if d > 13.5 => "aurorite_bricks",
        d if d > 5.5 && d <= 6.5 => "chiseled_purpur",
        _ => "polished_end_stone",
    });
    for a in around(8) {
        let (x, z) = polar(cx, cz, a, 12.0);
        s.fill(x, plat + 1, z, x, plat + 6, z, "aurorite_bricks");
        s.set(x, plat + 7, z, LAMP);
    }
    s.fill(cx - 2, plat + 1, cz - 2, cx + 2, plat + 1, cz + 2, DARK);
    s.walls(cx - 2, plat + 1, cz - 2, cx + 2, plat + 1, cz + 2, RUNES);
    s.set(cx, plat + 2, cz, "builder_altar");
    for (dx, dz) in [(2, 2), (-2, 2), (2, -2), (-2, -2)] {
        s.set(cx + dx, plat + 2, cz + dz, "aurorite_cluster");
    }
    s.chest(cx + 5, plat + 1, cz, Dir::West, "chests/sanctuary");
    s.chest(cx - 5, plat + 1, cz, Dir::East, "chests/sanctuary");
}

pub fn aurora_nest(s: &mut Sculptor, x: i32, y: i32, z: i32, _: &'static Theme) {
    nest(s, x, y, z, ["frosted_end_stone", "aurorite_block", "frosted_end_stone"], "aurora_dragon");
}
pub fn void_nest(s: &mut Sculptor, x: i32, y: i32, z: i32, _: &'static Theme) {
    nest(s, x, y, z, ["void_soil", "veiled_obsidian", DARK], "void_dragon");
}
pub fn obsidian_nest(s: &mut Sculptor, x: i32, y: i32, z: i32, _: &'static Theme) {
    nest(s, x, y, z, ["end_sand", "violet_basalt", "veiled_obsidian"], "obsidian_dragon");
}
/// A bowl ringed by leaning claws, a bed of branches and old bones.
fn nest(s: &mut Sculptor, cx: i32, cy: i32, cz: i32, [floor, spike, alt]: [B; 3], dragon: &'static str) {
    let n = s.noise;
    s.cylinder(cx, cy - 5, cy + 15, cz, 12.5, |x: i32, y: i32, z: i32| {
        let d = dist(x - cx, z - cz) / 12.5;
        match y - (cy - 1 - round(3.0 * (1.0 - d * d))) {
            0 => floor,
            up if up > 0 => AIR,
            _ => "minecraft:end_stone",
        }
    });
    for a in around(9) {
        let angle = a + s.rng.unit() * 0.3;
        let (bx, bz) = polar(cx, cz, angle, 12.5);
        let height = 6 + s.rng.below(7);
        for y in -1..height {
            let r = 1.8 * (1.0 - f64::from(y.max(0)) / f64::from(height));
            let (x, z) = polar(bx, bz, angle, f64::from(y) * 0.3);
            s.cylinder(x, cy + y, cy + y, z, (r * r + 0.3).sqrt(), n.mix(spike, alt, 3));
        }
    }
    let bed = cy - 3;
    for (i, a) in around(28).enumerate() {
        let (x, z) = polar(cx, cz, a, 4.0);
        let log = if a.cos().abs() > a.sin().abs() { "chorus_log[axis=z]" } else { "chorus_log[axis=x]" };
        s.fill(x, bed, z, x, bed + i32::from(i % 3 == 0), z, log);
    }
    for i in 0..8 {
        let (dx, dz) = (s.rng.below(19) - 9, s.rng.below(19) - 9);
        // On the bowl's floor under that spot, not hanging at the rim's height.
        let d = dist(dx, dz) / 12.5;
        let y = cy - round(3.0 * (1.0 - d * d));
        if d < 1.0 && dist(dx, dz) > 5.0 {
            s.set(cx + dx, y, cz + dz, if i % 2 == 0 { "minecraft:bone_block[axis=x]" } else { "minecraft:bone_block[axis=z]" });
        }
    }
    s.chest(cx, bed, cz, Dir::South, "chests/dragon_nest");
    s.mob(cx, cy + 12, cz, dragon);
}
