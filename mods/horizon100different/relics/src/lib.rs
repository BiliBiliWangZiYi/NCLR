//! Horizon port of Relics (`relics`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types); Horizon host glue lives here.
//!
//! Asset policy: `CLEAN_ROOM_ORIGINAL`. 100% original standalone 16x16 pixel-art
//! textures, models, item defs, and lang entries live in `mod/assets/`.
//! Zero upstream assets or `[[jar]]` dependencies are used.
//!
//! Curios slot note: Horizon 0342a42 exposes `mod_slot_changed` / `mod_slot_will_change` hooks
//! for accessory events, but does not provide a built-in Curios equipment screen or registry.
//! Relics therefore activate cleanly directly from the player's inventory, hotbar, or offhand.

pub mod rules;
mod game;

use game::{add_effect, find_player_relic, held_relic_slot, lock, make_relic_stack, player_seed, read_relic_state, stack_id, tell, try_read_relic_state, write_relic_state};
use mod_api::*;
use rules::{CommandAction, RelicSpec, MAX_QUALITY, RELICS, RELIC_DATA_COMPONENT};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Snapshot of a player's active passive relic stats, refreshed on `player_tick_post`
/// so `LevelRandomHost` / `LoopContext` hooks (`living_incoming_damage`, `living_heal`,
/// `living_death_protection`, `living_jump_power`, `living_fall`) can apply real relic mechanics.
#[derive(Clone, Debug, Default)]
struct ActiveRelics {
    kinetic_resistance: f64,
    sphere_resistance: f64,
    hunting_resistance: f64,
    flute_resistance: f64,
    ring_incoming_mult: Option<f64>,
    ring_outgoing_mult: f64,
    ring_pride_mult: f64,
    midnight_attack_bonus: f64,
    glitchy_miss_chance: f64,
    glitchy_fall_stat: f64,
    chef_hat_heal_bonus: f64,
    springy_jump_power: f64,
    disperser_ratio: f64,
    leafy_heal_stat: f64,
    roller_speed_stat: f64,
    cut_glass_speed_stat: f64,
    chorus_distance_stat: f64,
    has_clot_of_time: bool,
    has_leafy_mantle: bool,
    has_jellyfish_necklace: bool,
    has_ghostly_mantle: bool,
    has_midnight_mantle: bool,
    has_piglin_mask: bool,
    has_roller_skate: bool,
    has_cut_glass_boot: bool,
}

impl ActiveRelics {
    fn from_inventory(host: &dyn Host, player: PlayerRef, uuid: u128) -> Self {
        let mut out = Self::default();
        let Some(slots) = player.inventory_slots(host) else {
            return out;
        };
        let seed = player_seed(uuid, 0);
        for (_, stack) in slots {
            let id = stack_id(host, &stack);
            let Some(spec) = rules::find_relic(id) else {
                continue;
            };
            let st = read_relic_state(&stack, spec, seed);
            match spec.id {
                "leafy_mantle" => {
                    out.has_leafy_mantle = true;
                    let v = st.stat_value(spec, "camouflage", "heal").unwrap_or(0.1);
                    out.leafy_heal_stat = out.leafy_heal_stat.max(v);
                }
                "midnight_mantle" => {
                    out.has_midnight_mantle = true;
                    let v = st.stat_value(spec, "phase", "attack_damage").unwrap_or(0.25);
                    out.midnight_attack_bonus = out.midnight_attack_bonus.max(v);
                }
                "glitchy_mantle" => {
                    let miss = st.stat_value(spec, "distortion", "miss_chance").unwrap_or(0.1);
                    out.glitchy_miss_chance = out.glitchy_miss_chance.max(miss);
                    let fall = st.stat_value(spec, "glitch", "fall_damage").unwrap_or(1.0);
                    out.glitchy_fall_stat = if out.glitchy_fall_stat <= 0.0 {
                        fall
                    } else {
                        out.glitchy_fall_stat.min(fall)
                    };
                }
                "ghostly_mantle" => {
                    out.has_ghostly_mantle = true;
                }
                "kinetic_belt" => {
                    let v = st.stat_value(spec, "gliding", "resistance").unwrap_or(0.05);
                    out.kinetic_resistance = out.kinetic_resistance.max(v);
                }
                "hunting_belt" => {
                    let v = st.stat_value(spec, "pack", "resistance_per_pet").unwrap_or(0.02);
                    out.hunting_resistance = out.hunting_resistance.max(v);
                }
                "experience_disperser" => {
                    let v = st.stat_value(spec, "dispersion", "distribution_ratio").unwrap_or(0.1);
                    out.disperser_ratio = out.disperser_ratio.max(v);
                }
                "springy_boot" => {
                    let v = st.stat_value(spec, "bounce", "power").unwrap_or(0.5);
                    out.springy_jump_power = out.springy_jump_power.max(v);
                }
                "roller_skate" => {
                    out.has_roller_skate = true;
                    let v = st.stat_value(spec, "skating", "speed").unwrap_or(0.1);
                    out.roller_speed_stat = out.roller_speed_stat.max(v);
                }
                "cut_glass_boot" => {
                    out.has_cut_glass_boot = true;
                    let v = st.stat_value(spec, "glass", "speed").unwrap_or(0.01);
                    out.cut_glass_speed_stat = out.cut_glass_speed_stat.max(v);
                }
                "piglin_mask" => {
                    out.has_piglin_mask = true;
                }
                "chef_hat" => {
                    let v = st.stat_value(spec, "satiety", "healing").unwrap_or(1.0);
                    out.chef_hat_heal_bonus = out.chef_hat_heal_bonus.max(v);
                }
                "jellyfish_necklace" => {
                    out.has_jellyfish_necklace = true;
                }
                "ring_of_the_seven_deadly_sins" => {
                    let inc = st
                        .stat_value(spec, "envy", "incoming_damage_multiplier")
                        .unwrap_or(0.75);
                    out.ring_incoming_mult = Some(out.ring_incoming_mult.map_or(inc, |prev| prev.min(inc)));
                    let out_dmg = st
                        .stat_value(spec, "envy", "outgoing_damage_multiplier")
                        .unwrap_or(0.005);
                    out.ring_outgoing_mult = out.ring_outgoing_mult.max(out_dmg);
                    let pride = st.stat_value(spec, "pride", "multiplier").unwrap_or(0.025);
                    out.ring_pride_mult = out.ring_pride_mult.max(pride);
                }
                "chorus_staff" => {
                    let d = st.stat_value(spec, "blink", "distance").unwrap_or(10.0);
                    out.chorus_distance_stat = out.chorus_distance_stat.max(d);
                }
                "clot_of_time" => {
                    out.has_clot_of_time = true;
                }
                "rider_flute" => {
                    let r = st.stat_value(spec, "stable", "resistance").unwrap_or(0.05);
                    out.flute_resistance = out.flute_resistance.max(r);
                }
                "sphere_of_self_sacrifice" => {
                    let v = st.stat_value(spec, "sacrifice", "resistance").unwrap_or(0.01);
                    out.sphere_resistance = out.sphere_resistance.max(v);
                }
                _ => {}
            }
        }
        out
    }

