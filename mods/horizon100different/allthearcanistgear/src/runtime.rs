//! All The Arcanist Gear — pure rules, no `mod_api` types and no I/O.
//!
//! Upstream (`ServerConfig.java`, `ArmorEvents.java`, `ArcanistArmorSet.java`)
//! defines one config per armour tier and gates each protection on the piece
//! worn in a *vanilla* equipment slot. Everything here is testable without a game.

pub const CONFIG_FILE: &str = "allthearcanistgear.conf";

/// The seven protection flags of one armour tier, in `ServerConfig.java`'s
/// `Capabilities` order. Field names are the config keys without the prefix.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub prevent_drowning: bool,
    pub prevent_kinetic: bool,
    pub prevent_fire: bool,
    pub prevent_dragons_breath: bool,
    pub prevent_wither: bool,
    pub prevent_levitation: bool,
    pub prevent_fall_damage: bool,
}

impl Capabilities {
    fn new(
        prevent_drowning: bool,
        prevent_kinetic: bool,
        prevent_fire: bool,
        prevent_dragons_breath: bool,
        prevent_wither: bool,
        prevent_levitation: bool,
        prevent_fall_damage: bool,
    ) -> Self {
        Self {
            prevent_drowning,
            prevent_kinetic,
            prevent_fire,
            prevent_dragons_breath,
            prevent_wither,
            prevent_levitation,
            prevent_fall_damage,
        }
    }

    fn from_flags(f: [bool; 7]) -> Self {
        Self::new(f[0], f[1], f[2], f[3], f[4], f[5], f[6])
    }

    fn flags(self) -> [bool; 7] {
        [
            self.prevent_drowning,
            self.prevent_kinetic,
            self.prevent_fire,
            self.prevent_dragons_breath,
            self.prevent_wither,
            self.prevent_levitation,
            self.prevent_fall_damage,
        ]
    }
}

/// The three armour tiers (`ServerConfig.java`'s three `ArmorSetConfig`s).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Allthemodium,
    Vibranium,
    Unobtainium,
}

impl Tier {
    pub const ALL: [Self; 3] = [Self::Allthemodium, Self::Vibranium, Self::Unobtainium];

    pub fn name(self) -> &'static str {
        match self {
            Self::Allthemodium => "allthemodium",
            Self::Vibranium => "vibranium",
            Self::Unobtainium => "unobtainium",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Allthemodium => 0,
            Self::Vibranium => 1,
            Self::Unobtainium => 2,
        }
    }

    fn parse(name: &str) -> Option<Self> {
        match name {
            "allthemodium" => Some(Self::Allthemodium),
            "vibranium" => Some(Self::Vibranium),
            "unobtainium" => Some(Self::Unobtainium),
            _ => None,
        }
    }

    /// The capabilities upstream declares in `ServerConfig.java`. `Capabilities`
    /// is `(drowning, kinetic, fire, dragon_breath, wither, levitation, fall)`.
    fn upstream_default(self) -> Capabilities {
        match self {
            Self::Allthemodium => Capabilities::new(true, true, true, false, false, false, true),
            Self::Vibranium => Capabilities::new(true, true, true, false, true, false, true),
            Self::Unobtainium => Capabilities::new(true, true, true, true, true, true, true),
        }
    }
}

/// The four vanilla equipment slots an arcanist piece can occupy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Head,
    Chest,
    Legs,
    Feet,
}

impl Slot {
    /// The inventory indices the game's equipment report uses (`EquipmentSlot`).
    fn from_inventory_index(index: u32) -> Option<Self> {
        match index {
            36 => Some(Self::Feet),
            37 => Some(Self::Legs),
            38 => Some(Self::Chest),
            39 => Some(Self::Head),
            _ => None,
        }
    }
}

