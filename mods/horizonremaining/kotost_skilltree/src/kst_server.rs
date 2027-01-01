// SPDX-License-Identifier: GPL-3.0-or-later
use super::kst_ui::KstUi;

use super::{Game,kst_types::NativeServerPlayer,lan::LanHost};
use horizon_client::{text::Text,items::ItemStack};
use horizon_protocol::packets::play::{self,Clientbound as C}; use horizon_client::lan::data::component_nbt;
fn server_player(host: &LanHost, g: &horizon_client::lan::guest::Guest) -> NativeServerPlayer {
    // Abilities.invulnerable, flying and mayfly, as `ServerPlayer.onUpdateAbilities` sends them.
    let abilities = g.abilities.flags();
    NativeServerPlayer {
        uuid: g.uuid,
        name: g.name.clone(),
        permission: g.permission,
        dimension: g.dimension.clone(),
        position: g.position,
        game_mode: g.game_mode,
        health: g.health,
        yaw: g.yaw,
        pitch: g.pitch,
        entity_id: g.entity_id,
        address: g.address.ip().to_string(),
        latency: g.latency.load(std::sync::atomic::Ordering::Relaxed),
        protocol: horizon_protocol::PROTOCOL_VERSION,
        xp_level: g.xp_level,
        xp_progress: g.xp_progress,
        on_ground: g.on_ground,
        flying: abilities & 2 != 0,
        may_fly: abilities & 4 != 0,
        invulnerable: abilities & 1 != 0,
        walk_speed: 0.1,
        fly_speed: g.abilities.flying_speed,
        sneaking: g.sneaking,
        eye_height: g.eye_height() as f32,
        selected_slot: g.selected as u8,
        nickname: host.hub.nicknames.get(&g.uuid).cloned(),
        hidden: host.hub.hidden.get(&g.uuid).copied(),
    }
}fn system_chat(line: &Text) -> C {
    C::SystemChat(play::SystemChat {
        content: component_nbt(&line.component()),
        overlay: false,
    })
}
pub(crate) trait KstServer {
fn classic_server_players(&self) -> Vec<NativeServerPlayer>;
fn classic_acting_player(&self) -> Option<NativeServerPlayer>;
fn native_tell(&mut self, uuid: u128, line: Text) -> bool;
fn classic_give_stack(
        &mut self,
        uuid: u128,
        mut stack: ItemStack,
    ) -> Option<ItemStack>;
fn native_give_levels(&mut self, uuid: u128, levels: i32) -> bool;
fn native_give_experience(&mut self, uuid: u128, points: u32) -> bool;
}
impl KstServer for Game<'_> {
fn classic_server_players(&self) -> Vec<NativeServerPlayer> {
        let Some(host) = &self.lan else {
            return Vec::new();
        };
        host.hub
            .guests
            .iter()
            .filter(|g| g.placed)
            .map(|g| server_player(host, g))
            .collect()
    }
fn classic_acting_player(&self) -> Option<NativeServerPlayer> {
        let p = self.player.as_ref()?;
        // Their record in the hub, where it is in reach: its body is the one swapped in here.
        let hub = self.lan.as_ref().and_then(|host| {
            let g = host
                .hub
                .guests
                .iter()
                .find(|g| Some(g.uuid) == self.lan_acting_uuid)?;
            Some(server_player(host, g))
        });
        Some(NativeServerPlayer {
            uuid: self.lan_acting_uuid?,
            name: self.lan_acting_name.clone()?,
            permission: self.lan_acting_permission?,
            dimension: self.dim.id().to_owned(),
            position: [p.position.x, p.position.y, p.position.z],
            game_mode: self.mode_id(),
            health: p.health.health(),
            yaw: p.yaw,
            pitch: p.pitch,
            entity_id: self.native_acting_entity() as i32,
            latency: hub.as_ref().map_or(0, |h| h.latency),
            protocol: horizon_protocol::PROTOCOL_VERSION,
            xp_level: self.experience.level,
            xp_progress: self.experience.progress,
            on_ground: p.ground.on_ground,
            flying: p.flying,
            may_fly: p.may_fly,
            invulnerable: p.invulnerable,
            walk_speed: 0.1,
            fly_speed: p.flying_speed,
            sneaking: self.native_sneaking(),
            eye_height: self.eye,
            selected_slot: self.selected as u8,
            nickname: hub.as_ref().and_then(|h| h.nickname.clone()),
            hidden: hub.as_ref().and_then(|h| h.hidden),
            address: hub.map(|h| h.address).unwrap_or_default(),
        })
    }
fn native_tell(&mut self, uuid: u128, line: Text) -> bool {
        self.native_send(uuid, system_chat(&line))
    }
fn classic_give_stack(
        &mut self,
        uuid: u128,
        mut stack: ItemStack,
    ) -> Option<ItemStack> {
        if stack.count == 0 {
            return None;
        }
        if uuid == self.native_acting_id() {
            // Their state is in place: the host's, or a guest's swapped in.
            if self
                .player
                .as_ref()
                .is_none_or(|p| p.health.health() <= 0.0)
            {
                return Some(stack);
            }
            return self.add_stack_to_inventory(stack);
        }
        // Inside a player's hook their state is in place and the records of
        // the others may hold swapped state (turns nest): only they are
        // reached, as the doc says.
        if self.lan_acting.is_some() {
            return Some(stack);
        }
        let max = self
            .res
            .items()
            .get(&stack.item)
            .map_or(64, |i| i.max_stack);
        let Some(host) = self.lan.as_mut() else {
            return Some(stack);
        };
        let Some(i) = host
            .hub
            .guests
            .iter()
            .position(|g| g.placed && !g.dead && g.uuid == uuid)
        else {
            return Some(stack);
        };
        host.hub.guests.update(i,|g|{
        // inventory_add indexes the 36 main slots.
        if g.inventory.len() < 36 {
            g.inventory.resize(36, None);
        }
        let left = super::inventory_add(
            &mut g.inventory,
            &mut g.offhand,
            g.selected,
            max,
            &mut stack,
        );
        left.then_some(stack)})
    }
fn native_give_levels(&mut self, uuid: u128, levels: i32) -> bool {
        self.native_as_player(uuid, |game| game.give_levels(levels))
    }
fn native_give_experience(&mut self, uuid: u128, points: u32) -> bool {
        self.native_as_player(uuid, |game| {
            let rest = if points > 0 { game.mending(points) } else { 0 };
            if rest > 0 {
                game.give_experience_points(rest as i32);
            }
        })
    }
}