    /// Combined incoming damage resistance across all defensive relics (clamped cleanly to 75%).
    fn total_resistance(&self) -> f64 {
        (self.kinetic_resistance
            + self.sphere_resistance
            + self.hunting_resistance
            + self.flute_resistance)
            .clamp(0.0, 0.75)
    }

    /// Combined outgoing damage multiplier from Ring of the Seven Deadly Sins & Midnight Mantle.
    fn outgoing_mult(&self) -> f32 {
        rules::outgoing_damage_multiplier(
            self.ring_outgoing_mult,
            self.ring_pride_mult,
            self.midnight_attack_bonus,
        )
    }
}

/// Per-mod runtime state shared between global hooks and ItemParts.
#[derive(Default)]
pub struct State {
    /// Per-player monotonic roll counter for deterministic clean-room RNG.
    roll_counter: Mutex<HashMap<u128, u64>>,
    /// Per-player tick counters for passive effects and cooldowns.
    ticks: Mutex<HashMap<u128, u64>>,
    /// Per-player `clot_of_time` death-protection / temporal ward cooldown (remaining ticks).
    clot_cooldown: Mutex<HashMap<u128, u64>>,
    /// Per-player `chorus_staff` blink cooldown (remaining ticks).
    chorus_cooldown: Mutex<HashMap<u128, u64>>,
    /// Per-player `rider_flute` pulse cooldown (remaining ticks).
    flute_cooldown: Mutex<HashMap<u128, u64>>,
    /// Per-player `shield_of_retaliation` active ward cooldown (remaining ticks).
    shield_cooldown: Mutex<HashMap<u128, u64>>,
    /// Per-player `sphere_of_self_sacrifice` blood-pact cooldown (remaining ticks).
    sacrifice_cooldown: Mutex<HashMap<u128, u64>>,
    /// Cached active relic stats keyed by entity network id (`EntityRef::id`).
    active_by_entity: Mutex<HashMap<i32, (u128, ActiveRelics)>>,
    /// Global monotonic counter for chest loot & dodge rolls.
    loot_counter: Mutex<u64>,
}

impl State {
    fn next_seed(&self, player: u128) -> u64 {
        let mut map = lock(&self.roll_counter);
        let c = map.entry(player).or_insert(1);
        *c = c.wrapping_add(1);
        player_seed(player, *c)
    }

    fn next_loot_seed(&self, origin: [f64; 3]) -> u64 {
        let mut c = lock(&self.loot_counter);
        *c = c.wrapping_add(1);
        let h = (origin[0].to_bits())
            ^ origin[1].to_bits().rotate_left(13)
            ^ origin[2].to_bits().rotate_left(29);
        h ^ c.wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }
}

/// ItemPart attached to all 20 Relics items for clean-room tooltips and XP progress bars.
struct RelicPart {
    spec: &'static RelicSpec,
}

#[mod_api::horizon_part]
impl ItemPart for RelicPart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let spec = self.spec;
        event.lines.push((
            Text::literal(format!("Slot: {}", spec.slot.as_str())),
            0xFFA0_A0A0,
        ));
        if let Some(state) = try_read_relic_state(event.stack) {
            let max_lvl = spec.max_level();
            let q = state.quality();
            let rank = state.rank(spec);
            let next_xp = spec.xp_for_next_level(state.level);
            event.lines.push((
                Text::literal(format!(
                    "Level {}/{} | Rank {}/{} | Quality {}/{}",
                    state.level, max_lvl, rank, spec.max_rank, q, MAX_QUALITY
                )),
                0xFF55_FF88,
            ));
            if state.level < max_lvl {
                event.lines.push((
                    Text::literal(format!(
                        "XP: {}/{} | Points: {}",
                        state.experience, next_xp, state.points
                    )),
                    0xFFD0_D0D0,
                ));
            } else {
                event.lines.push((
                    Text::literal(format!("MAX LEVEL | Points: {}", state.points)),
                    0xFFFF_AA00,
                ));
            }
            for ab in spec.abilities {
                let ab_lvl = state.abilities.get(ab.name).map(|a| a.level).unwrap_or(0);
                event.lines.push((
                    Text::literal(format!("• {} ({}/{})", ab.name, ab_lvl, ab.max_level)),
                    0xFF66_BBFF,
                ));
            }
        } else {
            event.lines.push((
                Text::literal("Unrolled relic — use /relics info"),
                0xFF88_8888,
            ));
        }
    }

    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        if let Some(state) = try_read_relic_state(event.stack) {
            let frac = state.xp_progress(self.spec);
            let width = ((frac * 13.0).round() as i32).clamp(0, 13);
            let color = if state.level >= self.spec.max_level() {
                0xFFFF_AA00_u32 // Gold bar at max level
            } else {
                0xFF55_FF88_u32 // Emerald bar while leveling
            };
            *event.bar = Some((width, color));
        }
    }
}

