use mod_api::{ActiveEffect, Host, ItemPart, ItemStack, ServerHost, Tag};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

#[derive(Clone, Copy)]
pub struct Sting {
    variant: Variant,
    ticks: i32,
}

#[derive(Clone, Copy)]
enum Variant {
    Dark,
    Earth,
    Fire,
    Frost,
    Undead,
}

pub fn is_mattock(id: &str) -> bool {
    matches!(
        id.strip_prefix("mocreatures_horizon:"),
        Some("ancient_silver_mattock" | "shark_mattock" | "dark_scorpion_mattock"
            | "earth_scorpion_mattock" | "fire_scorpion_mattock" | "frost_scorpion_mattock"
            | "undead_scorpion_mattock"),
    )
}

fn enchantment_level(host: &dyn Host, stack: &ItemStack, id: &str) -> i32 {
    let Some(nbt) = stack.to_nbt(host) else { return 0; };
    let Some(Tag::Compound(components)) = nbt.get(&"components".into()) else { return 0; };
    let Some(Tag::Compound(enchantments)) = components.get(&"minecraft:enchantments".into()) else { return 0; };
    match enchantments.get(&id.into()) {
        Some(Tag::Int(level)) => (*level).clamp(0, 255),
        Some(Tag::Byte(level)) => i32::from(*level).max(0),
        _ => 0,
    }
}

pub fn sting(host: &dyn Host, stack: &ItemStack) -> Option<Sting> {
    let item = stack.item().id(host);
    let name = item.strip_prefix("mocreatures_horizon:")?;
    let (family, tool) = name.split_once("_scorpion_")?;
    let variant = match family {
        "cave" if tool == "sting" => Variant::Dark,
        "dirt" if tool == "sting" => Variant::Earth,
        "dark" if tool != "sting" => Variant::Dark,
        "earth" if tool != "sting" => Variant::Earth,
        "fire" => Variant::Fire,
        "frost" => Variant::Frost,
        "undead" => Variant::Undead,
        _ => return None,
    };
    let mut ticks = match tool {
        "sword" => 160,
        "axe" | "mattock" => 200,
        "sting" => 300,
        _ => return None,
    };
    if matches!(tool, "axe" | "sting") {
        ticks += match variant {
            Variant::Earth => 5 * enchantment_level(host, stack, "mod_lavacow:poisonous"),
            Variant::Fire => 100 * enchantment_level(host, stack, "minecraft:fire_aspect"),
            _ => 0,
        };
    }
    Some(Sting { variant, ticks })
}

pub fn apply(host: &mut dyn ServerHost, target: u32, hit: Sting) {
    let Some(body) = host.entity(target) else { return; };
    let Some(living) = host.living(body) else { return; };
    if living.alive(host) != Some(true) {
        return;
    }
    let player = body.kind(host).is_some_and(|kind| kind.id(host) == "minecraft:player");
    let (effect, amplifier) = match hit.variant {
        Variant::Dark if player => ("minecraft:nausea", 0),
        Variant::Dark => ("minecraft:weakness", 0),
        Variant::Earth => ("minecraft:poison", 1),
        Variant::Frost => ("minecraft:slowness", 0),
        Variant::Undead if player => ("minecraft:blindness", 0),
        Variant::Undead => ("minecraft:wither", 0),
        Variant::Fire => {
            if body.fire_immune(host) != Some(true) && body.fire_ticks(host).unwrap_or(0) < hit.ticks {
                let _ = body.set_remaining_fire_ticks(host, hit.ticks);
            }
            return;
        }
    };
    if let Some(effect) = host.effect_key(effect) {
        let _ = living.add_effect(host, &ActiveEffect::new(effect, hit.ticks, amplifier, false, true, true));
    }
}


pub fn register(registrar: &mut dyn mod_api::Registrar, disabled: Arc<AtomicBool>) {
    for (family, stinger) in [("dark", "cave"), ("earth", "dirt"), ("fire", "fire"), ("frost", "frost"), ("undead", "undead")] {
        for tool in ["sword", "axe", "mattock"] {
            let key = registrar.item_key(&format!("mocreatures_horizon:{family}_scorpion_{tool}"));
            registrar.item_part(key, ScorpionWeapon(disabled.clone()));
        }
        let key = registrar.item_key(&format!("mocreatures_horizon:{stinger}_scorpion_sting"));
        registrar.item_part(key, ScorpionWeapon(disabled.clone()));
    }
}

struct ScorpionWeapon(Arc<AtomicBool>);

#[mod_api::horizon_part]
impl mod_api::ItemPart for ScorpionWeapon {
    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut mod_api::HurtEnemyEvent<'_>) {
        if !self.0.load(Ordering::Relaxed) && let Some(hit) = sting(host, event.stack) {
            apply(host, event.entity as u32, hit);
        }
    }
}
