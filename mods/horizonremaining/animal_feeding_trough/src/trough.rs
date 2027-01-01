//! The trough itself: its block, what it holds and its window.
use mod_api::*;

use crate::{animals, feeding};

const EXPERIENCE: &str = "StoredExp";
const SIGNAL: &str = "Signal";
const GRAY: u32 = 0xFF40_4040;

pub struct Trough;
pub struct TroughMenu;

fn int(data: &Compound, key: &str) -> i32 { match data.get(&key.into()) { Some(Tag::Int(value)) => *value, _ => 0 } }

#[mod_api::horizon_part]
impl BlockPart for Trough {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let wet = event.fluid.source && level.block_state_id("minecraft:water").and_then(|water| level.state_fluid_state(water)).is_some_and(|water| water.fluid == event.fluid.fluid);
        level.state_with_property(event.state, "waterlogged", if wet { "true" } else { "false" }).map(Some)
    }

    /// Sneaking with an empty hand gives the experience the trough gathered.
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let player = host.player(event.click.player)?;
        if player.is_secondary_use_active(&*host) != Some(true) || event.click.stack.is_some() { return None; }
        let level = player.level(&*host)?;
        let entity = host.block_entity(level, event.click.pos)?;
        let stored = int(&entity.data(&*host)?, EXPERIENCE);
        if stored > 0 {
            let _ = entity.merge_data(host, Compound::from([(EXPERIENCE.into(), Tag::Int(0))]));
            let [x, y, z] = player.entity().position(&*host)?;
            level.award_experience(host, x, y + 0.5, z, stored as u32);
        }
        Some(InteractionResult::SuccessServer)
    }

    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) { event.output = true; }
    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let _ = level;
        event.output = 0;
    }
}

/// The experience lying around the trough, taken away. With a player near it stays for the player.
fn gather(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> i32 {
    let at = pos.map(f64::from);
    let dimension = host.dimension().to_owned();
    let orbs = host.experience_orbs(&dimension, at.map(|axis| axis - 2.0), at.map(|axis| axis + 2.0));
    if orbs.is_empty() { return 0; }
    let near = |[x, y, z]: [f64; 3]| (x - at[0]).abs() < 5.3 && (z - at[2]).abs() < 5.3 && (-3.8..2.0).contains(&(y - at[1]));
    if level.online_players(&*host).unwrap_or_default().into_iter().any(|player| player.entity().position(&*host).is_some_and(near)) { return 0; }
    let mut sum = 0_i32;
    for orb in orbs {
        if host.entity(orb.id).is_some_and(|entity| entity.discard(host)) { sum = sum.saturating_add(orb.value.max(0).saturating_mul(orb.count as i32)); }
    }
    sum
}

#[mod_api::horizon_part]
impl BlockEntityPart for Trough {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) { event.ticks = true; }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else { return };
        let Some(state) = level.block_state(&*host, event.pos) else { return };
        let stack = event.entity.items.first().cloned().flatten();
        let (item, count) = (stack.as_ref().map(ItemStack::item), stack.as_ref().map_or(0, ItemStack::count));
        let time = level.game_time(&*host).unwrap_or(0);

        let look = animals::level(count).to_string();
        if state.property(&host.block_states(), "level") != Ok(Some(look.as_str())) && let Ok(new) = state.with(&host.block_states(), "level", &look) {
            let _ = level.set_block(host, event.pos, new, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
        }
        let signal = animals::signal(count, item.and_then(|item| host.max_stack_size(item)).unwrap_or(64));
        if signal != int(&event.entity.nbt, SIGNAL) {
            event.entity.nbt.insert(SIGNAL.into(), Tag::Int(signal));
            *event.reply = BlockEntityTickReply::Changed;
            // In its own tick a trough cannot be asked, so comparators look again after it.
            feeding::signal(level, event.pos);
        }
        if (time + i64::from(event.pos[0])) % 5 == 0 {
            let found = gather(host, level, event.pos);
            if found > 0 {
                let stored = int(&event.entity.nbt, EXPERIENCE).saturating_add(found);
                event.entity.nbt.insert(EXPERIENCE.into(), Tag::Int(stored));
                *event.reply = BlockEntityTickReply::Changed;
            }
        }
        let wet = state.property(&host.block_states(), "waterlogged") == Ok(Some("true"));
        feeding::stock(level, event.pos, stack, wet, time);
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> { Some(window()) }
    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) { draw(host, event.draw, event.origin); }
}

#[mod_api::horizon_part]
impl MenuPart for TroughMenu {
    fn menu_screen(&self, _: &dyn ClientHost, _: &mut MenuScreenEvent<'_>) -> Option<Screen> { Some(window()) }
}

fn window() -> Screen {
    Screen { width: 176.0, height: 166.0, inventory_x: 8.0, inventory_y: 84.0, own_labels: true, own_background: true, slots: vec![Some(mod_api::ScreenSlot { position: [80.0, 26.0], no_item_icon: None })], ..Default::default() }
}

fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, [x, y]: [f32; 2]) {
    let size = [176.0, 166.0];
    draw.sprite("animal_feeding_trough:gui/container/feeding_trough", [0.0, 0.0, size[0], size[1]], [x, y, size[0], size[1]], None);
    let title = host.screen_title().unwrap_or_default();
    let label = host.translate("container.inventory").unwrap_or_else(|| "Inventory".into());
    let middle = ((size[0] - draw.text_width(&title)) / 2.0).floor();
    draw.text(&title, [x + middle, y + 6.0], GRAY, false);
    draw.text(&label, [x + 8.0, y + 72.0], GRAY, false);
}
