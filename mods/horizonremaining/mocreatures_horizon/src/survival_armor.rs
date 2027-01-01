use mod_api::{ActiveEffect, ConfigFile, ConfigKind, EquipmentSlot, PlayerRef, ServerHost};

pub const MOD_ID: &str = "mocreatures_horizon";
pub const CONFIG_FILE: &str = "mocreatures_horizon-server.toml";
pub const DEFAULT_CONFIG: &str =
    "# Apply bonuses when all four pieces of a Scorpion armor set are equipped.\narmor_set_effects = true\n\n# Apply on-hit effects from Scorpion weapons.\nweapon_effects = true\n";

const SETS: [(&str, &str, i32); 5] = [
    ("dark_scorpion", "minecraft:night_vision", 0),
    ("earth_scorpion", "minecraft:speed", 1),
    ("fire_scorpion", "minecraft:fire_resistance", 0),
    ("frost_scorpion", "minecraft:resistance", 0),
    ("undead_scorpion", "minecraft:strength", 0),
];

pub fn configured_disabled(config: &ConfigFile, setting: &str) -> Option<bool> {
    if config.mod_id != MOD_ID || config.kind != ConfigKind::Server || config.file != CONFIG_FILE {
        return None;
    }
    let enabled = config
        .text
        .lines()
        .filter_map(|line| line.split('#').next()?.split_once('='))
        .find_map(|(key, value)| {
            (key.trim() == setting).then(|| value.trim().parse::<bool>().ok()).flatten()
        })
        .unwrap_or(true);
    Some(!enabled)
}

pub fn refresh_bonus(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(living) = host.living(player.entity()) else { return; };
    let Some(helmet) = living.equipment(host, EquipmentSlot::Head) else { return; };
    let helmet_id = helmet.item().id(host);
    let Some(family) = helmet_id.strip_prefix("mocreatures_horizon:").and_then(|name| name.strip_suffix("_helmet")) else {
        return;
    };
    let Some((_, effect, amplifier)) = SETS.iter().find(|(set, _, _)| *set == family) else { return; };
    if living.health(host).is_none_or(|health| health <= 0.0) {
        return;
    }

    let matching_set = [
        (EquipmentSlot::Chest, "_chestplate"),
        (EquipmentSlot::Legs, "_leggings"),
        (EquipmentSlot::Feet, "_boots"),
    ].into_iter().all(|(slot, suffix)| {
        living.equipment(host, slot).is_some_and(|stack| {
            let name = stack.item().id(host);
            name.strip_prefix("mocreatures_horizon:")
                .and_then(|name| name.strip_suffix(suffix)) == Some(family)
        })
    });
    if matching_set && let Some(effect) = host.effect_key(effect) {
        // The short duration lets the bonus expire naturally when a piece comes off,
        // allowing Horizon to preserve any overlapping potion effects.
        let _ = living.add_effect(host, &ActiveEffect::new(effect, 2, *amplifier, true, false, false));
    }
}
