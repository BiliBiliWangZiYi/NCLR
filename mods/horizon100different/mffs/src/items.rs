//! MFFS item Parts: Frequency Card, Identification Card, Remote Controller, Custom Mode.

use crate::game::{self, tell};
use crate::rules;
use crate::State;
use mod_api::*;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const COMP_FREQ: &str = "mffs:frequency";
pub const COMP_IDENTITY: &str = "mffs:identity";
pub const COMP_LINK: &str = "mffs:link";
pub const COMP_CUSTOM: &str = "mffs:custom_mode";

pub fn read_card_frequency(stack: &ItemStack) -> i32 {
    game::stack_component(stack, COMP_FREQ)
        .and_then(|c| game::nbt_i32(&c, "freq"))
        .unwrap_or(0)
}

pub fn make_freq_stack(base: &ItemStack, freq: i32) -> ItemStack {
    let mut s = base.clone();
    let mut c = Compound::new();
    c.insert("freq".into(), Tag::Int(freq));
    game::set_stack_component(&mut s, COMP_FREQ, c);
    s
}

pub fn read_id_card_owner(stack: &ItemStack) -> Option<(u128, String)> {
    let c = game::stack_component(stack, COMP_IDENTITY)?;
    let hi = game::nbt_i32(&c, "hi")? as u32;
    let hi2 = game::nbt_i32(&c, "hi2")? as u32;
    let lo = game::nbt_i32(&c, "lo")? as u32;
    let lo2 = game::nbt_i32(&c, "lo2")? as u32;
    let uuid = (u128::from(hi) << 96)
        | (u128::from(hi2) << 64)
        | (u128::from(lo) << 32)
        | u128::from(lo2);
    let name = game::nbt_str(&c, "name").unwrap_or_default();
    Some((uuid, name))
}

pub fn write_id_card_owner(stack: &mut ItemStack, uuid: u128, name: &str) {
    let mut c = Compound::new();
    c.insert("hi".into(), Tag::Int(((uuid >> 96) & 0xFFFF_FFFF) as i32));
    c.insert("hi2".into(), Tag::Int(((uuid >> 64) & 0xFFFF_FFFF) as i32));
    c.insert("lo".into(), Tag::Int(((uuid >> 32) & 0xFFFF_FFFF) as i32));
    c.insert("lo2".into(), Tag::Int((uuid & 0xFFFF_FFFF) as i32));
    c.insert("name".into(), Tag::String(name.into()));
    game::set_stack_component(stack, COMP_IDENTITY, c);
}

pub fn read_remote_link(stack: &ItemStack) -> Option<(String, [i32; 3])> {
    let c = game::stack_component(stack, COMP_LINK)?;
    let dim = game::nbt_str(&c, "dim")?;
    let x = game::nbt_i32(&c, "x")?;
    let y = game::nbt_i32(&c, "y")?;
    let z = game::nbt_i32(&c, "z")?;
    Some((dim, [x, y, z]))
}

pub fn make_linked_remote(base: &ItemStack, dim: &str, pos: [i32; 3]) -> ItemStack {
    let mut s = base.clone();
    let mut c = Compound::new();
    c.insert("dim".into(), Tag::String(dim.into()));
    c.insert("x".into(), Tag::Int(pos[0]));
    c.insert("y".into(), Tag::Int(pos[1]));
    c.insert("z".into(), Tag::Int(pos[2]));
    game::set_stack_component(&mut s, COMP_LINK, c);
    s
}

pub struct FrequencyCardPart(pub Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for FrequencyCardPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.players().acting_player()?;
        let uuid = player.uuid();
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        if sneaking {
            let tick = self.0.tick_counter.load(Ordering::Relaxed);
            let freq = rules::generate_frequency(tick.wrapping_add(uuid as u64));
            let updated = make_freq_stack(event.stack, freq);
            game::set_player_hand_item(host, uuid, event.hand, Some(updated));
            tell(host, uuid, format!("[MFFS] Frequency Card set to #{freq}"));
        } else {
            let freq = read_card_frequency(event.stack);
            tell(
                host,
                uuid,
                if freq == 0 {
                    "[MFFS] Frequency Card is blank (sneak-use to generate a frequency)".to_string()
                } else {
                    format!("[MFFS] Frequency Card: #{freq}")
                },
            );
        }
        Some(InteractionResult::SuccessServer)
    }
}

pub struct IdCardPart;

#[mod_api::horizon_part]
impl ItemPart for IdCardPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.players().acting_player()?;
        let uuid = player.uuid();
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        if sneaking {
            let name = format!("{uuid:x}");
            let mut updated = event.stack.clone();
            write_id_card_owner(&mut updated, uuid, &name);
            game::set_player_hand_item(host, uuid, event.hand, Some(updated));
            tell(host, uuid, format!("[MFFS] ID Card bound to player {name}"));
        } else if let Some((_, name)) = read_id_card_owner(event.stack) {
            tell(host, uuid, format!("[MFFS] ID Card identity: {name}"));
        } else {
            tell(host, uuid, "[MFFS] ID Card is unbound (sneak-use to bind your identity)");
        }
        Some(InteractionResult::SuccessServer)
    }
}

pub struct RemoteControllerPart(pub Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for RemoteControllerPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.players().acting_player()?;
        let uuid = player.uuid();
        if let Some((dim, pos)) = read_remote_link(event.stack) {
            let info = {
                let grid = game::lock(&self.0.grid);
                grid.devices.get(&(dim.clone(), pos)).map(|d| {
                    format!(
                        "{} at ({}, {}, {}) [freq #{} | {}]",
                        d.kind.label(),
                        pos[0],
                        pos[1],
                        pos[2],
                        d.frequency,
                        if d.active { "ACTIVE" } else { "IDLE" }
                    )
                })
            };
            match info {
                Some(line) => tell(host, uuid, format!("[MFFS Remote] {line}")),
                None => tell(
                    host,
                    uuid,
                    format!(
                        "[MFFS Remote] Linked machine at ({}, {}, {}) in {dim} is unloaded or removed.",
                        pos[0], pos[1], pos[2]
                    ),
                ),
            }
        } else {
            tell(host, uuid, "[MFFS Remote] Not linked (sneak-right-click an MFFS machine to link).");
        }
        Some(InteractionResult::SuccessServer)
    }
}

pub struct CustomModePart;

#[mod_api::horizon_part]
impl ItemPart for CustomModePart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.players().acting_player()?;
        let uuid = player.uuid();
        let mut c = game::stack_component(event.stack, COMP_CUSTOM).unwrap_or_default();
        let additive = game::nbt_bool(&c, "additive").unwrap_or(true);
        let next = !additive;
        c.insert("additive".into(), Tag::Byte(i8::from(next)));
        let mut updated = event.stack.clone();
        game::set_stack_component(&mut updated, COMP_CUSTOM, c);
        game::set_player_hand_item(host, uuid, event.hand, Some(updated));
        tell(
            host,
            uuid,
            format!(
                "[MFFS Custom Mode] Selected mode: {}",
                if next { "Additive" } else { "Subtractive" }
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}
