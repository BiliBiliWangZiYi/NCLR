//! `Presets.java`: the ready-made looks.

use crate::config::{AudioSettings, Config};

pub struct Preset {
    pub name: &'static str,
    pub description: &'static str,
    pub apply: fn(&mut Config),
}

macro_rules! preset {
    ($name:literal, $description:literal, $c:ident => $body:block) => {
        Preset {
            name: concat!("simpleblood.preset.", $name),
            description: concat!("simpleblood.preset.", $description),
            apply: |$c| {
                defaults($c);
                $body
            },
        }
    };
}

pub const ALL: [Preset; 7] = [
    preset!("vanilla", "the_defaults_restrained_blood_that", c => {
        amounts(c, 100, 1500);
        drops(c, 210, 100, 100, 100);
        bursts(c, [100; 6]);
        bleeding(c, 50, 100, 100, 15);
        puddles(c, 16, "block", [100, 92, 60, 2048, 48], [true; 4], 6);
        hits(c, 65, true, true);
        water(c, true, 100, 100, 100);
        sound(c, 100, 100, true, true);
    }),
    preset!("subtle", "a_hint_of_blood_small", c => {
        amounts(c, 55, 800);
        drops(c, 160, 80, 110, 100);
        bursts(c, [80, 80, 80, 150, 80, 90]);
        bleeding(c, 35, 60, 70, 8);
        puddles(c, 16, "block", [65, 78, 25, 768, 40], [true; 4], 3);
        hits(c, 50, true, false);
        water(c, true, 80, 80, 70);
        sound(c, 70, 100, true, false);
        throwing(c, 85, 75);
        ragdolls(c, [5, 60, 60, 40, 75, 75, 20, 60]);
        armor(c, 35, true);
        pieces(c, 70);
        giblets(c, 70, true);
        mob_blood(c, 70, 30);
    }),
    preset!("realistic", "heavy_drops_mostly_out_of", c => {
        amounts(c, 90, 1500);
        drops(c, 180, 100, 130, 90);
        bursts(c, [90, 110, 80, 120, 100, 80]);
        bleeding(c, 45, 90, 90, 40);
        puddles(c, 16, "block", [110, 94, 300, 2048, 48], [true; 4], 8);
        hits(c, 85, true, true);
        water(c, true, 110, 140, 90);
        sound(c, 90, 95, true, true);
        throwing(c, 100, 75);
        ragdolls(c, [15, 100, 90, 90, 125, 100, 45, 100]);
        armor(c, 50, true);
        pieces(c, 100);
        giblets(c, 100, true);
        mob_blood(c, 100, 60);
    }),
    preset!("cinematic", "big_floaty_sprays_puddles_that", c => {
        amounts(c, 130, 2500);
        drops(c, 230, 120, 90, 110);
        bursts(c, [120, 130, 110, 80, 140, 120]);
        bleeding(c, 60, 120, 120, 25);
        puddles(c, 16, "block", [140, 96, 150, 2500, 64], [true; 4], 9);
        hits(c, 80, true, true);
        water(c, true, 130, 130, 120);
        sound(c, 110, 95, true, true);
        throwing(c, 120, 130);
        ragdolls(c, [12, 120, 130, 140, 125, 125, 50, 110]);
        armor(c, 60, true);
        pieces(c, 120);
        giblets(c, 120, true);
        mob_blood(c, 120, 60);
    }),
    preset!("retro", "chunky_double_size_pixels_with", c => {
        amounts(c, 120, 1500);
        drops(c, 260, 90, 120, 80);
        bursts(c, [130, 70, 120, 100, 150, 130]);
        bleeding(c, 50, 100, 100, 12);
        puddles(c, 8, "pattern", [120, 100, 90, 2048, 48], [true; 4], 6);
        hits(c, 65, true, true);
        water(c, true, 100, 100, 100);
        sound(c, 100, 110, true, true);
        throwing(c, 110, 110);
        ragdolls(c, [8, 100, 110, 110, 100, 100, 35, 100]);
        armor(c, 50, true);
        pieces(c, 120);
        giblets(c, 100, true);
        mob_blood(c, 100, 45);
    }),
    preset!("gore", "way_too_much_blood_puddles", c => {
        amounts(c, 220, 4000);
        drops(c, 240, 130, 100, 100);
        bursts(c, [200, 120, 140, 50, 220, 150]);
        bleeding(c, 75, 180, 170, 45);
        puddles(c, 16, "block", [220, 100, 400, 3000, 80], [false, true, true, true], 12);
        hits(c, 70, true, true);
        water(c, true, 160, 150, 140);
        sound(c, 130, 90, true, true);
        c.gore.giblets = true;
        c.mob_coat.enabled = true;
        throwing(c, 130, 120);
        ragdolls(c, [30, 160, 170, 200, 200, 150, 80, 150]);
        armor(c, 70, true);
        pieces(c, 150);
        giblets(c, 150, true);
        mob_blood(c, 150, 90);
    }),
    preset!("performance", "fewer_drops_fewer_painted_faces", c => {
        amounts(c, 80, 500);
        drops(c, 200, 70, 110, 100);
        bursts(c, [80, 70, 100, 200, 80, 100]);
        bleeding(c, 40, 60, 80, 8);
        puddles(c, 16, "block", [90, 90, 30, 512, 32], [true, false, false, false], 4);
        hits(c, 65, false, false);
        water(c, false, 100, 70, 100);
        sound(c, 100, 100, false, false);
        throwing(c, 90, 90);
        ragdolls(c, [5, 60, 60, 70, 75, 100, 20, 50]);
        armor(c, 50, false);
        pieces(c, 60);
        giblets(c, 70, false);
        mob_blood(c, 80, 30);
    }),
];

