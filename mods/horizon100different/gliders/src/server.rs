// SPDX-License-Identifier: GPL-3.0-or-later
// A port to Horizon of Gliders by Jeryn99 and contributors (https://github.com/Jeryn99/Gliders).

//! The server's half. It takes a client's word that its paraglider opened only while the player
//! wears a sound one, then wears the paraglider out, calls the lightning, and tells the level who
//! is gliding.

use crate::flight::{self, Dice, GliderFlags, Surroundings, TIERS, WearOutcome};
use crate::{GlideNotice, GlideRequest, SPACE_BIT, Shared, stack};
use mod_api::*;
use std::collections::HashMap;

/// One player who has opened a paraglider since they joined.
#[derive(Clone, Default)]
struct Pilot {
    player: Option<PlayerRef>,
    entity: u32,
    open: bool,
    seq: i32,
    /// What had been done to the paraglider when it was last looked at.
    flags: GliderFlags,
    space: bool,
    invisible: bool,
    /// Lightning hit a plain paraglider: it breaks on the player's next tick.
    zapped: bool,
    /// Ticks flown in the rain without a break.
    storm: u32,
    /// Lightning struck the copper upgrade. Lasts until the pilot lands or reaches water.
    charged: bool,
    raining: bool,
    /// Ticks since the paraglider opened, up to a few: one opened from the ground is still on it.
    since_open: u8,
    /// Their own tick count, for one whose entity doesn't give it.
    ticks: i32,
    beat: u32,
}

#[derive(Default)]
pub struct ServerState {
    pilots: HashMap<u128, Pilot>,
    dice: Dice,
}

impl ServerState {
    pub fn is_gliding(&self, player: u128) -> bool {
        self.pilots.get(&player).is_some_and(|pilot| pilot.open)
    }

    pub fn is_gliding_entity(&self, entity: u32) -> bool {
        self.pilots.values().any(|pilot| pilot.open && pilot.entity == entity)
    }

    /// Whether `entity` glides under a paraglider with the copper upgrade.
    pub fn is_copper_pilot(&self, entity: u32) -> bool {
        self.pilots
            .values()
            .any(|pilot| pilot.open && pilot.entity == entity && pilot.flags.copper)
    }

    pub fn forget(&mut self, player: u128) {
        self.pilots.remove(&player);
    }

    pub fn clear(&mut self) {
        self.pilots.clear();
    }
}

fn notice(pilot: &Pilot, glider: Option<(usize, GliderFlags)>) -> GlideNotice {
    let (tier, flags) = glider.unwrap_or_default();
    let space = if pilot.space { SPACE_BIT } else { 0 };
    GlideNotice {
        entity: VarInt(pilot.entity as i32),
        open: pilot.open,
        tier: VarInt(tier as i32),
        flags: VarInt(flags.bits() | space),
        charged: pilot.charged,
        raining: pilot.raining,
        invisible: pilot.invisible,
        seq: VarInt(pilot.seq),
    }
}

/// Tells everyone in `player`'s level, the player included.
fn tell(shared: &Shared, host: &mut dyn ServerHost, player: PlayerRef, notice: &GlideNotice) {
    let Some(token) = shared.to_client.get() else {
        return;
    };
    let Some(level) = player.level(&*host) else {
        return;
    };
    let _ = token.send_in_level(host, level, notice);
}

fn sound(host: &mut dyn ServerHost, player: PlayerRef, event: &str, pitch: f32) {
    let plain: &dyn Host = &*host;
    let (Some(level), Some(at)) = (player.level(plain), player.entity().position(plain)) else {
        return;
    };
    let _ = level.play_sound(host, event, at, SoundSource::Players, 1.0, pitch);
}

/// What the server can see of where `player` is. It can't see the client's fall or blocks.
fn surroundings(plain: &dyn Host, player: PlayerRef) -> Surroundings {
    let entity = player.entity();
    let living = plain.living(entity);
    Surroundings {
        grounded: entity.on_ground(plain).unwrap_or(false),
        in_water: entity.is_in_water(plain).unwrap_or(false)
            || entity.is_under_water(plain).unwrap_or(false)
            || entity.pose(plain) == Some("swimming"),
        fall_flying: living.and_then(|living| living.is_gliding(plain)).unwrap_or(false),
        flying: player.abilities(plain).is_some_and(|abilities| abilities.flying)
            || player.is_spectator(plain).unwrap_or(false),
        riding: entity.vehicle(plain).is_some(),
        climbing: living.and_then(|living| living.is_climbing(plain)).unwrap_or(false),
        ..Surroundings::default()
    }
}

