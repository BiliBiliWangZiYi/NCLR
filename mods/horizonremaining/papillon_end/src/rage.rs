//! The second half of the Ender Dragon's fight: at half its health it calls void rays, rains its breath
//! on everyone and roars. When it dies it leaves scales and a template on the portal's pillar.
use crate::util::*;
use mod_api::{EntityRef, LevelRef, LivingRef, PlayerRef, ServerHost, Text};
use std::f64::consts::TAU;

const ENRAGED: &str = "papillon_end.enraged";
const LOOTED: &str = "papillon_end.looted";
/// The middle of the End: vanilla's fight has no other place.
const CENTRE: V3 = [0.5, 64.0, 0.5];

pub struct Rage {
    meteors: i32,
    roar: i32,
    named: bool,
}
impl Default for Rage {
    fn default() -> Self {
        Self { meteors: 120, roar: 240, named: false }
    }
}
impl Rage {
    pub fn tick(&mut self, host: &mut dyn ServerHost, level: LevelRef, dragon: LivingRef) {
        let me = dragon.entity();
        // One summoned elsewhere has no fight.
        if level.dimension_id() != "minecraft:the_end" {
            return;
        }
        let (Some(at), Some(health), Some(full)) = (me.position(host), dragon.health(host), dragon.max_health(host)) else { return };
        if health <= 0.0 || dragon.alive(host) != Some(true) {
            if me.add_tag(host, LOOTED) {
                leave_loot(host, level);
            }
            return;
        }
        let enraged = health <= full * 0.5;
        if self.named != enraged {
            // The fight's bar shows the dragon's own name; the bar itself is the game's.
            self.named = enraged;
            let name = if enraged {
                colored("boss.papillon_end.enraged_dragon", "dark_red", true)
            } else {
                Text::translate("entity.minecraft.ender_dragon", vec![])
            };
            let _ = me.set_custom_name(host, Some(name));
        }
        if !enraged {
            return;
        }
        let players = prey_near(host, level, CENTRE, 160.0);
        if me.add_tag(host, ENRAGED) {
            begin(host, level, at, &players);
        }
        self.meteors -= 1;
        if self.meteors <= 0 {
            self.meteors = between(host, level, 180, 299);
            for &player in &players {
                meteors(host, level, me, player);
            }
        }
        self.roar -= 1;
        if self.roar <= 0 {
            let near: Vec<_> =
                players.into_iter().filter(|p| p.entity().distance_to_sqr(host, at).is_some_and(|d| d < 48.0 * 48.0)).collect();
            // Nobody to hear it: it waits rather than waste it.
            self.roar = if near.is_empty() { 40 } else { between(host, level, 320, 519) };
            if !near.is_empty() {
                roar(host, level, at, &near);
            }
        }
    }
}

fn begin(host: &mut dyn ServerHost, level: LevelRef, at: V3, players: &[PlayerRef]) {
    for player in players {
        player.title_times(host, 10, 60, 20);
        let _ = player.subtitle(host, message("dragon_rage_hint", "light_purple"));
        let _ = player.title(host, colored("message.papillon_end.dragon_rage", "dark_red", true));
    }
    hostile_sound(host, level, "entity.ender_dragon.growl", at, 12.0, 0.6);
    for _ in 0..3 {
        let [x, y, z] = [between(host, level, -10, 10), between(host, level, 25, 30), between(host, level, -10, 10)].map(f64::from);
        spawn(host, level, "void_ray", add(CENTRE, [x, y, z]));
    }
}
/// Breath falling around a player, far enough apart to be dodged.
fn meteors(host: &mut dyn ServerHost, level: LevelRef, dragon: EntityRef, player: PlayerRef) {
    let Some(at) = player.entity().position(host) else { return };
    for _ in 0..between(host, level, 4, 6) {
        let mut around = |n: i32| f64::from(between(host, level, -n, n));
        let target = add(at, [around(9), 0.0, around(9)]);
        let from = add(target, [around(4), 34.5 + around(4), around(4)]);
        dragon_fireball(host, level, dragon, from, unit(sub(target, from)));
    }
    hostile_sound(host, level, "entity.ender_dragon.shoot", at, 3.0, 0.5);
}
fn roar(host: &mut dyn ServerHost, level: LevelRef, at: V3, near: &[PlayerRef]) {
    hostile_sound(host, level, "entity.ender_dragon.growl", at, 8.0, 0.5);
    hostile_sound(host, level, "entity.warden.sonic_boom", at, 6.0, 0.7);
    for i in 0..24 {
        let (sin, cos) = (TAU * f64::from(i) / 24.0).sin_cos();
        particles(host, level, "sonic_boom", add(at, [cos * 6.0, 2.0, sin * 6.0]), 1, [0.0; 3], 0.0);
    }
    for &player in near {
        shove(host, player, at, 2.2, 0.7);
        if let Some(living) = living_of(host, player) {
            give_effect(host, living, "darkness", 100, 0);
            give_effect(host, living, "slowness", 40, 1);
        }
    }
}
/// Two scales and the draconic template, on the pillar so that neither the void nor the portal takes them.
fn leave_loot(host: &mut dyn ServerHost, level: LevelRef) {
    let top = (0..128).rev().find(|&y| !open(host, level, [0, y, 0])).unwrap_or(63);
    for (item, count) in [("dragon_scale", 2), ("draconic_upgrade_smithing_template", 1)] {
        let Some(stack) = stack(host, &id(item), count) else { continue };
        if let Ok(Some(dropped)) = level.spawn_item_with_motion(host, 0.5, f64::from(top) + 1.5, 0.5, stack, [0.0, 0.1, 0.0], 10) {
            dropped.set_glowing(host, true);
        }
    }
}