/// `ArcanistArmorSet.java`: `<tier>_hat`, `_robes`, `_leggings`, `_boots`.
pub fn item_id(tier: Tier, slot: Slot) -> &'static str {
    match (tier, slot) {
        (Tier::Allthemodium, Slot::Head) => "allthearcanistgear:allthemodium_hat",
        (Tier::Allthemodium, Slot::Chest) => "allthearcanistgear:allthemodium_robes",
        (Tier::Allthemodium, Slot::Legs) => "allthearcanistgear:allthemodium_leggings",
        (Tier::Allthemodium, Slot::Feet) => "allthearcanistgear:allthemodium_boots",
        (Tier::Vibranium, Slot::Head) => "allthearcanistgear:vibranium_hat",
        (Tier::Vibranium, Slot::Chest) => "allthearcanistgear:vibranium_robes",
        (Tier::Vibranium, Slot::Legs) => "allthearcanistgear:vibranium_leggings",
        (Tier::Vibranium, Slot::Feet) => "allthearcanistgear:vibranium_boots",
        (Tier::Unobtainium, Slot::Head) => "allthearcanistgear:unobtainium_hat",
        (Tier::Unobtainium, Slot::Chest) => "allthearcanistgear:unobtainium_robes",
        (Tier::Unobtainium, Slot::Legs) => "allthearcanistgear:unobtainium_leggings",
        (Tier::Unobtainium, Slot::Feet) => "allthearcanistgear:unobtainium_boots",
    }
}

/// The tier of an item id, or `None` for any other stack (the port's own
/// conversion table from an SDK `ItemKey` back into these pure rules).
pub fn tier_of_item(id: &str) -> Option<(Tier, Slot)> {
    for tier in Tier::ALL {
        for slot in [Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet] {
            if id == item_id(tier, slot) {
                return Some((tier, slot));
            }
        }
    }
    None
}

/// `ArmorSetConfig.DefenseValues` from `ServerConfig.java` (record order:
/// `head, chest, legs, boots, toughness, knockbackResistance`).
///
/// The first four are per-slot `minecraft:armor` item-attribute modifiers;
/// `toughness` is the tier's `minecraft:armor_toughness` modifier on every
/// piece. Upstream's `knockbackResistance` is a `double` that is `0` for all
/// three tiers, so no knockback modifier is emitted (it skips zero values).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefenseValues {
    pub head: u32,
    pub chest: u32,
    pub legs: u32,
    pub boots: u32,
    pub toughness: u32,
    pub knockback_resistance: u32,
}

impl DefenseValues {
    /// The record's fields in declaration order, for table assertions.
    pub fn as_tuple(self) -> (u32, u32, u32, u32, u32, u32) {
        (
            self.head,
            self.chest,
            self.legs,
            self.boots,
            self.toughness,
            self.knockback_resistance,
        )
    }

    /// The per-piece `minecraft:armor` value for a vanilla equipment slot.
    pub fn armor(self, slot: Slot) -> u32 {
        match slot {
            Slot::Head => self.head,
            Slot::Chest => self.chest,
            Slot::Legs => self.legs,
            Slot::Feet => self.boots,
        }
    }

    /// The armor a full set of this tier contributes (the in-game oracle).
    pub fn set_armor(self) -> u32 {
        self.head + self.chest + self.legs + self.boots
    }
}

/// The three tiers' defence values, transcribed from upstream's `ServerConfig.java`
/// at commit `0c15d90b18b54f6ea11fe9c92636145f9e090e96`.
pub fn defense_values(tier: Tier) -> DefenseValues {
    match tier {
        Tier::Allthemodium => DefenseValues {
            head: 4,
            chest: 9,
            legs: 7,
            boots: 4,
            toughness: 4,
            knockback_resistance: 0,
        },
        Tier::Vibranium => DefenseValues {
            head: 6,
            chest: 11,
            legs: 9,
            boots: 6,
            toughness: 5,
            knockback_resistance: 0,
        },
        Tier::Unobtainium => DefenseValues {
            head: 8,
            chest: 13,
            legs: 11,
            boots: 8,
            toughness: 6,
            knockback_resistance: 0,
        },
    }
}

/// The flags for all three tiers, read from `config/allthearcanistgear.conf`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    tiers: [Capabilities; 3],
}

impl Settings {
    pub fn get(&self, tier: Tier) -> Capabilities {
        self.tiers[tier.index()]
    }

    pub fn get_mut(&mut self, tier: Tier) -> &mut Capabilities {
        &mut self.tiers[tier.index()]
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tiers: [
                Tier::Allthemodium.upstream_default(),
                Tier::Vibranium.upstream_default(),
                Tier::Unobtainium.upstream_default(),
            ],
        }
    }
}