/// Registered `/relics` subcommands.
/// Uses literal verbs + typed `<name:id>` / `<name:integer>` per Horizon Brigadier rules.
pub const COMMANDS: &[&str] = &[
    "relics list",
    "relics info",
    "relics reroll",
    "relics reset",
    "relics maximize",
    "relics minimize",
    "relics give <relic:id>",
    "relics upgrade <ability:word>",
    "relics level set <amount:integer>",
    "relics level add <amount:integer>",
    "relics level remove <amount:integer>",
    "relics experience set <amount:integer>",
    "relics experience add <amount:integer>",
    "relics experience remove <amount:integer>",
    "relics points set <amount:integer>",
    "relics points add <amount:integer>",
    "relics points remove <amount:integer>",
];

fn extract_id_arg(command: &CommandInvocation) -> Option<String> {
    command.arguments.iter().find_map(|arg| match &arg.value {
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        CommandArgumentValue::String(s) => Some(s.clone()),
        _ => None,
    })
}

fn extract_word_arg(command: &CommandInvocation) -> Option<String> {
    command.arguments.iter().find_map(|arg| match &arg.value {
        CommandArgumentValue::String(s) => Some(s.clone()),
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        _ => None,
    })
}

fn extract_int_arg(command: &CommandInvocation) -> Option<i32> {
    command.arguments.iter().find_map(|arg| match &arg.value {
        CommandArgumentValue::Integer(n) => Some(*n),
        _ => None,
    })
}

