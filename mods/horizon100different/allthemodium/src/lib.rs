//! Horizon port of Allthemodium (`allthemodium`).
//!
//! Clean-room Rust rewrite matching `allthemodium-3.2.1_mc_1.21.1.jar` behavior.
//! Pure rules live in `rules.rs` (zero Horizon types); Horizon host glue lives here.

mod game;
pub mod rules;

use mod_api::*;
use rules::{ArmorPiece, DamageDecision, EquippedAtmArmor};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Server command usages registered by Allthemodium.
pub const COMMANDS: &[&str] = &[
    "allthemodium",
    "allthemodium info",
    "allthemodium ores",
    "allthemodium armor",
    "allthemodium dimensions",
    "allthemodium tier <name:word>",
];

/// Shared mod state across global hooks and attached Parts.
#[derive(Default)]
pub struct State {
    /// Cached Allthemodium armor loadout per living entity id for combat/fall hooks
    /// (which receive `LevelRandomHost` / `LoopContext` instead of `ServerHost`).
    armor_cache: Mutex<HashMap<u32, EquippedAtmArmor>>,
}

impl State {
    fn set_armor_piece(&self, entity_id: u32, piece: ArmorPiece, tier: Option<rules::Tier>) {
        let mut map = self.armor_cache.lock().unwrap_or_else(|e| e.into_inner());
        let entry = map.entry(entity_id).or_default();
        match piece {
            ArmorPiece::Helmet => entry.helmet = tier,
            ArmorPiece::Chestplate => entry.chestplate = tier,
            ArmorPiece::Leggings => entry.leggings = tier,
            ArmorPiece::Boots => entry.boots = tier,
        }
        if *entry == EquippedAtmArmor::default() {
            map.remove(&entity_id);
        }
    }

    fn set_armor_snapshot(&self, entity_id: u32, snap: EquippedAtmArmor) {
        let mut map = self.armor_cache.lock().unwrap_or_else(|e| e.into_inner());
        if snap == EquippedAtmArmor::default() {
            map.remove(&entity_id);
        } else {
            map.insert(entity_id, snap);
        }
    }

    fn armor_for(&self, entity_id: u32) -> EquippedAtmArmor {
        self.armor_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
            .copied()
            .unwrap_or_default()
    }
}

#[derive(Default)]
pub struct Allthemodium {
    state: Arc<State>,
}

/// Attached to all 12 Allthemodium / Vibranium / Unobtainium armor pieces.
struct ArmorPart {
    state: Arc<State>,
    tier: rules::Tier,
    piece: ArmorPiece,
}

#[mod_api::horizon_part]
impl ItemPart for ArmorPart {
    fn makes_piglins_neutral(&self, _host: &dyn Host, event: &mut MakesPiglinsNeutralEvent<'_>) {
        event.neutral = true;
    }

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let Some(player) = host.acting_player() else {
            return;
        };
        let entity = player.entity();
        let entity_id = entity.id();
        let Some(living) = host.living(entity) else {
            return;
        };

        // Keep combat/fall cache fresh whenever the piece is worn in its matching armor slot.
        if event.slot == self.piece.inventory_slot() {
            self.state.set_armor_piece(entity_id, self.piece, Some(self.tier));
        } else {
            // Re-sync the whole snapshot lazily if the player holds an armor piece outside its slot.
            let snap = game::read_equipped_armor(&*host, living);
            self.state.set_armor_snapshot(entity_id, snap);
            return;
        }

        let in_water = entity.is_in_water(&*host).unwrap_or(false);
        let in_lava = entity.is_in_lava(&*host).unwrap_or(false);
        let on_fire = entity.is_on_fire(&*host).unwrap_or(false);
        let actions = rules::armor_tick_actions(self.piece, event.slot, in_water, in_lava, on_fire);

        if actions.refill_air {
            let max_air = entity
                .max_air_supply(&*host)
                .unwrap_or(rules::HELMET_WATER_AIR_SUPPLY);
            let _ = entity.set_air_supply(host, max_air);
        }
        if actions.remove_darkness {
            game::remove_effect(host, living, "minecraft:darkness");
        }
        if actions.clear_fire {
            let _ = entity.clear_fire(host);
        }
        if actions.remove_wither {
            game::remove_effect(host, living, "minecraft:wither");
        }
        if actions.grant_dolphins_grace {
            game::add_effect(
                host,
                living,
                "minecraft:dolphins_grace",
                rules::LEGGINGS_DOLPHINS_GRACE_TICKS,
                0,
            );
        }
        if actions.lift_out_of_lava
            && let Some([x, y, z]) = entity.position(&*host)
        {
            let _ = entity.teleport_to(host, [x, y + rules::LAVA_BOOTS_LIFT_Y, z], None);
        }
    }
}