const FLAG_NAMES: [&str; 7] = [
    "prevent_drowning",
    "prevent_kinetic",
    "prevent_fire",
    "prevent_dragons_breath",
    "prevent_wither",
    "prevent_levitation",
    "prevent_fall_damage",
];

/// Read `<tier>_<flag> = true|false` lines; anything unknown is ignored, which
/// keeps a config written by a newer version loadable.
pub fn parse_config(text: &str) -> Settings {
    let mut config = Settings::default();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim().eq_ignore_ascii_case("true");
        let Some((tier, flag)) = key.split_once('_') else {
            continue;
        };
        let (Some(tier), Some(index)) = (
            Tier::parse(tier),
            FLAG_NAMES.iter().position(|f| *f == flag),
        ) else {
            continue;
        };
        let mut flags = config.get(tier).flags();
        flags[index] = value;
        *config.get_mut(tier) = Capabilities::from_flags(flags);
    }
    config
}

/// Write the defaults in the same flat shape [`parse_config`] reads.
pub fn format_config(config: &Settings) -> String {
    let mut out = String::from("# All The Arcanist Gear — armour protection flags.\n");
    for tier in Tier::ALL {
        let flags = config.get(tier).flags();
        for (name, value) in FLAG_NAMES.iter().zip(flags) {
            out.push_str(&format!("{}_{} = {}\n", tier.name(), name, value));
        }
    }
    out
}

/// Which upstream protection a damage type asks for (`ArmorEvents.java`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageKind {
    Fall,
    Drowning,
    FlyIntoWall,
    Fire,
    DragonBreath,
    Wither,
    Other,
}

pub fn classify_damage(damage_type: &str) -> DamageKind {
    match damage_type {
        "minecraft:fall" => DamageKind::Fall,
        "minecraft:drown" => DamageKind::Drowning,
        "minecraft:fly_into_wall" => DamageKind::FlyIntoWall,
        // DamageTypeTags.IS_FIRE covers these vanilla damage types.
        "minecraft:in_fire"
        | "minecraft:on_fire"
        | "minecraft:hot_floor"
        | "minecraft:lava"
        | "minecraft:lightning_bolt" => DamageKind::Fire,
        "minecraft:dragon_breath" => DamageKind::DragonBreath,
        "minecraft:wither" => DamageKind::Wither,
        _ => DamageKind::Other,
    }
}

/// The pieces a player wears, keyed by the four vanilla armour slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loadout {
    head: Option<Tier>,
    chest: Option<Tier>,
    legs: Option<Tier>,
    feet: Option<Tier>,
}

impl Loadout {
    pub fn wear(&mut self, slot: Slot, tier: Tier) {
        *self.slot_mut(slot) = Some(tier);
    }

    pub fn wear_slot_index(&mut self, index: u32, tier: Option<Tier>) {
        if let Some(slot) = Slot::from_inventory_index(index) {
            *self.slot_mut(slot) = tier;
        }
    }

    pub fn at(&self, slot: Slot) -> Option<Tier> {
        match slot {
            Slot::Head => self.head,
            Slot::Chest => self.chest,
            Slot::Legs => self.legs,
            Slot::Feet => self.feet,
        }
    }

    fn slot_mut(&mut self, slot: Slot) -> &mut Option<Tier> {
        match slot {
            Slot::Head => &mut self.head,
            Slot::Chest => &mut self.chest,
            Slot::Legs => &mut self.legs,
            Slot::Feet => &mut self.feet,
        }
    }

    fn caps(&self, slot: Slot, config: &Settings) -> Option<Capabilities> {
        self.at(slot).map(|tier| config.get(tier))
    }
}

/// Upstream's fall protection: the boots' own `prevent_fall_damage` flag, at
/// `LivingFallEvent` rather than at the damage hook.
pub fn cancels_fall(loadout: &Loadout, config: &Settings) -> bool {
    loadout
        .caps(Slot::Feet, config)
        .is_some_and(|c| c.prevent_fall_damage)
}

