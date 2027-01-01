// SPDX-License-Identifier: GPL-3.0-or-later
use mod_api::*;
use std::{sync::Mutex, collections::HashMap};
pub static HEAL: Mutex<Option<HashMap<u32,f32>>> = Mutex::new(None);
#[derive(Default)]
pub struct Mod;
#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
 fn living_heal(&self,_context:&dyn mod_api::LoopContext,event:&mut mod_api::LivingHealEvent) -> mod_api::Flow {
  if !event.cancelled {
   let map=HEAL.lock().unwrap_or_else(|e|e.into_inner());
   if let Some(scale)=map.as_ref().and_then(|m|m.get(&event.entity)) {event.amount *= *scale;}
  }
  mod_api::Flow::Continue
 }

 // Horizon skips building these events if the SDK has no listener.
 // The support module handles the engine values before API conversion.
 fn screen_render_post(&self, _host: &dyn ClientHost, _event: &mut ScreenRenderPostEvent<'_>) {}
 fn living_incoming_damage(&self, _host: &mut dyn LevelRandomHost, _event: &mut LivingIncomingDamageEvent<'_>) -> Flow { Flow::Continue }
 fn loot_drops(&self, _host: &mut dyn ServerHost, _event: &mut LootDropsEvent<'_>) {}
 fn prepare_item_craft(&self, _host: &mut dyn ServerHost, _event: &mut PrepareItemCraftEvent<'_>) -> Option<mod_api::ItemStack> { None }
 fn anvil_update(&self, _host: HostSide<'_>, _event: &mut AnvilUpdateEvent<'_>) -> Flow { Flow::Continue }
 fn living_change_target(&self, _host: &dyn Host, _event: &mut LivingChangeTargetEvent<'_>) -> Flow { Flow::Continue }
 fn item_tooltip(&self, _host: &dyn ClientHost, _event: &mut ItemTooltipEvent<'_>) {}
 fn living_get_projectile(&self, _host: HostSide<'_>, _event: &mut LivingGetProjectileEvent<'_>) {}
}