/// Attached to `allthemodium:teleport_pad`.
struct TeleportPadPart;

#[mod_api::horizon_part]
impl BlockPart for TeleportPadPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let uuid = event.click.player;
        let player = host.player(uuid)?;
        let entity = player.entity();
        let living = host.living(entity)?;

        let sneaking = entity.is_shift_key_down(&*host).unwrap_or(false);
        let main_empty = game::is_slot_empty(&*host, living, EquipmentSlot::MainHand);
        let off_empty = game::is_slot_empty(&*host, living, EquipmentSlot::OffHand);

        if !rules::should_teleport_pad(sneaking, main_empty, off_empty) {
            game::tell(
                host,
                uuid,
                "Teleport Pad: Sneak + right-click with both hands empty to teleport.",
            );
            return Some(InteractionResult::Pass);
        }

        let current_dim = host.dimension();
        let Some(target_dim) = rules::teleport_partner(current_dim) else {
            game::tell(
                host,
                uuid,
                format!("Teleport Pad has no destination configured for {current_dim}."),
            );
            return Some(InteractionResult::Fail);
        };

        let pos = event.click.pos;
        let dest = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 1.0, f64::from(pos[2]) + 0.5];
        if entity.teleport_to_level(host, target_dim, dest, None) {
            game::tell(host, uuid, format!("Teleported to {target_dim}."));
            Some(InteractionResult::Success)
        } else {
            game::tell(
                host,
                uuid,
                format!(
                    "Target dimension {target_dim} is not available in this Horizon build (custom chunk generator gap)."
                ),
            );
            Some(InteractionResult::Fail)
        }
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let spawned = game::state_prop_eq(&*host, event.state, "spawned", "true");
        if !rules::can_harvest_teleport_pad(spawned) {
            let is_creative = host
                .player(event.player)
                .and_then(|p| p.is_creative(&*host))
                .unwrap_or(false);
            if !is_creative {
                return Some(false);
            }
        }
        None
    }
}

/// Attached to all 5 Allthemodium/Vibranium/Unobtainium ore blocks.
/// Enforces player-mineable-only (no empty-hand break; explosions/pistons blocked via data).
struct OrePart;

#[mod_api::horizon_part]
impl BlockPart for OrePart {
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let Some(player) = host.player(event.player) else {
            return Some(false);
        };
        let is_creative = player.is_creative(&*host).unwrap_or(false);
        let has_item = host
            .living(player.entity())
            .is_some_and(|l| !game::is_slot_empty(&*host, l, EquipmentSlot::MainHand));

        if !rules::can_break_ore(is_creative, false, has_item) {
            game::tell(
                host,
                event.player,
                "This ore requires a proper pickaxe (player-mineable only).",
            );
            return Some(false);
        }
        None
    }
}

/// Attached to `allthemodium:soul_lava`.
struct SoulLavaPart;

#[mod_api::horizon_part]
impl BlockPart for SoulLavaPart {
    fn entity_inside(&self, _level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        event.effects.run_after(
            InsideEffect::FireIgnite,
            EntityWrite::SetFireTicks(rules::SOUL_LAVA_FIRE_TICKS),
        );
    }
}

/// Apply incoming damage reduction / cancellation from cached equipped ATM armor.
fn apply_incoming_damage(state: &State, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    if event.entity < 0 {
        return Flow::Continue;
    }
    let equipped = state.armor_for(event.entity as u32);
    match rules::evaluate_armor_damage(equipped, event.source.damage_type) {
        DamageDecision::Cancel
        | DamageDecision::CancelAndRefillAir
        | DamageDecision::CancelAndClearFire => {
            event.container.set_new_damage(0.0);
            Flow::Cancel
        }
        DamageDecision::Scale(factor) => {
            let _ = event.container.scale_original(factor);
            Flow::Continue
        }
        DamageDecision::Unchanged => Flow::Continue,
    }
}

/// Enforce full-immunity cancellation in `living_damage_pre` without re-applying magic scaling.
fn apply_damage_pre(state: &State, event: &mut LivingDamagePreEvent<'_>) {
    if event.entity < 0 {
        return;
    }
    let equipped = state.armor_for(event.entity as u32);
    // Magic damage scaling is applied once in `living_incoming_damage` via `scale_original`;
    // only enforce full-immunity cancellation here as a backstop so scaling is never squared.
    if matches!(
        rules::evaluate_armor_damage(equipped, event.source.damage_type),
        DamageDecision::Cancel
            | DamageDecision::CancelAndRefillAir
            | DamageDecision::CancelAndClearFire
    ) {
        event.container.set_new_damage(0.0);
    }
}

