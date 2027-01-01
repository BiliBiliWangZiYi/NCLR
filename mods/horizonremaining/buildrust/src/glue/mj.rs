//! The power a machine holds, kept apart from its state so that engines of any mod can add to it.

use bc::power::{self, Power};
use mod_api::{BlockEntityTypeKey, BlockSide, Compound, Registrar, ServerHost, Tag};
use rekkit_hooks::Game;
use rekkit_hooks::power::{MJ, MjReceiver, MjStore};

const STORED: &str = "mj";
const LOST_AT: &str = "mj_lost_at";
const SHUT: &str = "mj_shut";
/// The quarry takes power as it does while it builds its frame.
const FRAMING: &str = "mj_framing";

pub fn load(nbt: &Compound) -> Power {
    let stored = match nbt.get(&STORED.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        // A whole number, as a placed block's NBT (`mj:200`) comes in.
        Some(Tag::Int(mj)) => *mj as f32,
        _ => 0.0,
    };
    let lost_at = match nbt.get(&LOST_AT.into()) {
        Some(Tag::Long(at)) => *at,
        _ => 0,
    };
    Power { stored, lost_at }
}

pub fn store(nbt: &mut Compound, power: &Power) {
    nbt.insert(STORED.into(), Tag::Float(power.stored.to_bits()));
    nbt.insert(LOST_AT.into(), Tag::Long(power.lost_at));
}

pub fn framing(nbt: &mut Compound, framing: bool) {
    flag(nbt, FRAMING, framing);
}

/// Whether the machine takes nothing for now (its `getPowerProvider` is null).
pub fn shut(nbt: &mut Compound, shut: bool) {
    flag(nbt, SHUT, shut);
}

fn flag(nbt: &mut Compound, key: &str, on: bool) {
    if on {
        nbt.insert(key.into(), Tag::Byte(1));
    } else {
        nbt.remove(&key.into());
    }
}

struct Machine(BlockSide);

impl Machine {
    fn with<R>(
        &self,
        host: &mut dyn ServerHost,
        f: impl FnOnce(&power::Config, &mut Power) -> R,
    ) -> Option<R> {
        let mut game = Game::at(host, self.0.level);
        let config = power::config(&game.native_block(self.0.pos))?;
        game.native_with_mod_block_entity(self.0.pos, |entity| {
            if entity.nbt.contains_key(&SHUT.into()) {
                return None;
            }
            let mut power = load(&entity.nbt);
            let before = power;
            let framing = entity.nbt.contains_key(&FRAMING.into());
            let config = if framing { power::QUARRY_FRAME } else { config };
            let out = f(&config, &mut power);
            if power != before {
                store(&mut entity.nbt, &power);
            }
            Some(out)
        })?
    }
}

impl MjReceiver for Machine {
    fn store(&self, host: &mut dyn ServerHost) -> MjStore {
        let seen = self.with(host, |config, power| MjStore {
            stored: power.stored.into(),
            capacity: config.capacity.into(),
            min_in: config.min_in.into(),
            max_in: config.max_in.into(),
        });
        seen.unwrap_or_default()
    }

    fn receive(&self, host: &mut dyn ServerHost, mj: f64) {
        self.with(host, |config, power| power.receive(config, mj as f32));
    }
}

/// Lets engines and power pipes of any mod feed the blocks of `kind`.
pub fn receives(r: &mut dyn Registrar, kind: &BlockEntityTypeKey) {
    r.block_entity_capability(&MJ, kind, |host, at| {
        let block = Game::at(host, at.level).native_block(at.pos);
        power::config(&block)?;
        Some(Box::new(Machine(at)))
    });
}