fn run_relics_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<Option<Text>> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"relics") {
        return None;
    }

    // `relics list` works for both console and players.
    if words.as_slice() == ["relics", "list"] {
        let names: Vec<&str> = RELICS.iter().map(|r| r.id).collect();
        return Some(Some(Text::literal(format!(
            "Relics ({}): {}",
            RELICS.len(),
            names.join(", ")
        ))));
    }

    let CommandSource::Player { player, .. } = source else {
        return Some(Some(Text::literal(
            "This /relics subcommand must be run by a player.",
        )));
    };
    let uuid = player.uuid();
    let player_ref = *player;

    let reply = match words.as_slice() {
        ["relics", "give"] => {
            let Some(raw_id) = extract_id_arg(command) else {
                return Some(Some(Text::literal("Usage: /relics give <relic:id>")));
            };
            let Some(spec) = rules::find_relic(&raw_id) else {
                return Some(Some(Text::literal(format!(
                    "Unknown relic '{raw_id}'. Try /relics list."
                ))));
            };
            let seed = state.next_seed(uuid);
            let Some(stack) = make_relic_stack(host, spec, seed) else {
                return Some(Some(Text::literal(format!(
                    "Item '{}' is not registered.",
                    spec.item_id()
                ))));
            };
            let quality = try_read_relic_state(&stack).map(|s| s.quality()).unwrap_or(0);
            match player_ref.give_stack(host, stack) {
                Ok(()) => Text::literal(format!(
                    "Gave {} ({}, quality {}/{}).",
                    spec.display_name,
                    spec.item_id(),
                    quality,
                    MAX_QUALITY
                )),
                Err(e) => Text::literal(format!("Failed to give relic: {e:?}")),
            }
        }
        ["relics", "info"] => {
            let Some((_slot, stack, spec)) = held_relic_slot(host, player_ref) else {
                return Some(Some(Text::literal("Hold a relic in your main hand or offhand.")));
            };
            let seed = state.next_seed(uuid);
            let rs = read_relic_state(&stack, spec, seed);
            let next_xp = spec.xp_for_next_level(rs.level);
            let ab_summary: Vec<String> = spec
                .abilities
                .iter()
                .map(|ab| {
                    let lvl = rs.abilities.get(ab.name).map(|a| a.level).unwrap_or(0);
                    format!("{} {}/{}", ab.name, lvl, ab.max_level)
                })
                .collect();
            Text::literal(format!(
                "{} [{}] — Level {}/{} | XP {}/{} | Rank {}/{} | Quality {}/{} | Points {} | Abilities: {}",
                spec.display_name,
                spec.slot.as_str(),
                rs.level,
                spec.max_level(),
                rs.experience,
                next_xp,
                rs.rank(spec),
                spec.max_rank,
                rs.quality(),
                MAX_QUALITY,
                rs.points,
                ab_summary.join(", ")
            ))
        }
        ["relics", "upgrade"] => {
            let Some(ability_name) = extract_word_arg(command) else {
                return Some(Some(Text::literal("Usage: /relics upgrade <ability:word>")));
            };
            let Some((slot, mut stack, spec)) = held_relic_slot(host, player_ref) else {
                return Some(Some(Text::literal("Hold a relic in your main hand or offhand.")));
            };
            let seed = state.next_seed(uuid);
            let mut rs = read_relic_state(&stack, spec, seed);
            if let Some(ab_spec) = spec.ability(&ability_name) {
                if rs.upgrade_ability(spec, &ability_name) {
                    let new_lvl = rs.abilities.get(&ability_name).map(|a| a.level).unwrap_or(0);
                    write_relic_state(&mut stack, &rs);
                    let _ = player_ref.set_inventory_slot(host, slot, Some(stack));
                    Text::literal(format!(
                        "Upgraded {} on {} to {}/{} (points left: {}).",
                        ability_name, spec.display_name, new_lvl, ab_spec.max_level, rs.points
                    ))
                } else {
                    Text::literal(format!(
                        "Cannot upgrade {} on {} (need points and below max {}/{}).",
                        ability_name, spec.display_name, rs.abilities.get(&ability_name).map(|a| a.level).unwrap_or(0), ab_spec.max_level
                    ))
                }
            } else {
                let valid: Vec<&str> = spec.abilities.iter().map(|a| a.name).collect();
                Text::literal(format!(
                    "Unknown ability '{}' for {}. Valid: {}",
                    ability_name,
                    spec.display_name,
                    valid.join(", ")
                ))
            }
        }
        ["relics", "maximize"] => {
            let Some((slot, mut stack, spec)) = held_relic_slot(host, player_ref) else {
                return Some(Some(Text::literal("Hold a relic in your main hand or offhand.")));
            };
            let seed = state.next_seed(uuid);
            let mut rs = read_relic_state(&stack, spec, seed);
            rs.maximize(spec);
            write_relic_state(&mut stack, &rs);
            let _ = player_ref.set_inventory_slot(host, slot, Some(stack));
            Text::literal(format!(
                "{} maximized (Level {}/{}, Quality {}/{}).",
                spec.display_name,
                rs.level,
                spec.max_level(),
                rs.quality(),
                MAX_QUALITY
            ))
        }
        ["relics", "minimize"] => {
            let Some((slot, mut stack, spec)) = held_relic_slot(host, player_ref) else {
                return Some(Some(Text::literal("Hold a relic in your main hand or offhand.")));
            };
            let seed = state.next_seed(uuid);
            let mut rs = read_relic_state(&stack, spec, seed);
            rs.minimize(spec);
            write_relic_state(&mut stack, &rs);
            let _ = player_ref.set_inventory_slot(host, slot, Some(stack));
            Text::literal(format!(
                "{} minimized (Level 0/{}, all abilities reset).",
                spec.display_name,
                spec.max_level()
            ))
        }
        ["relics", "reroll"] => {
            let Some((slot, mut stack, spec)) = held_relic_slot(host, player_ref) else {
                return Some(Some(Text::literal("Hold a relic in your main hand or offhand.")));
            };
            let seed = state.next_seed(uuid);
            let mut rs = read_relic_state(&stack, spec, seed);
            let q = rs.reroll_stats(spec, seed);
            write_relic_state(&mut stack, &rs);
            let _ = player_ref.set_inventory_slot(host, slot, Some(stack));
            Text::literal(format!(
                "Rerolled {} stats — new quality {}/{}.",
                spec.display_name, q, MAX_QUALITY
            ))
        }
        ["relics", "reset"] => {
            let Some((slot, mut stack, spec)) = held_relic_slot(host, player_ref) else {
                return Some(Some(Text::literal("Hold a relic in your main hand or offhand.")));
            };
            let seed = state.next_seed(uuid);
            let mut rs = read_relic_state(&stack, spec, seed);
            let refunded = rs.reset_abilities();
            write_relic_state(&mut stack, &rs);
            let _ = player_ref.set_inventory_slot(host, slot, Some(stack));
            Text::literal(format!(
                "Reset {} abilities (refunded {} points; total points: {}).",
                spec.display_name, refunded, rs.points
            ))
        }
        ["relics", field @ ("level" | "experience" | "points"), verb @ ("set" | "add" | "remove")] => {
            let Some(amount) = extract_int_arg(command) else {
                return Some(Some(Text::literal(format!(
                    "Usage: /relics {field} {verb} <amount:integer>"
                ))));
            };
            let Some(action) = CommandAction::parse(verb) else {
                return Some(None);
            };
            let Some((slot, mut stack, spec)) = held_relic_slot(host, player_ref) else {
                return Some(Some(Text::literal("Hold a relic in your main hand or offhand.")));
            };
            let seed = state.next_seed(uuid);
            let mut rs = read_relic_state(&stack, spec, seed);
            let msg = match *field {
                "level" => {
                    let target = action.apply_u32(rs.level, amount, spec.max_level());
                    rs.set_level(spec, target);
                    format!(
                        "{} level set to {}/{} (points: {}).",
                        spec.display_name,
                        rs.level,
                        spec.max_level(),
                        rs.points
                    )
                }
                "experience" => {
                    match action {
                        CommandAction::Add => {
                            let gained = rs.add_experience(spec, amount.max(0) as u32);
                            format!(
                                "{} gained {} XP (+{} levels -> L{} XP {}).",
                                spec.display_name,
                                amount.max(0),
                                gained,
                                rs.level,
                                rs.experience
                            )
                        }
                        CommandAction::Set => {
                            rs.experience = 0;
                            let gained = rs.add_experience(spec, amount.max(0) as u32);
                            format!(
                                "{} XP set (+{} levels -> L{} XP {}).",
                                spec.display_name, gained, rs.level, rs.experience
                            )
                        }
                        CommandAction::Remove => {
                            rs.experience = rs.experience.saturating_sub(amount.max(0) as u32);
                            format!(
                                "{} XP reduced to {} (L{}).",
                                spec.display_name, rs.experience, rs.level
                            )
                        }
                    }
                }
                "points" => {
                    let next = action.apply_u32(rs.points, amount, spec.max_level().max(99));
                    rs.points = next;
                    format!("{} points set to {}.", spec.display_name, rs.points)
                }
                _ => unreachable!(),
            };
            write_relic_state(&mut stack, &rs);
            let _ = player_ref.set_inventory_slot(host, slot, Some(stack));
            Text::literal(msg)
        }
        _ => return None,
    };

    Some(Some(reply))
}

#[derive(Default)]
pub struct Relics {
    state: Arc<State>,
}