/// Handle `/allthemodium ...` subcommands.
fn run_atm_command(raw_args: &[&str]) -> String {
    rules::format_command(raw_args)
}

#[mod_api::horizon_mod]
impl Hooks for Allthemodium {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        for &item_id in rules::ARMOR_ITEMS {
            if let Some((tier, piece)) = rules::parse_armor_item(item_id) {
                let key = r.item_key(item_id);
                r.item_part(
                    key,
                    ArmorPart {
                        state: self.state.clone(),
                        tier,
                        piece,
                    },
                );
            }
        }

        let pad_key = r.block_key("allthemodium:teleport_pad");
        r.block_part(pad_key, TeleportPadPart);

        for &ore_id in rules::ORE_BLOCKS {
            let key = r.block_key(ore_id);
            r.block_part(key, OrePart);
        }

        let soul_lava_key = r.block_key("allthemodium:soul_lava");
        r.block_part(soul_lava_key, SoulLavaPart);
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for &usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let raw_line = host.mod_command_raw();
        let reply = if let Some(ref line) = raw_line {
            let trimmed = line.trim().trim_start_matches('/');
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.first().copied() != Some("allthemodium") {
                return Flow::Continue;
            }
            run_atm_command(&parts[1..])
        } else {
            let lits: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
            if lits.first().copied() != Some("allthemodium") {
                return Flow::Continue;
            }
            run_atm_command(&lits[1..])
        };
        let _ = host.commands().feedback(Text::literal(reply));
        Flow::Cancel
    }

    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let Some(player) = host.player(event.click.player) else {
            return Flow::Continue;
        };
        let Some(living) = host.living(player.entity()) else {
            return Flow::Continue;
        };
        let slot = match event.click.hand {
            Hand::Main => EquipmentSlot::MainHand,
            Hand::Off => EquipmentSlot::OffHand,
        };
        let Some(held_stack) = living.equipment(&*host, slot) else {
            return Flow::Continue;
        };
        let held_id = game::item_id(&*host, held_stack.item());
        if !held_id.ends_with("_axe") && !held_id.ends_with(":alloy_paxel") {
            return Flow::Continue;
        }
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        let pos = event.click.pos;
        let Some(old_state) = level.block_state(&*host, pos) else {
            return Flow::Continue;
        };
        let Some(bid) = game::block_id_of_state(&*host, old_state) else {
            return Flow::Continue;
        };
        let Some(stripped) = rules::stripped_log_id(&bid) else {
            return Flow::Continue;
        };
        if game::set_block_preserving_axis(host, pos, old_state, stripped) {
            *event.cancellation_result = InteractionResult::Success;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn living_incoming_damage(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        apply_incoming_damage(&self.state, event)
    }

    fn living_damage_pre(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingDamagePreEvent<'_>,
    ) {
        apply_damage_pre(&self.state, event);
    }

    fn living_fall(
        &self,
        _context: &dyn LoopContext,
        event: &mut LivingFallEvent<'_>,
    ) -> Flow {
        let equipped = self.state.armor_for(event.entity);
        if equipped.boots.is_some() {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn living_entity_use_item_finish(
        &self,
        host: HostSide<'_>,
        event: &mut LivingEntityUseItemFinishEvent<'_>,
    ) {
        let HostSide::Server(host) = host else {
            return;
        };
        let item_id = game::item_id(&*host, event.stack.item());
        let Some(food) = rules::food_spec(item_id) else {
            return;
        };
        let living = event
            .entity
            .and_then(|id| if id >= 0 { host.entity(id as u32) } else { None })
            .and_then(|e| host.living(e))
            .or_else(|| host.acting_player().and_then(|p| host.living(p.entity())));
        let Some(living) = living else {
            return;
        };
        for eff in food.effects {
            game::add_effect(host, living, eff.effect_id, eff.duration_ticks, eff.amplifier);
        }
    }

    fn item_durability_cancel(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ItemDurabilityCancelEvent<'_>,
    ) -> Flow {
        let id = game::item_id(&*host, event.stack.item());
        if rules::is_indestructible_item(id) {
            event.amount = 0;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn armor_hurt(&self, host: &mut dyn ServerHost, event: &mut ArmorHurtEvent<'_>) -> Flow {
        let mut any_remaining = false;
        for entry in event.entries.iter_mut() {
            let id = game::item_id(&*host, entry.stack.item());
            if rules::parse_armor_item(id).is_some() {
                entry.new_damage = 0.0;
            } else if entry.new_damage > 0.0 {
                any_remaining = true;
            }
        }
        if !any_remaining && !event.entries.is_empty() {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let Some(bid) = game::block_id_of_state(&*host, event.state) else {
            return Flow::Continue;
        };
        if !rules::is_atm_ore(&bid) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Cancel;
        };
        let is_creative = player.is_creative(&*host).unwrap_or(false);
        let has_item = host
            .living(player.entity())
            .is_some_and(|l| !game::is_slot_empty(&*host, l, EquipmentSlot::MainHand));
        if !rules::can_break_ore(is_creative, false, has_item) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_and_exposes_commands_on_fake_host() {
        let entries = vec![ModEntry::new("allthemodium", Box::new(Allthemodium::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut commands = Vec::new();
            let mut ev = RegisterCommandsEvent {
                commands: &mut commands,
            };
            Allthemodium::default().register_commands(&mut host, &mut ev);
            assert_eq!(commands.len(), COMMANDS.len());
            assert!(rules::is_valid_id("allthemodium"));
        });
    }

    #[test]
    fn armor_cache_drives_damage_and_fall_hooks() {
        let m = Allthemodium::default();
        m.state.set_armor_piece(42, ArmorPiece::Boots, Some(rules::Tier::Allthemodium));
        m.state.set_armor_piece(42, ArmorPiece::Chestplate, Some(rules::Tier::Unobtainium));
        m.state.set_armor_piece(42, ArmorPiece::Helmet, Some(rules::Tier::Vibranium));

        assert_eq!(
            m.state.armor_for(42),
            EquippedAtmArmor {
                helmet: Some(rules::Tier::Vibranium),
                chestplate: Some(rules::Tier::Unobtainium),
                leggings: None,
                boots: Some(rules::Tier::Allthemodium),
            }
        );

        let src_magic = HurtSource {
            damage_type: "minecraft:magic",
            causing: 0,
            direct: 0,
            position: None,
        };
        let victim = Victim {
            position: [0.0; 3],
            view: [0.0, 0.0, 1.0],
        };
        let mut dc = DamageContainer::new(100.0);
        let mut ev = LivingIncomingDamageEvent {
            entity: 42,
            kind: "minecraft:player",
            source: &src_magic,
            victim: &victim,
            weapon: None,
            container: &mut dc,
            cancelled: false,
        };
        assert!(matches!(apply_incoming_damage(&m.state, &mut ev), Flow::Continue));
        assert!((ev.container.new_damage() - 10.0).abs() < 1e-4);
        // Calling living_damage_pre on the same hit must NOT square the magic multiplier (stay 10.0, not 1.0).
        let mut pre_ev = LivingDamagePreEvent {
            entity: 42,
            kind: "minecraft:player",
            source: &src_magic,
            container: &mut dc,
        };
        apply_damage_pre(&m.state, &mut pre_ev);
        assert!((pre_ev.container.new_damage() - 10.0).abs() < 1e-4);

        let src_void = HurtSource {
            damage_type: "minecraft:out_of_world",
            causing: 0,
            direct: 0,
            position: None,
        };
        let mut dc2 = DamageContainer::new(50.0);
        let mut ev2 = LivingIncomingDamageEvent {
            entity: 42,
            kind: "minecraft:player",
            source: &src_void,
            victim: &victim,
            weapon: None,
            container: &mut dc2,
            cancelled: false,
        };
        assert!(matches!(apply_incoming_damage(&m.state, &mut ev2), Flow::Cancel));
        assert_eq!(ev2.container.new_damage(), 0.0);

        let src_drown = HurtSource {
            damage_type: "minecraft:drown",
            causing: 0,
            direct: 0,
            position: None,
        };
        let mut dc3 = DamageContainer::new(2.0);
        let mut ev3 = LivingIncomingDamageEvent {
            entity: 42,
            kind: "minecraft:player",
            source: &src_drown,
            victim: &victim,
            weapon: None,
            container: &mut dc3,
            cancelled: false,
        };
        assert!(matches!(apply_incoming_damage(&m.state, &mut ev3), Flow::Cancel));
        assert_eq!(ev3.container.new_damage(), 0.0);

        // Removing all pieces clears cache entry cleanly.
        m.state.set_armor_snapshot(42, EquippedAtmArmor::default());
        assert_eq!(m.state.armor_for(42), EquippedAtmArmor::default());
    }

    #[test]
    fn command_formatter_covers_all_subcommands() {
        assert!(run_atm_command(&[]).contains("Allthemodium"));
        assert!(run_atm_command(&["info"]).contains("Piglich boss"));
        assert!(run_atm_command(&["ores"]).contains("Vibranium"));
        assert!(run_atm_command(&["armor"]).contains("Helmet"));
        assert!(run_atm_command(&["dimensions"]).contains("allthemodium:the_other"));
        assert!(run_atm_command(&["tier", "vibranium"]).contains("total 32"));
        assert!(run_atm_command(&["unknown"]).contains("Usage:"));
    }
}