pub fn on_request(
    shared: &Shared,
    request: GlideRequest,
    cx: &mut dyn IPayloadContext,
) -> Result<(), String> {
    let player = cx.player().map_err(|error| format!("{error:?}"))?;
    let host = cx.server_host().map_err(|error| format!("{error:?}"))?;
    let plain: &dyn Host = &*host;
    let entity = player.entity();
    let worn = stack::worn_stack(plain, player);
    let glider = worn.as_ref().map(|(tier, flags, _)| (*tier, *flags));
    let space = worn.as_ref().is_some_and(|(_, _, space)| *space);
    let around = surroundings(plain, player);
    // The client may open it standing by a campfire: the ground is only checked from its next tick.
    let open = request.open
        && glider.is_some_and(|(_, flags)| !flags.broken)
        && !around.in_water
        && !around.fall_flying
        && !around.riding
        && !around.climbing;
    let id = entity.id();
    let invisible = entity.is_invisible(plain).unwrap_or(false);
    let pilot = {
        let mut state = shared.server();
        let pilot = state.pilots.entry(player.uuid()).or_default();
        let kept = pilot.clone();
        *pilot = Pilot {
            player: Some(player),
            entity: id,
            open,
            seq: request.seq.0,
            flags: glider.map(|(_, flags)| flags).unwrap_or_default(),
            space,
            invisible,
            // Folding it in the air keeps the charge, as the original's does.
            charged: kept.charged,
            storm: if open { kept.storm } else { 0 },
            ticks: kept.ticks,
            ..Pilot::default()
        };
        pilot.clone()
    };
    if open {
        let event = if space { "gliders:space_deploy" } else { "gliders:glider_open" };
        sound(host, player, event, 1.0);
    }
    tell(shared, host, player, &notice(&pilot, glider));
    Ok(())
}

pub fn tick(shared: &Shared, host: &mut dyn ServerHost, player: PlayerRef) {
    let uuid = player.uuid();
    let found = shared.server().pilots.get(&uuid).filter(|pilot| pilot.open).cloned();
    let Some(mut pilot) = found else {
        return;
    };

    let plain: &dyn Host = &*host;
    let entity = player.entity();
    let living = plain.living(entity);
    let chest = living.and_then(|living| living.equipment(plain, EquipmentSlot::Chest));
    let worn = stack::worn_stack(plain, player);
    let glider = worn.as_ref().map(|(tier, flags, _)| (*tier, *flags));
    let position = entity.position(plain);
    let level = player.level(plain);
    pilot.player = Some(player);
    pilot.entity = entity.id();
    pilot.since_open = pilot.since_open.saturating_add(1);
    pilot.ticks = entity.tick_count(plain).unwrap_or(pilot.ticks.wrapping_add(1));
    pilot.invisible = entity.is_invisible(plain).unwrap_or(false);
    let mut around = surroundings(plain, player);
    // One that opened on the ground beside warm air is lifted off it on its first tick.
    around.grounded &= pilot.since_open > 2;
    // Landing or water: the original folds it and forgets the lightning.
    let landed = flight::must_close(&around);
    if landed {
        pilot.charged = false;
    }
    let mut close = landed || !glider.is_some_and(|(_, flags)| !flags.broken);
    if let Some((_, flags)) = glider {
        pilot.flags = flags;
    }
    if let Some((_, _, space)) = worn {
        pilot.space = space;
    }
    let zapped = std::mem::take(&mut pilot.zapped);
    let nether = player
        .dimension(plain)
        .is_some_and(|id| id.namespace() == "minecraft" && id.path() == "the_nether");
    let raining = match (level, position) {
        (Some(level), Some(at)) => {
            let feet = at.map(|c| c.floor() as i32);
            level.is_raining_at(plain, feet).unwrap_or(false)
        }
        _ => false,
    };
    // Flying as in creative, the paraglider stays open but does nothing.
    let active = !close && !flight::suspended(&around);

    if active {
        let _ = entity.reset_fall_distance(host);
    }

    if zapped {
        if let (Some(living), Some(mut ruin)) = (living, chest.clone()) {
            stack::set_flags(&mut ruin, GliderFlags { broken: true, ..pilot.flags });
            let _ = living.set_equipment(host, EquipmentSlot::Chest, Some(ruin));
        }
        close = true;
    }

    let mut extinguish = false;
    if active
        && !zapped
        && let (Some(living), Some(worn), Some((tier, flags))) = (living, chest, glider)
    {
        let max = TIERS[tier].durability;
        // Straight onto the stack, as the original's: Unbreaking doesn't spare it.
        match flight::wear(pilot.ticks, nether, flags, worn.damage(), max) {
            WearOutcome::Unharmed => {}
            WearOutcome::Scuffed(loss) => {
                let mut scuffed = worn.clone();
                scuffed.set_damage(worn.damage() + loss);
                let _ = living.set_equipment(host, EquipmentSlot::Chest, Some(scuffed));
            }
            WearOutcome::Charred => {
                let mut ruin = worn.clone();
                ruin.set_damage(max.saturating_sub(1));
                stack::set_flags(&mut ruin, GliderFlags { broken: true, ..flags });
                let _ = living.set_equipment(host, EquipmentSlot::Chest, Some(ruin));
                extinguish = true;
                close = true;
            }
            WearOutcome::Shredded => {
                let _ = living.set_equipment(host, EquipmentSlot::Chest, None);
                extinguish = true;
                close = true;
            }
        }
    }

    let was_raining = pilot.raining;
    pilot.raining = raining && active && !close;
    if active {
        pilot.storm = flight::storm_clock(pilot.storm, pilot.raining);
    }
    let warn = active && pilot.raining && pilot.storm == 1;
    pilot.open = !close;
    pilot.beat = pilot.beat.wrapping_add(1);

    let (bolt, pitch, kept) = {
        let mut state = shared.server();
        let roll = state.dice.roll();
        let pitch = 1.0 / (state.dice.unit() as f32 * 0.4 + 1.2);
        match state.pilots.get_mut(&uuid) {
            // A request that arrived meanwhile wins over this tick.
            Some(kept) if kept.open && kept.seq == pilot.seq => {
                // Lightning may have struck since this tick began.
                let charged = (kept.charged || pilot.charged) && !landed;
                // A bolt since this tick began breaks it on the next one.
                let zapped = kept.zapped && !zapped;
                *kept = Pilot { charged, zapped, ..pilot };
                let bolt = active && kept.open && flight::strikes(kept.storm, kept.charged, roll);
                (bolt, pitch, Some(kept.clone()))
            }
            _ => (false, pitch, None),
        }
    };
    if extinguish {
        sound(host, player, "minecraft:block.fire.extinguish", pitch);
    }
    let Some(pilot) = kept else {
        return;
    };
    if warn
        && let (Some(level), Some(at)) = (level, position)
    {
        let _ = level.play_sound(host, "gliders:incoming_lightning", at, SoundSource::Players, 1.0, 1.0);
    }

    if close || pilot.beat % 10 == 0 || was_raining != pilot.raining {
        let glider = stack::worn(&*host, player);
        tell(shared, host, player, &notice(&pilot, glider));
    }
    if bolt && let (Some(level), Some(at)) = (level, position) {
        let _ = level.strike_lightning(host, at, false);
    }
}