impl Relics {
    /// Award relic XP to the primary relic (preferring held), and disperse bonus XP to other
    /// carried relics when `experience_disperser` is in the player's inventory.
    fn award_relic_xp(&self, host: &mut dyn ServerHost, player: PlayerRef, xp: u32) -> Option<(&'static str, u32)> {
        let uuid = player.uuid();
        let target = held_relic_slot(host, player).or_else(|| {
            let slots = player.inventory_slots(host)?;
            for (idx, stack) in slots {
                if let Some(spec) = rules::find_relic(stack_id(host, &stack)) {
                    return Some((idx, stack, spec));
                }
            }
            None
        })?;
        let (slot, mut stack, spec) = target;
        let seed = self.state.next_seed(uuid);
        let mut rs = read_relic_state(&stack, spec, seed);
        let gained = rs.add_experience(spec, xp);
        write_relic_state(&mut stack, &rs);
        let _ = player.set_inventory_slot(host, slot, Some(stack));

        // Experience Disperser: share a portion of earned XP with other carried relics.
        if let Some((_, disp_stack, disp_spec)) = find_player_relic(&*host, player, "experience_disperser") {
            let disp_state = read_relic_state(&disp_stack, disp_spec, seed);
            let ratio = disp_state
                .stat_value(disp_spec, "dispersion", "distribution_ratio")
                .unwrap_or(0.1);
            let bonus = rules::experience_dispersion_share(xp, ratio);
            if bonus > 0
                && let Some(slots) = player.inventory_slots(&*host)
            {
                for (other_slot, mut other_stack) in slots {
                    if other_slot == slot {
                        continue;
                    }
                    let Some(other_spec) = rules::find_relic(stack_id(&*host, &other_stack)) else {
                        continue;
                    };
                    let mut other_rs = read_relic_state(&other_stack, other_spec, seed);
                    let _ = other_rs.add_experience(other_spec, bonus);
                    write_relic_state(&mut other_stack, &other_rs);
                    let _ = player.set_inventory_slot(host, other_slot, Some(other_stack));
                }
            }
        }

        Some((spec.display_name, gained))
    }

    /// Consume 1 item from the player's selected slot or offhand if it matches `expected_id`.
    fn consume_one_used(&self, host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, expected_id: &str) -> bool {
        let slot = match hand {
            Hand::Main => player.selected_slot(host).unwrap_or(0) as u32,
            Hand::Off => 40,
        };
        let Some(slots) = player.inventory_slots(host) else {
            return false;
        };
        let Some((_, stack)) = slots.into_iter().find(|(s, _)| *s == slot) else {
            return false;
        };
        if stack_id(host, &stack) != expected_id {
            return false;
        }
        let next = if stack.count() > 1 {
            let mut shrunk = stack.clone();
            let _ = shrunk.set_count(stack.count() - 1);
            Some(shrunk)
        } else {
            None
        };
        player.set_inventory_slot(host, slot, next).is_ok()
    }
}