fn amounts(c: &mut Config, blood: i32, budget: i32) {
    c.general.blood_amount = blood;
    c.general.particle_budget = budget;
}

fn drops(c: &mut Config, size: i32, lifetime: i32, gravity: i32, drag: i32) {
    let p = &mut c.particles;
    (p.particle_size, p.particle_lifetime, p.particle_gravity, p.particle_drag) = (size, lifetime, gravity, drag);
}

/// Hit amount, duration, spread and cooldown; death amount and spread.
fn bursts(c: &mut Config, v: [i32; 6]) {
    let hit = &mut c.hit_burst;
    [hit.burst_intensity, hit.burst_duration, hit.burst_spread, hit.damage_cooldown] = [v[0], v[1], v[2], v[3]];
    [c.death_burst.death_intensity, c.death_burst.death_spread] = [v[4], v[5]];
}

fn bleeding(c: &mut Config, threshold: i32, frequency: i32, intensity: i32, seconds: i32) {
    let l = &mut c.low_health;
    (l.threshold, l.drip_frequency, l.drip_intensity, l.drip_duration_seconds) = (threshold, frequency, intensity, seconds);
}

/// Amount, opacity, lifetime, most tiles, render distance; rain washes, walls and ceilings,
/// detailed shapes, footprints.
fn puddles(c: &mut Config, resolution: i32, highlights: &str, v: [i32; 5], on: [bool; 4], steps: i32) {
    let s = &mut c.surfaces;
    s.resolution = resolution;
    s.highlight_mode = Some(highlights.into());
    [s.amount, s.opacity, s.lifetime_seconds, s.max_tiles, s.render_distance] = v;
    [s.rain_washes, s.walls_and_ceilings, s.detailed_shapes, s.footprints] = on;
    s.footprint_steps = steps;
}

fn hits(c: &mut Config, share: i32, flavour: bool, exit: bool) {
    let d = &mut c.directional;
    (d.share, d.weapon_flavour, d.entry_spatter) = (share, flavour, exit);
}

fn throwing(c: &mut Config, speed: i32, up: i32) {
    (c.particles.throw_speed, c.particles.throw_up) = (speed, up);
}