/// Lightning reached `victim`. A plain paraglider breaks and drops its pilot; one with the copper
/// upgrade takes the bolt and charges up, and its pilot only takes a jolt and the fire.
pub fn struck(shared: &Shared, host: &mut dyn ServerHost, victim: EntityRef) -> Flow {
    let id = victim.id();
    let found = shared
        .server()
        .pilots
        .values()
        .find(|pilot| pilot.open && pilot.entity == id)
        .cloned();
    let Some(pilot) = found else {
        return Flow::Continue;
    };
    let Some(player) = pilot.player else {
        return Flow::Continue;
    };
    let glider = stack::worn(&*host, player);
    let survives = glider.map_or(pilot.flags, |(_, flags)| flags).copper;
    let pilot = {
        let mut state = shared.server();
        let Some(kept) = state.pilots.get_mut(&player.uuid()) else {
            return Flow::Continue;
        };
        if survives {
            kept.charged = true;
        } else {
            kept.zapped = true;
        }
        kept.clone()
    };
    if survives {
        tell(shared, host, player, &notice(&pilot, glider));
        if victim.hurt(host, "gliders:zap_experiment", 2.0, None, None).is_none() {
            let _ = victim.hurt(host, "minecraft:magic", 2.0, None, None);
        }
    }
    // The bolt goes on: it sets the pilot alight. The copper upgrade keeps its damage off (see
    // `shielded`).
    Flow::Continue
}

/// The copper upgrade takes a bolt's damage off its pilot.
pub fn shielded(shared: &Shared, event: &LivingIncomingDamageEvent<'_>) -> bool {
    event.source.damage_type == "minecraft:lightning_bolt"
        && shared.server().is_copper_pilot(event.entity as u32)
}

/// No swinging at things with both hands on the paraglider.
pub fn attack(shared: &Shared, host: &mut dyn ServerHost) -> Flow {
    let Some(player) = host.players().acting_player() else {
        return Flow::Continue;
    };
    if shared.server().is_gliding(player.uuid()) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}
