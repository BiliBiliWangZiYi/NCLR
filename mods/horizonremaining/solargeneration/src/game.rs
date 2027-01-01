//! Thin helpers bridging SolarGeneration rules and Horizon host traits.

use crate::rules::{self, SolarPanelLevel};
use mod_api::*;

/// Raw NBT access helper for reading/writing `minecraft:custom_data` on stacks.
pub struct Nbt(pub &'static str);

impl Component for Nbt {
    type Value = Tag;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Read an `i32` NBT field from a compound, accepting `Int` or `Long` safely.
pub fn read_u32(nbt: &Compound, key: &str) -> u32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => (*v).max(0) as u32,
        Some(Tag::Long(v)) => (*v).clamp(0, u32::MAX as i64) as u32,
        _ => 0,
    }
}

/// Read the stored energy from an `ItemStack`'s `minecraft:custom_data`.
pub fn read_item_energy(stack: &ItemStack, capacity: u32) -> u32 {
    let Some(Tag::Compound(custom)) = stack.get(&Nbt("minecraft:custom_data")) else {
        return 0;
    };
    read_u32(&custom, rules::ITEM_ENERGY_KEY).min(capacity)
}

/// Write stored energy into an `ItemStack`'s `minecraft:custom_data`, preserving other keys.
pub fn write_item_energy(stack: &mut ItemStack, energy: u32, capacity: u32) {
    let mut custom = match stack.get(&Nbt("minecraft:custom_data")) {
        Some(Tag::Compound(c)) => c,
        _ => Compound::new(),
    };
    custom.insert(
        rules::ITEM_ENERGY_KEY.into(),
        Tag::Int(energy.min(capacity).min(i32::MAX as u32) as i32),
    );
    let _ = stack.set(&Nbt("minecraft:custom_data"), Tag::Compound(custom));
}

/// Build the `minecraft:custom_data` component tag carrying `energy` (for block entity drops).
pub fn energy_components_compound(energy: u32, capacity: u32) -> Compound {
    let mut custom = Compound::new();
    custom.insert(
        rules::ITEM_ENERGY_KEY.into(),
        Tag::Int(energy.min(capacity).min(i32::MAX as u32) as i32),
    );
    let mut components = Compound::new();
    components.insert("minecraft:custom_data".into(), Tag::Compound(custom));
    components
}

/// All non-UP export directions and their block offsets (`SolarPanelBlockEntity.sendEnergy`).
pub const EXPORT_DIRS: [(Direction, [i32; 3]); 5] = [
    (Direction::Down, [0, -1, 0]),
    (Direction::North, [0, 0, -1]),
    (Direction::South, [0, 0, 1]),
    (Direction::West, [-1, 0, 0]),
    (Direction::East, [1, 0, 0]),
];

/// Compute live generation (FE/t) for a panel or helmet at `pos` in `level`.
pub fn live_generation(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    tier: SolarPanelLevel,
) -> (u32, bool, i64, bool, bool) {
    let can_see_sky = level.can_see_sky_from_below_water(host, pos).unwrap_or(false);
    let day_time = level.day_time(host).unwrap_or(0);
    let is_raining = level.is_raining(host).unwrap_or(false);
    let is_thundering = level.is_thundering(host).unwrap_or(false);
    let produced = rules::current_energy_produced(tier, can_see_sky, day_time, is_raining, is_thundering);
    (produced, can_see_sky, day_time, is_raining, is_thundering)
}

/// Push energy from a solar panel block entity buffer into adjacent non-UP `ENERGY` receivers.
pub fn push_panel_energy(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    tier: SolarPanelLevel,
    battery: &mut rules::SolarPanelBattery,
) -> u32 {
    let mut total_sent = 0_u32;
    for (dir, [dx, dy, dz]) in EXPORT_DIRS {
        if battery.energy() == 0 {
            break;
        }
        let neighbor = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        let opposite = dir.opposite();
        let Some(target) = level.capability(host, &ENERGY, neighbor, Some(opposite)) else {
            continue;
        };
        let want = battery.energy().min(tier.max_transfer());
        if want == 0 {
            break;
        }
        let moved = host.transaction(|host, tx| {
            let accepted = target.insert(host, tx, want).min(want);
            Ok::<u32, ()>(accepted)
        });
        if let Ok(accepted) = moved
            && accepted > 0
        {
            battery.consume_power(accepted);
            total_sent += accepted;
        }
    }
    total_sent
}

/// Extract-only `ENERGY` capability adapter backed by a `SolarPanelBlockEntity`'s NBT `"energy"`.
pub struct PanelEnergyHandler {
    pub at: BlockSide,
    pub tier: SolarPanelLevel,
}

impl PanelEnergyHandler {
    fn read_energy(&self, host: &dyn Host) -> u32 {
        let Some(be) = host.block_entity(self.at.level, self.at.pos) else {
            return 0;
        };
        let Some(data) = be.data(host) else {
            return 0;
        };
        read_u32(&data, rules::ENERGY_NBT_KEY).min(self.tier.capacity())
    }

    fn write_energy(&self, host: &mut dyn ServerHost, energy: u32) {
        let Some(be) = host.block_entity(self.at.level, self.at.pos) else {
            return;
        };
        let mut patch = Compound::new();
        patch.insert(
            rules::ENERGY_NBT_KEY.into(),
            Tag::Int(energy.min(self.tier.capacity()).min(i32::MAX as u32) as i32),
        );
        let _ = be.merge_data(host, patch);
    }
}

impl EnergyHandler for PanelEnergyHandler {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.read_energy(host)
    }

    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        self.tier.capacity()
    }

    fn insert(&self, _host: &mut dyn ServerHost, _tx: &Transaction, _amount: u32) -> u32 {
        // Solar panels are extract-only externally (`super(capacity, 0, maxTransfer)`).
        0
    }

    fn extract(&self, host: &mut dyn ServerHost, _tx: &Transaction, amount: u32) -> u32 {
        let held = self.read_energy(host);
        let taken = amount.min(self.tier.max_transfer()).min(held);
        if taken > 0 {
            self.write_energy(host, held - taken);
        }
        taken
    }
}

/// `ITEM_ENERGY` capability adapter backed by `minecraft:custom_data.solargeneration:energy`.
pub struct HelmetEnergyHandler {
    pub place: ItemPlace,
    pub tier: SolarPanelLevel,
}

impl EnergyHandler for HelmetEnergyHandler {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        let Some(stack) = self.place.stack(host) else {
            return 0;
        };
        read_item_energy(&stack, self.tier.capacity())
    }

    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        self.tier.capacity()
    }

    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        let Some(mut stack) = self.place.stack(host) else {
            return 0;
        };
        let held = read_item_energy(&stack, self.tier.capacity());
        let room = self.tier.capacity().saturating_sub(held);
        let accepted = amount.min(self.tier.max_transfer()).min(room);
        if accepted > 0 {
            write_item_energy(&mut stack, held + accepted, self.tier.capacity());
            if self.place.exchange(host, tx, &ItemResource::of(&stack), 1) != 1 {
                return 0;
            }
        }
        accepted
    }

    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        let Some(mut stack) = self.place.stack(host) else {
            return 0;
        };
        let held = read_item_energy(&stack, self.tier.capacity());
        let taken = amount.min(self.tier.max_transfer()).min(held);
        if taken > 0 {
            write_item_energy(&mut stack, held - taken, self.tier.capacity());
            if self.place.exchange(host, tx, &ItemResource::of(&stack), 1) != 1 {
                return 0;
            }
        }
        taken
    }
}
