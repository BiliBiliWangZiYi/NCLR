//! Horizon port of Hardened Armadillos (`hardenedarmadillos`).
//!
//! Pure rules live in `rules.rs` (zero Horizon types); Horizon host glue lives here and in `game.rs`.
//!
//! Ported behaviors matching `hardenedarmadillos-1.21.1-0.2.0`:
//! 1. Disables periodic scute shedding (`minecraft:gameplay/armadillo_shed` cleared during
//!    `loot_table_load` and suppressed in `loot_drops`, so Horizon's `drop_gift_loot` returns
//!    false and skips the scute drop, sound, and game event).
//! 2. Disables brushing scutes off armadillos:
//!    - `BrushActionPart` (`ItemPart::can_perform_action` attached to `minecraft:brush`) denies
//!      the `brush_brush` ability checked by `Armadillo.mobInteract` on both server and client
//!      prediction — zero scute drops, zero brush sound, zero durability wear, without swallowing
//!      off-hand interactions or breaking archaeology. (Replaces the earlier `entity_interact`
//!      `InteractionResult::Fail`, which Horizon documents as falling through on entities.)
//!    - `dispenser_acts` fails (`1001`) when a dispenser fires `minecraft:brush` into a block
//!      containing an adult `minecraft:armadillo`, keeping the brush intact and undamaged.
//!    - `loot_table_load` clears `minecraft:brush/armadillo` and `loot_drops` suppresses it.
//! 3. Adds 1–3 bonus `minecraft:armadillo_scute` drops to `minecraft:entities/armadillo`
//!    (`loot_table_load` appends a uniform `[1, 3]` pool without replacing existing pools,
//!    matching `data/hardenedarmadillos/loot_modifiers/armadillo_scute.json`).
//! 4. Adds a clean-room `item_tooltip` note on `minecraft:armadillo_scute` using `TextStyle.color`
//!    (`#FFC864`) + `u32::MAX` (ARR_USE_JAR: does not copy upstream lang text).
//! 5. Adds `/hardenedarmadillos` and `/hardenedarmadillos info` status commands.

pub mod game;
pub mod rules;

use mod_api::*;

/// Item part attached to `minecraft:brush` that denies the `brush_brush` armadillo ability.
#[derive(Default)]
pub struct BrushActionPart;

#[mod_api::horizon_part]
impl ItemPart for BrushActionPart {
    fn can_perform_action(&self, _host: &dyn Host, event: &mut CanPerformActionEvent<'_>) {
        event.can_perform = rules::can_perform_brush_action(event.ability, event.can_perform);
    }
}

/// Hardened Armadillos mod hook handler.
#[derive(Default)]
pub struct Hardenedarmadillos;

#[mod_api::horizon_mod]
impl Hooks for Hardenedarmadillos {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let brush = r.item_key(rules::BRUSH_ITEM);
        r.item_part(brush, BrushActionPart);
    }

    fn loot_table_load(&self, _ctx: &dyn DataLoadContext, event: &mut LootTableLoadEvent<'_>) {
        game::mutate_loot_table(event.id, &mut *event.table);
    }

    fn loot_drops(&self, _host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        if rules::should_suppress_loot_drops(event.context.table) {
            event.drops.clear();
        }
    }

    fn dispenser_acts(
        &self,
        host: &mut dyn ServerHost,
        event: &mut DispenserActsEvent<'_>,
    ) -> Option<Dispensed> {
        let item = game::item_id(&*host, event.stack);
        if item != rules::BRUSH_ITEM {
            return None;
        }
        let has_adult =
            game::has_adult_armadillo_in_front(&*host, event.dimension, event.pos, event.facing);
        if rules::should_block_dispenser_brush(&item, has_adult) {
            Some((Some(event.stack.clone()), rules::DISPENSER_FAIL_EVENT))
        } else {
            None
        }
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        let id = game::item_id(host, &event.stack);
        if rules::should_add_scute_tooltip(&id) {
            game::apply_scute_tooltip(event.lines);
        }
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in rules::COMMAND_USAGES {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        match rules::command_response_words(&words) {
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
            None => Flow::Continue,
        }
    }
}