/// Upstream's `ArmorEvents.onEntityHurt`: each damage type is gated on the
/// piece in one slot and that tier's flag. A fall is not a damage hit here.
pub fn cancels_damage(loadout: &Loadout, config: &Settings, damage_type: &str) -> bool {
    match classify_damage(damage_type) {
        // Upstream gates the drowning hit on `prevent_kinetic`
        // (`ArmorEvents.java:34`); `prevent_drowning` is defined in
        // `ArmorSetConfig` but never read as a gate there, so it is inert.
        DamageKind::Drowning => loadout
            .caps(Slot::Head, config)
            .is_some_and(|c| c.prevent_kinetic),
        DamageKind::FlyIntoWall => loadout
            .caps(Slot::Head, config)
            .is_some_and(|c| c.prevent_kinetic),
        DamageKind::Fire => loadout
            .caps(Slot::Chest, config)
            .is_some_and(|c| c.prevent_fire),
        DamageKind::DragonBreath => loadout
            .caps(Slot::Chest, config)
            .is_some_and(|c| c.prevent_dragons_breath),
        DamageKind::Wither => loadout
            .caps(Slot::Legs, config)
            .is_some_and(|c| c.prevent_wither),
        DamageKind::Fall | DamageKind::Other => false,
    }
}

/// Upstream's `ArmorEvents.onEffectApplied`: leggings deny wither and
/// levitation. Blindness/darkness belong to the Truesight perk (not ported).
pub fn denies_effect(loadout: &Loadout, config: &Settings, effect: &str) -> bool {
    match effect {
        "minecraft:wither" => loadout
            .caps(Slot::Legs, config)
            .is_some_and(|c| c.prevent_wither),
        "minecraft:levitation" => loadout
            .caps(Slot::Legs, config)
            .is_some_and(|c| c.prevent_levitation),
        _ => false,
    }
}

/// Upstream's `ArmorEvents.java:33-38` drowning branch in full: the hit is
/// cancelled **and** `entity.setAirSupply(entity.getMaxAirSupply())` restores
/// the lung. The hook that carries that is `living_breathe`, which decides the
/// same way the damage branch does — hat + `prevent_kinetic` — because
/// `prevent_drowning` is defined at `ArmorSetConfig.java:123` but referenced
/// nowhere in upstream's code, so it is inert there and left inert here.
///
/// The air logic hands us its own `consume`/`refill` for the tick; we replace
/// them only where `can_breathe` is false (the only state upstream's hook ever
/// sees, since it fires from the drowning path) and the hat denies drowning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Breathe {
    pub consume: i32,
    pub refill: i32,
}

