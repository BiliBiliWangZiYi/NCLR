use std::sync::Arc;

use crate::config::Config;
use mod_api::{self, DamageItemEvent, Flow, ItemPart, ItemStack, PlayerRef, Registrar, ServerHost};

const MATERIALS: [&str; 5] = ["stone", "iron", "gold", "diamond", "netherite"];
pub(crate) const TIERS: [(&str, i32, i32); 5] = [
    ("hammer", 1, 1),
    ("impact_hammer", 1, 3),
    ("reinforced_hammer", 2, 1),
    ("reinforced_impact_hammer", 2, 3),
    ("destructor_hammer", 2, 5),
];

pub(crate) fn hammer_tier(id: &str) -> Option<(i32, i32)> {
    let (material, tier) = id.strip_prefix("horizon_hammers:")?.split_once('_')?;
    if !MATERIALS.contains(&material) {
        return None;
    }
    TIERS.iter().find_map(|&(name, radius, depth)| (name == tier).then_some((radius, depth)))
}

pub(crate) fn held(host: &dyn ServerHost, player: PlayerRef, slot: usize) -> Option<ItemStack> {
    player.inventory_slots(host)?.into_iter()
        .find_map(|(index, stack)| (index as usize == slot).then_some(stack))
}

pub(crate) fn wear_available(host: &dyn ServerHost, tool: &ItemStack, allow_breaking: bool) -> u32 {
    let patch = tool.components().map(|components| components.as_nbt());
    if let Some(patch) = patch
        && (patch.get(&"!minecraft:max_damage".into()).is_some()
            || patch.get(&"!minecraft:damage".into()).is_some())
    {
        return 0;
    }
    let maximum = match patch.and_then(|patch| patch.get(&"minecraft:max_damage".into())) {
        Some(mod_api::Tag::Int(maximum)) => u32::try_from(*maximum).ok(),
        Some(_) => None,
        None => host.max_damage(tool.item()),
    };
    maximum.unwrap_or(0).saturating_sub(tool.damage()).saturating_sub(u32::from(!allow_breaking))
}

struct HammerWear(Arc<Config>);

#[mod_api::__subscriptions]
impl ItemPart for HammerWear {
    fn damage_item(&self, host: &mut dyn ServerHost, event: &mut DamageItemEvent<'_>) -> Flow {
        if self.0.allow_breaking() {
            return Flow::Continue;
        }
        event.amount = event.amount.min(wear_available(host, event.stack, false) as i32);
        Flow::Continue
    }
}

pub(crate) fn register(registrar: &mut dyn Registrar, config: &Arc<Config>) {
    for material in MATERIALS {
        for (tier, _, _) in TIERS {
            let item = registrar.item_key(&format!("horizon_hammers:{material}_{tier}"));
            registrar.item_part(item, HammerWear(Arc::clone(config)));
        }
    }
}