#[mod_api::horizon_mod]
impl Hooks for Relics {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        for spec in RELICS {
            let key = r.item_key(&spec.item_id());
            r.item_part(key, RelicPart { spec });
        }
    }

    fn component_types(&self, _ctx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(RELIC_DATA_COMPONENT.to_string());
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_relics_command(&self.state, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                if let Some(line) = line {
                    let _ = host.commands().feedback(line);
                }
                Flow::Cancel
            }
        }
    }

    fn server_tick(&self, _host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        for map in [
            &self.state.clot_cooldown,
            &self.state.chorus_cooldown,
            &self.state.flute_cooldown,
            &self.state.shield_cooldown,
            &self.state.sacrifice_cooldown,
        ] {
            let mut guard = lock(map);
            guard.retain(|_, v| {
                *v = v.saturating_sub(1);
                *v > 0
            });
        }
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let player = event.player;
        let uuid = player.uuid();
        let tick = {
            let mut map = lock(&self.state.ticks);
            let t = map.entry(uuid).or_insert(0);
            *t = t.wrapping_add(1);
            *t
        };
        // Refresh active relic cache every 20 ticks (1s) and passive auras every 40 ticks (2s).
        if !tick.is_multiple_of(20) {
            return;
        }
        let entity = EntityRef::from(player);
        let eid = entity.id() as i32;
        let active = ActiveRelics::from_inventory(&*host, player, uuid);
        lock(&self.state.active_by_entity).insert(eid, (uuid, active.clone()));
        if tick.is_multiple_of(40) {
            let crouching = entity.is_crouching(&*host).unwrap_or(false);
            let sprinting = entity.is_sprinting(&*host).unwrap_or(false);
            let in_water = entity.is_in_water(&*host).unwrap_or(false);
            let is_night = player
                .level(&*host)
                .and_then(|lvl| lvl.day_time(&*host))
                .map(rules::is_night_time)
                .unwrap_or(false);

            if active.has_leafy_mantle && crouching {
                let amp = if active.leafy_heal_stat >= 1.5 { 1 } else { 0 };
                let _ = add_effect(host, player, "minecraft:regeneration", 60, amp);
            }
            if active.has_ghostly_mantle && crouching {
                let _ = add_effect(host, player, "minecraft:invisibility", 60, 0);
            }
            if active.has_jellyfish_necklace {
                let _ = add_effect(host, player, "minecraft:water_breathing", 60, 0);
                if in_water {
                    let _ = add_effect(host, player, "minecraft:regeneration", 60, 0);
                }
            }
            if active.has_roller_skate && sprinting {
                let amp = if active.roller_speed_stat >= 1.0 { 1 } else { 0 };
                let _ = add_effect(host, player, "minecraft:speed", 60, amp);
            }
            if active.has_cut_glass_boot && in_water {
                let _ = add_effect(host, player, "minecraft:speed", 60, 0);
            }
            if active.has_midnight_mantle && is_night {
                let _ = add_effect(host, player, "minecraft:night_vision", 240, 0);
                let _ = add_effect(host, player, "minecraft:strength", 60, 0);
            }
            if active.has_piglin_mask {
                let _ = add_effect(host, player, "minecraft:luck", 60, 0);
            }
        }
    }

    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        let uuid = event.player;
        lock(&self.state.active_by_entity).retain(|_, (u, _)| *u != uuid);
        lock(&self.state.ticks).remove(&uuid);
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let Some(player) = host.player(event.click.player) else {
            return Flow::Continue;
        };
        let uuid = event.click.player;
        let id = stack_id(&*host, event.click.stack);
        match id {
            "relics:relic_experience_bottle" => {
                let roll = self.state.next_seed(uuid);
                let xp = rules::experience_bottle_total_xp(roll);
                let _ = self.consume_one_used(host, player, event.click.hand, id);
                if let Some((name, gained)) = self.award_relic_xp(host, player, xp) {
                    if gained > 0 {
                        tell(host, uuid, format!("+{xp} Relic XP to {name} (leveled up +{gained}!)"));
                    } else {
                        tell(host, uuid, format!("+{xp} Relic XP to {name}."));
                    }
                } else {
                    let _ = player.give_experience_points(host, xp / 4);
                    tell(host, uuid, format!("No relic found — gained {} vanilla XP.", xp / 4));
                }
                *event.cancellation_result = InteractionResult::SuccessServer;
                Flow::Cancel
            }
            "relics:clot_of_time" => {
                let ready = !lock(&self.state.clot_cooldown).contains_key(&uuid);
                if !ready {
                    let rem = lock(&self.state.clot_cooldown).get(&uuid).copied().unwrap_or(0);
                    tell(host, uuid, format!("Clot of Time recharging ({:.1}s).", rem as f32 / 20.0));
                    return Flow::Cancel;
                }
                let _ = add_effect(host, player, "minecraft:resistance", 100, 1);
                lock(&self.state.clot_cooldown).insert(uuid, 400);
                let _ = self.award_relic_xp(host, player, 20);
                tell(host, uuid, "Temporal ward active for 5s.");
                *event.cancellation_result = InteractionResult::SuccessServer;
                Flow::Cancel
            }
            "relics:rider_flute" => {
                let ready = !lock(&self.state.flute_cooldown).contains_key(&uuid);
                if !ready {
                    return Flow::Continue;
                }
                let _ = add_effect(host, player, "minecraft:regeneration", 120, 0);
                let _ = add_effect(host, player, "minecraft:speed", 120, 0);
                lock(&self.state.flute_cooldown).insert(uuid, 200);
                let _ = self.award_relic_xp(host, player, 15);
                tell(host, uuid, "Rider Flute rallied your stride.");
                *event.cancellation_result = InteractionResult::SuccessServer;
                Flow::Cancel
            }
            "relics:chorus_staff" => {
                let ready = !lock(&self.state.chorus_cooldown).contains_key(&uuid);
                if !ready {
                    return Flow::Continue;
                }
                let entity = EntityRef::from(player);
                if let Some(pos) = entity.position(&*host) {
                    let dist_stat = lock(&self.state.active_by_entity)
                        .get(&(entity.id() as i32))
                        .map(|(_, a)| a.chorus_distance_stat)
                        .unwrap_or(10.0);
                    let dy = rules::chorus_blink_height(dist_stat);
                    let _ = add_effect(host, player, "minecraft:slow_falling", 60, 0);
                    let dest = [pos[0], pos[1] + dy, pos[2]];
                    if entity.teleport_to(host, dest, None) {
                        lock(&self.state.chorus_cooldown).insert(uuid, 120);
                        let _ = self.award_relic_xp(host, player, 25);
                        tell(host, uuid, format!("Chorus Staff blinked upward ({dy:.1}m)."));
                    }
                }
                *event.cancellation_result = InteractionResult::SuccessServer;
                Flow::Cancel
            }
            "relics:shield_of_retaliation" => {
                let ready = !lock(&self.state.shield_cooldown).contains_key(&uuid);
                if !ready {
                    let rem = lock(&self.state.shield_cooldown).get(&uuid).copied().unwrap_or(0);
                    tell(host, uuid, format!("Shield of Retaliation recharging ({:.1}s).", rem as f32 / 20.0));
                    return Flow::Cancel;
                }
                let _ = add_effect(host, player, "minecraft:resistance", 80, 1);
                let _ = add_effect(host, player, "minecraft:absorption", 100, 0);
                lock(&self.state.shield_cooldown).insert(uuid, 240);
                let _ = self.award_relic_xp(host, player, 20);
                tell(host, uuid, "Retaliation ward raised for 4s.");
                *event.cancellation_result = InteractionResult::SuccessServer;
                Flow::Cancel
            }
            "relics:sphere_of_self_sacrifice" => {
                let ready = !lock(&self.state.sacrifice_cooldown).contains_key(&uuid);
                if !ready {
                    let rem = lock(&self.state.sacrifice_cooldown).get(&uuid).copied().unwrap_or(0);
                    tell(host, uuid, format!("Sphere recharging ({:.1}s).", rem as f32 / 20.0));
                    return Flow::Cancel;
                }
                let entity = EntityRef::from(player);
                let hp = host.living(entity).and_then(|l| l.health(&*host)).unwrap_or(0.0);
                if hp <= 4.0 {
                    tell(host, uuid, "Health too low to invoke Self-Sacrifice.");
                    return Flow::Cancel;
                }
                if let Some(living) = host.living(entity) {
                    let _ = living.set_health(host, (hp - 2.0).max(2.0));
                }
                let _ = add_effect(host, player, "minecraft:strength", 160, 0);
                let _ = add_effect(host, player, "minecraft:resistance", 160, 0);
                lock(&self.state.sacrifice_cooldown).insert(uuid, 240);
                let _ = self.award_relic_xp(host, player, 25);
                tell(host, uuid, "Self-Sacrifice empowered you for 8s.");
                *event.cancellation_result = InteractionResult::SuccessServer;
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    fn living_incoming_damage(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        let mut dmg = event.container.new_damage();
        let mut changed = false;

        // 1. Outgoing bonus when attacker is a cached player carrying Ring / Midnight Mantle.
        let attacker_entry = if event.source.causing > 0 {
            lock(&self.state.active_by_entity)
                .get(&event.source.causing)
                .cloned()
        } else {
            None
        };
        if let Some((_auuid, attacker)) = attacker_entry {
            let mult = attacker.outgoing_mult();
            if (mult - 1.0).abs() > 1e-4 {
                dmg *= mult;
                changed = true;
            }
        }

        // 2. Incoming dodge & resistance when victim is a cached player.
        let victim_entry = lock(&self.state.active_by_entity).get(&event.entity).cloned();
        if let Some((_vuuid, victim)) = victim_entry {
            if victim.glitchy_miss_chance > 0.0 {
                let mut seed = self.state.next_loot_seed([event.entity as f64, dmg as f64, 0.0]);
                let roll = (rules::splitmix64(&mut seed) as f64) / (u64::MAX as f64);
                if rules::glitchy_dodge_triggers(victim.glitchy_miss_chance, roll) {
                    event.container.set_new_damage(0.0);
                    return Flow::Cancel;
                }
            }
            if let Some(mult) = victim.ring_incoming_mult {
                dmg = rules::ring_incoming_damage(dmg, mult);
                changed = true;
            }
            let combined_res = victim.total_resistance();
            if combined_res > 0.0 {
                dmg = rules::apply_damage_reduction(dmg, combined_res);
                changed = true;
            }
        }

        if changed {
            event.container.set_new_damage(dmg);
        }
        Flow::Continue
    }

    fn living_fall(&self, _context: &dyn LoopContext, event: &mut LivingFallEvent<'_>) -> Flow {
        let eid = event.entity as i32;
        let entry = lock(&self.state.active_by_entity)
            .get(&eid)
            .map(|(_, a)| (a.springy_jump_power, a.glitchy_fall_stat));
        if let Some((springy, glitchy)) = entry {
            let mult = rules::relic_fall_multiplier(springy, glitchy);
            if mult < 1.0 {
                event.multiplier *= mult;
            }
        }
        Flow::Continue
    }

    fn player_xp_change(&self, host: &mut dyn ServerHost, event: &mut PlayerXpChangeEvent<'_>) -> Flow {
        if event.amount <= 0 {
            return Flow::Continue;
        }
        let Some(player) = host.player(event.player) else {
            return Flow::Continue;
        };
        let ratio = lock(&self.state.active_by_entity)
            .get(&event.player_entity_id)
            .map(|(_, a)| a.disperser_ratio)
            .unwrap_or(0.0);
        if ratio > 0.0 {
            let share = rules::experience_dispersion_share(event.amount as u32, ratio);
            if share > 0 {
                let _ = self.award_relic_xp(host, player, share);
            }
        }
        Flow::Continue
    }

    fn living_heal(&self, _context: &dyn LoopContext, event: &mut LivingHealEvent) -> Flow {
        let eid = event.entity as i32;
        let bonus = lock(&self.state.active_by_entity)
            .get(&eid)
            .map(|(_, a)| a.chef_hat_heal_bonus)
            .unwrap_or(0.0);
        if bonus > 0.0 {
            event.amount = rules::chef_hat_healed_amount(event.amount, bonus);
        }
        Flow::Continue
    }

    fn living_death_protection(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingDeathProtectionEvent<'_>,
    ) -> Flow {
        let entry = lock(&self.state.active_by_entity).get(&event.entity).cloned();
        let Some((uuid, active)) = entry else {
            return Flow::Continue;
        };
        if active.has_clot_of_time {
            let mut cds = lock(&self.state.clot_cooldown);
            if !cds.contains_key(&uuid) {
                cds.insert(uuid, 600);
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }

    fn living_jump_power(&self, _context: &dyn LoopContext, event: &mut LivingJumpPowerEvent<'_>) {
        let eid = event.entity as i32;
        let power = lock(&self.state.active_by_entity)
            .get(&eid)
            .map(|(_, a)| a.springy_jump_power)
            .unwrap_or(0.0);
        if power > 0.0 {
            event.power *= rules::springy_boot_jump_multiplier(power);
        }
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        let table = event.context.table;
        let dim = event.context.dimension;

        // 1. `relics:relic_loot`: inject a matching relic into eligible chest loot tables.
        let chest_chance = rules::relic_chest_drop_chance(table);
        if chest_chance > 0.0 {
            let candidates = rules::eligible_relics_for_loot(dim, table);
            if !candidates.is_empty() {
                let mut seed = self.state.next_loot_seed(event.context.origin);
                let roll = (rules::splitmix64(&mut seed) as f64) / (u64::MAX as f64);
                if roll < chest_chance {
                    let pick = candidates[(rules::splitmix64(&mut seed) as usize) % candidates.len()];
                    if let Some(stack) = make_relic_stack(&*host, pick, seed) {
                        event.drops.push(stack);
                    }
                }
            }
        }

        // 2. `relics:greed_loot`: bonus golden tooth drop on mob kills when carrying ring/piglin mask.
        if event.context.entity.is_some()
            && let Some(player_uuid) = event.context.player
            && let Some(player) = host.player(player_uuid)
            && (find_player_relic(&*host, player, "ring_of_the_seven_deadly_sins").is_some()
                || find_player_relic(&*host, player, "piglin_mask").is_some())
        {
            let mut seed = self.state.next_loot_seed(event.context.origin);
            let roll = (rules::splitmix64(&mut seed) as f64) / (u64::MAX as f64);
            if roll < rules::greed_bonus_drop_chance(0.15)
                && let Some(tooth) = game::make_stack(&*host, "relics:golden_tooth", 1)
            {
                event.drops.push(tooth);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};
    use rules::RelicState;

    fn make_command(literals: &[&str], args: Vec<CommandArgument>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| (*s).to_string()).collect(),
            args,
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        )
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("relics", Box::new(Relics::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut commands = Vec::new();
            let mut reg_cmd = RegisterCommandsEvent { commands: &mut commands };
            Relics::default().register_commands(&mut host, &mut reg_cmd);
            assert_eq!(commands.len(), COMMANDS.len());
            assert!(rules::is_valid_id("relics"));
            assert_eq!(rules::RELICS.len(), 20);
        });
    }

    #[test]
    fn command_list_returns_all_20_relics() {
        let entries = vec![ModEntry::new("relics", Box::new(Relics::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let cmd = make_command(&["relics", "list"], Vec::new());
            let console = CommandSource::Console {
                permission: PermissionLevel::All,
            };
            let out = run_relics_command(&State::default(), &mut host, &console, &cmd);
            let text = out.flatten().expect("expected text").plain();
            assert!(text.contains("Relics (20):"), "got: {text}");
            assert!(text.contains("leafy_mantle"));
            assert!(text.contains("ring_of_the_seven_deadly_sins"));
            assert!(text.contains("shield_of_retaliation"));
        });
    }

    #[test]
    fn console_refused_for_player_subcommands() {
        let entries = vec![ModEntry::new("relics", Box::new(Relics::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let cmd = make_command(&["relics", "info"], Vec::new());
            let console = CommandSource::Console {
                permission: PermissionLevel::All,
            };
            let out = run_relics_command(&State::default(), &mut host, &console, &cmd);
            let text = out.flatten().expect("expected text").plain();
            assert!(text.contains("must be run by a player"), "got: {text}");
        });
    }

    #[test]
    fn non_relics_command_returns_none() {
        let entries = vec![ModEntry::new("relics", Box::new(Relics::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let cmd = make_command(&["other", "list"], Vec::new());
            let console = CommandSource::Console {
                permission: PermissionLevel::All,
            };
            assert!(run_relics_command(&State::default(), &mut host, &console, &cmd).is_none());
        });
    }

    #[test]
    fn relic_state_roundtrips_through_component_tag() {
        let spec = rules::find_relic("leafy_mantle").unwrap();
        let mut st = RelicState::new_rolled(spec, 42);
        let gained = st.add_experience(spec, 350);
        assert!(gained >= 2);
        let encoded = st.encode();
        let decoded = RelicState::decode(&encoded).expect("decode failed");
        assert_eq!(decoded, st);
    }

    #[test]
    fn active_relics_cache_modifies_damage_heal_and_jump() {
        let state = State::default();
        let uuid = 99u128;
        let eid = 7i32;
        lock(&state.active_by_entity).insert(
            eid,
            (
                uuid,
                ActiveRelics {
                    kinetic_resistance: 0.2,
                    sphere_resistance: 0.05,
                    hunting_resistance: 0.05,
                    flute_resistance: 0.05,
                    ring_incoming_mult: Some(0.8),
                    ring_outgoing_mult: 0.1,
                    ring_pride_mult: 0.05,
                    midnight_attack_bonus: 0.4,
                    glitchy_miss_chance: 0.25,
                    glitchy_fall_stat: 0.5,
                    chef_hat_heal_bonus: 4.0,
                    springy_jump_power: 1.0,
                    disperser_ratio: 0.2,
                    leafy_heal_stat: 1.0,
                    roller_speed_stat: 0.5,
                    cut_glass_speed_stat: 0.05,
                    chorus_distance_stat: 15.0,
                    has_clot_of_time: true,
                    has_leafy_mantle: true,
                    has_jellyfish_necklace: false,
                    has_ghostly_mantle: false,
                    has_midnight_mantle: true,
                    has_piglin_mask: false,
                    has_roller_skate: true,
                    has_cut_glass_boot: false,
                },
            ),
        );
        // Verify cached damage calculation formula matches rules
        let cached = lock(&state.active_by_entity).get(&eid).unwrap().1.clone();
        let d = rules::ring_incoming_damage(10.0, cached.ring_incoming_mult.unwrap());
        let d = rules::apply_damage_reduction(d, cached.total_resistance());
        assert!((d - 5.2).abs() < 1e-4, "expected 5.2, got {d}");
        assert!(cached.outgoing_mult() > 1.2);
        let fall = rules::relic_fall_multiplier(cached.springy_jump_power, cached.glitchy_fall_stat);
        assert!(fall < 0.25, "expected strong fall reduction, got {fall}");
        let h = rules::chef_hat_healed_amount(4.0, cached.chef_hat_heal_bonus);
        assert!((h - 5.0).abs() < 1e-4, "expected 5.0, got {h}");
        assert!(rules::springy_boot_jump_multiplier(cached.springy_jump_power) > 1.1);
    }

    #[test]
    fn all_commands_use_valid_typed_placeholders() {
        for usage in COMMANDS {
            assert!(!usage.contains("<name>"));
            assert!(!usage.contains(":int>"), "use :integer not :int in {usage}");
            if usage.contains("give") {
                assert!(usage.contains("<relic:id>"), "give must use <relic:id>: {usage}");
            }
            if usage.contains("upgrade") {
                assert!(usage.contains("<ability:word>"), "upgrade must use <ability:word>: {usage}");
            }
        }
    }

    #[test]
    fn chef_hat_display_name_matches_upstream_lang() {
        let spec = rules::find_relic("chef_hat").unwrap();
        assert_eq!(spec.display_name, "Chef's Hat");
    }

    #[test]
    fn player_logout_clears_cached_state() {
        let entries = vec![ModEntry::new("relics", Box::new(Relics::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let m = Relics::default();
            lock(&m.state.active_by_entity).insert(42, (1234, ActiveRelics::default()));
            lock(&m.state.ticks).insert(1234, 80);
            let mut ev = PlayerLoggedOutEvent { player: 1234, name: "Steve" };
            m.player_logged_out(&mut host, &mut ev);
            assert!(lock(&m.state.active_by_entity).is_empty());
            assert!(lock(&m.state.ticks).is_empty());
        });
    }
}