/// The full lung after `refill` is applied: vanilla clamps at the maximum.
pub fn breathe_decision(
    loadout: &Loadout,
    config: &Settings,
    can_breathe: bool,
    air: i32,
    max_air: i32,
) -> Breathe {
    if can_breathe || !cancels_damage(loadout, config, "minecraft:drown") {
        return Breathe {
            consume: 0,
            refill: 0,
        };
    }
    Breathe {
        consume: 0,
        refill: (max_air - air).max(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defence_values_match_upstream_server_config() {
        // ServerConfig.java at 0c15d90b: DefenseValues(head, chest, legs,
        // boots, toughness, knockbackResistance). The four armour numbers are
        // per-slot `minecraft:armor` modifiers; toughness is per piece; the
        // upstream knockback resistance is 0 for every tier.
        let a = defense_values(Tier::Allthemodium);
        assert_eq!(a.as_tuple(), (4, 9, 7, 4, 4, 0));
        let v = defense_values(Tier::Vibranium);
        assert_eq!(v.as_tuple(), (6, 11, 9, 6, 5, 0));
        let u = defense_values(Tier::Unobtainium);
        assert_eq!(u.as_tuple(), (8, 13, 11, 8, 6, 0));

        // The full-set sums are what `/attribute @s minecraft:armor get`
        // must read for each worn tier.
        assert_eq!(a.set_armor(), 24);
        assert_eq!(v.set_armor(), 32);
        assert_eq!(u.set_armor(), 40);

        // `armor(slot)` follows the record's head/chest/legs/boots order.
        assert_eq!(a.armor(Slot::Head), 4);
        assert_eq!(a.armor(Slot::Chest), 9);
        assert_eq!(a.armor(Slot::Legs), 7);
        assert_eq!(a.armor(Slot::Feet), 4);
    }

    #[test]
    fn upstream_defaults_are_per_tier() {
        let c = Settings::default();
        // ServerConfig.java: Capabilities(drowning, kinetic, fire, dragon, wither,
        // levitation, fall).
        assert_eq!(
            c.get(Tier::Allthemodium),
            Capabilities::new(true, true, true, false, false, false, true)
        );
        assert_eq!(
            c.get(Tier::Vibranium),
            Capabilities::new(true, true, true, false, true, false, true)
        );
        assert_eq!(
            c.get(Tier::Unobtainium),
            Capabilities::new(true, true, true, true, true, true, true)
        );
    }

    #[test]
    fn config_round_trips_and_a_false_flag_is_honoured() {
        let c = Settings::default();
        let parsed = parse_config(&format_config(&c));
        assert_eq!(parsed, c, "the written config must parse back unchanged");

        let text = format!(
            "{}\nunobtainium_prevent_fall_damage = false\n",
            format_config(&c)
        );
        let parsed = parse_config(&text);
        assert!(!parsed.get(Tier::Unobtainium).prevent_fall_damage);
        assert!(
            parsed.get(Tier::Unobtainium).prevent_fire,
            "only one flag changes"
        );
        assert!(
            parsed.get(Tier::Vibranium).prevent_fall_damage,
            "other tiers unchanged"
        );
    }

    #[test]
    fn equipment_slot_indices_map_to_pieces() {
        let mut w = Loadout::default();
        w.wear_slot_index(36, Some(Tier::Vibranium));
        w.wear_slot_index(37, Some(Tier::Allthemodium));
        w.wear_slot_index(38, Some(Tier::Unobtainium));
        w.wear_slot_index(39, Some(Tier::Vibranium));
        assert_eq!(w.at(Slot::Feet), Some(Tier::Vibranium));
        assert_eq!(w.at(Slot::Legs), Some(Tier::Allthemodium));
        assert_eq!(w.at(Slot::Chest), Some(Tier::Unobtainium));
        assert_eq!(w.at(Slot::Head), Some(Tier::Vibranium));
        w.wear_slot_index(40, Some(Tier::Unobtainium)); // off hand is not armour
        w.wear_slot_index(36, None);
        assert_eq!(w.at(Slot::Feet), None);
        assert_eq!(w.at(Slot::Head), Some(Tier::Vibranium));
    }

    #[test]
    fn all_twelve_armour_ids_bind_to_their_tier_and_slot() {
        for tier in Tier::ALL {
            let ns = format!("allthearcanistgear:{}", tier.name());
            assert_eq!(item_id(tier, Slot::Head), format!("{ns}_hat"));
            assert_eq!(item_id(tier, Slot::Chest), format!("{ns}_robes"));
            assert_eq!(item_id(tier, Slot::Legs), format!("{ns}_leggings"));
            assert_eq!(item_id(tier, Slot::Feet), format!("{ns}_boots"));
        }
    }

    #[test]
    fn boots_cancel_a_fall_only_when_their_tier_enables_it() {
        let cfg = Settings::default();
        let mut w = Loadout::default();
        assert!(!cancels_fall(&w, &cfg), "bare feet do not cancel a fall");
        w.wear(Slot::Feet, Tier::Allthemodium);
        assert!(cancels_fall(&w, &cfg));
        let mut off = Settings::default();
        off.get_mut(Tier::Allthemodium).prevent_fall_damage = false;
        assert!(!cancels_fall(&w, &off), "the config flag is load-bearing");
    }

    #[test]
    fn damage_protections_match_upstream_armor_events() {
        let cfg = Settings::default();
        let mut w = Loadout::default();
        assert!(
            !cancels_damage(&w, &cfg, "minecraft:fall"),
            "fall is a fall hook, not a damage hook"
        );
        assert!(!cancels_damage(&w, &cfg, "minecraft:in_fire"));
        assert_eq!(classify_damage("minecraft:fall"), DamageKind::Fall);
        assert_eq!(classify_damage("minecraft:drown"), DamageKind::Drowning);
        assert_eq!(
            classify_damage("minecraft:fly_into_wall"),
            DamageKind::FlyIntoWall
        );
        assert_eq!(classify_damage("minecraft:in_fire"), DamageKind::Fire);
        assert_eq!(
            classify_damage("minecraft:dragon_breath"),
            DamageKind::DragonBreath
        );
        assert_eq!(classify_damage("minecraft:wither"), DamageKind::Wither);
        assert_eq!(classify_damage("minecraft:generic"), DamageKind::Other);

        // A hat cancels drowning (IS_DROWNING) and fly-into-wall.
        w.wear(Slot::Head, Tier::Allthemodium);
        assert!(cancels_damage(&w, &cfg, "minecraft:drown"));
        assert!(cancels_damage(&w, &cfg, "minecraft:fly_into_wall"));
        assert!(
            !cancels_damage(&w, &cfg, "minecraft:in_fire"),
            "the wrong slot does not protect"
        );
        let mut off = Settings::default();
        off.get_mut(Tier::Allthemodium).prevent_kinetic = false;
        off.get_mut(Tier::Allthemodium).prevent_drowning = false;
        assert!(!cancels_damage(&w, &off, "minecraft:drown"));
        assert!(!cancels_damage(&w, &off, "minecraft:fly_into_wall"));

        // Robes cancel fire, but an allthemodium set cannot cancel dragon breath.
        let mut w = Loadout::default();
        w.wear(Slot::Chest, Tier::Allthemodium);
        assert!(cancels_damage(&w, &cfg, "minecraft:in_fire"));
        assert!(!cancels_damage(&w, &cfg, "minecraft:dragon_breath"));
        w.wear(Slot::Chest, Tier::Unobtainium);
        assert!(cancels_damage(&w, &cfg, "minecraft:dragon_breath"));

        // Leggings cancel wither damage; the tier's flag decides.
        let mut w = Loadout::default();
        w.wear(Slot::Legs, Tier::Allthemodium);
        assert!(!cancels_damage(&w, &cfg, "minecraft:wither"));
        w.wear(Slot::Legs, Tier::Vibranium);
        assert!(cancels_damage(&w, &cfg, "minecraft:wither"));
    }

    #[test]
    fn effects_are_denied_by_the_matching_leggings_only() {
        let cfg = Settings::default();
        let mut w = Loadout::default();
        assert!(!denies_effect(&w, &cfg, "minecraft:wither"));
        assert!(!denies_effect(&w, &cfg, "minecraft:levitation"));
        // Blindness belongs to the Truesight perk (Curios), not the armour.
        w.wear(Slot::Legs, Tier::Unobtainium);
        assert!(!denies_effect(&w, &cfg, "minecraft:blindness"));
        assert!(denies_effect(&w, &cfg, "minecraft:wither"));
        assert!(denies_effect(&w, &cfg, "minecraft:levitation"));
        let mut w = Loadout::default();
        w.wear(Slot::Legs, Tier::Vibranium);
        assert!(denies_effect(&w, &cfg, "minecraft:wither"));
        assert!(
            !denies_effect(&w, &cfg, "minecraft:levitation"),
            "vibranium lacks levitation"
        );
        assert!(!denies_effect(&w, &cfg, "minecraft:darkness"));
    }

    #[test]
    fn the_hat_is_what_upstream_gates_drowning_on() {
        // ArmorEvents.java:34 gates the drowning hit on `EquipmentSlot.HEAD`
        // and `ArmorSetConfig::preventKinetic` — NOT on `prevent_drowning`,
        // and preferDrowning is defined at :123 but referenced nowhere in the
        // code, so the flag is inert upstream. The port follows the code.
        let cfg = Settings::default();
        let mut w = Loadout::default();
        w.wear(Slot::Head, Tier::Allthemodium);
        assert!(cancels_damage(&w, &cfg, "minecraft:drown"));

        let mut kinetic_off = Settings::default();
        kinetic_off.get_mut(Tier::Allthemodium).prevent_kinetic = false;
        assert!(
            !cancels_damage(&w, &kinetic_off, "minecraft:drown"),
            "the hat's kinetic flag is what gates drowning upstream"
        );

        let mut drowning_off = Settings::default();
        drowning_off.get_mut(Tier::Allthemodium).prevent_drowning = false;
        assert!(
            cancels_damage(&w, &drowning_off, "minecraft:drown"),
            "prevent_drowning is inert upstream, so clearing it changes nothing"
        );

        // Every tier ships both flags true, so no in-game tier can tell the two
        // rules apart; the difference is only observable through the config.
        for tier in Tier::ALL {
            let caps = cfg.get(tier);
            assert!(caps.prevent_kinetic && caps.prevent_drowning);
        }
    }

    #[test]
    fn the_air_supply_is_refilled_on_the_tick_drowning_is_cancelled() {
        // ArmorEvents.java:35-38: the drowning branch is
        // `entity.setAirSupply(entity.getMaxAirSupply()); event.setCanceled(true);`
        // Slice 1 cancelled the damage and recorded "no air-write helper" as a
        // deviation; the pin 11cd443 surface has `EntityRef::air_supply`,
        // `EntityRef::max_air_supply` and `EntityRef::set_air_supply`, so the
        // refill is expressible and the deviation is withdrawn.
        let cfg = Settings::default();
        let mut w = Loadout::default();
        w.wear(Slot::Head, Tier::Vibranium);

        // Underwater, air at 40 of a 300 maximum, a hat that denies drowning.
        assert_eq!(
            breathe_decision(&w, &cfg, false, 40, 300),
            Breathe {
                consume: 0,
                refill: 260
            },
            "a denying hat refills to the maximum, exactly as upstream's setAirSupply(max)"
        );
        // Already full: nothing to add, and nothing consumed.
        assert_eq!(
            breathe_decision(&w, &cfg, false, 300, 300),
            Breathe {
                consume: 0,
                refill: 0
            },
            "a full lung stays full instead of refilling past its maximum"
        );
        // Dolphins have 4800; the refill follows the entity's own maximum.
        assert_eq!(
            breathe_decision(&w, &cfg, false, 0, 4800),
            Breathe {
                consume: 0,
                refill: 4800
            }
        );
        // The air logic's own answer is left alone where it says the entity breathes.
        assert_eq!(
            breathe_decision(&w, &cfg, true, 40, 300),
            Breathe {
                consume: 0,
                refill: 0
            },
            "a breathing entity keeps vanilla's own refill, not ours"
        );
    }

    #[test]
    fn the_air_refill_needs_the_hat_and_its_kinetic_flag() {
        let cfg = Settings::default();
        let none = Loadout::default();
        assert_eq!(
            breathe_decision(&none, &cfg, false, 40, 300),
            Breathe {
                consume: 0,
                refill: 0
            },
            "bare head: vanilla's consume path is untouched"
        );

        let mut w = Loadout::default();
        w.wear(Slot::Chest, Tier::Unobtainium);
        assert_eq!(
            breathe_decision(&w, &cfg, false, 40, 300),
            Breathe {
                consume: 0,
                refill: 0
            },
            "the robes are not the hat"
        );

        let mut w = Loadout::default();
        w.wear(Slot::Head, Tier::Allthemodium);
        let mut off = Settings::default();
        off.get_mut(Tier::Allthemodium).prevent_kinetic = false;
        assert_eq!(
            breathe_decision(&w, &off, false, 40, 300),
            Breathe {
                consume: 0,
                refill: 0
            },
            "the config flag is load-bearing: clearing it stops the refill"
        );
    }

    #[test]
    fn a_dolphin_drying_out_is_not_refilled_underwater_breathing_logic() {
        // `can_breathe == false` is the only case upstream's setAirSupply sees:
        // its hook is the drowning *hit*, which only fires once the air is gone.
        // A player at 0 air on the drowning tick is the in-game case the e2e
        // drives; `consume` must not also drain the air we just restored.
        let cfg = Settings::default();
        let mut w = Loadout::default();
        w.wear(Slot::Head, Tier::Unobtainium);
        let d = breathe_decision(&w, &cfg, false, 0, 300);
        assert_eq!(
            d,
            Breathe {
                consume: 0,
                refill: 300
            }
        );
        assert!(
            d.consume == 0 && d.refill > 0,
            "a restored lung is neither drained nor refilled twice"
        );
    }
}