/// Bleeding seconds, drips, splashes, spurts, supply, stain size, whole bodies' stains, smears.
fn ragdolls(c: &mut Config, v: [i32; 8]) {
    let p = &mut c.physics_mod;
    [p.bleed_seconds, p.drips, p.splashes, p.spurts] = [v[0], v[1], v[2], v[3]];
    [p.blood_supply, p.stain_size, p.whole_ragdoll_stains, p.smear_amount] = [v[4], v[5], v[6], v[7]];
}

fn armor(c: &mut Config, bleed: i32, shards: bool) {
    (c.combat.armor_bleed, c.combat.armor_shards) = (bleed, shards);
}

fn pieces(c: &mut Config, amount: i32) {
    let k = &mut c.kinds;
    [k.bone_amount, k.metal_amount, k.wood_amount, k.ember_amount, k.spark_amount, k.wind_amount] = [amount; 6];
}

fn giblets(c: &mut Config, amount: i32, trails: bool) {
    (c.gore.giblet_amount, c.gore.giblet_trails) = (amount, trails);
}

fn mob_blood(c: &mut Config, amount: i32, seconds: i32) {
    (c.mob_coat.amount, c.mob_coat.lifetime_seconds) = (amount, seconds);
}

fn water(c: &mut Config, clouds: bool, size: i32, lifetime: i32, opacity: i32) {
    let u = &mut c.underwater;
    (u.transform_to_fog, u.fog_size, u.fog_lifetime, u.fog_opacity) = (clouds, size, lifetime, opacity);
}

fn sound(c: &mut Config, volume: i32, pitch: i32, landing: bool, footsteps: bool) {
    let d = AudioSettings::default();
    let a = &mut c.audio;
    let on = |on: bool, volume: i32| if on { volume } else { 0 };
    (a.sound_volume, a.sound_pitch) = (volume, pitch);
    a.landing_volume = on(landing, d.landing_volume);
    a.piece_volume = on(landing, d.piece_volume);
    a.ledge_drip_volume = on(landing, d.ledge_drip_volume);
    a.water_volume = on(landing, d.water_volume);
    a.footstep_volume = on(footsteps, d.footstep_volume);
    (a.landing_sounds, a.footstep_sounds) = (true, true);
}

/// Everything a look sets, back to its default; what is on or off stays as it was chosen.
fn defaults(c: &mut Config) {
    let from = c.clone();
    let mut d = Config::defaults();
    d.particles.hit_burst = from.particles.hit_burst;
    d.particles.death_burst = from.particles.death_burst;
    d.particles.low_health_drip = from.particles.low_health_drip;
    d.surfaces.enabled = from.surfaces.enabled;
    d.surfaces.skip_swaying_blocks = from.surfaces.skip_swaying_blocks;
    d.surfaces.view_bob_steps = from.surfaces.view_bob_steps;
    d.audio.sound_enabled = from.audio.sound_enabled;
    d.audio.muted = from.audio.muted;
    d.underwater.shader_cloud_opacity = from.underwater.shader_cloud_opacity;
    d.gore.giblets = from.gore.giblets;
    d.mob_coat.enabled = from.mob_coat.enabled;
    let share = (d.directional.share, d.directional.weapon_flavour, d.directional.entry_spatter);
    d.directional = from.directional;
    (d.directional.share, d.directional.weapon_flavour, d.directional.entry_spatter) = share;
    c.general.blood_amount = d.general.blood_amount;
    c.general.particle_budget = d.general.particle_budget;
    c.particles = d.particles;
    c.surfaces = d.surfaces;
    c.hit_burst = d.hit_burst;
    c.death_burst = d.death_burst;
    c.low_health = d.low_health;
    c.audio = d.audio;
    c.underwater = d.underwater;
    c.kinds = d.kinds;
    c.physics_mod = d.physics_mod;
    c.gore = d.gore;
    c.mob_coat = d.mob_coat;
    c.directional = d.directional;
    c.combat = d.combat;
}
