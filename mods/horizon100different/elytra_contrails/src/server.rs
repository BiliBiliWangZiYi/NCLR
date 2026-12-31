// SPDX-License-Identifier: MPL-2.0
// A port to Horizon of Elytra Contrails by dbrighthd (https://github.com/dbrighthd/elytratrails).

//! The server's half (the original's `RegisterPackets.initServer` and `ServerPlayerConfigStore`):
//! it keeps each player's trail settings and passes them, and their twirls, on to every client.
//! The game rules `elytra_contrails:enable_trails` and `elytra_contrails:enable_twirls` turn that off.

use crate::{ConfigDown, ConfigUp, Forget, Shared, TrailsStatus, TwirlDown, TwirlUp, VarInt};
use mod_api::*;
use std::collections::HashMap;

/// The longest settings text the server keeps and passes on.
const MAX_CONFIG: usize = 8192;

#[derive(Default)]
pub struct ServerState {
    /// Each player's last settings, by entity id.
    configs: HashMap<u32, String>,
    /// Which entity id each player had, by UUID, to forget it when they leave.
    ids: HashMap<u128, u32>,
}

impl ServerState {
    pub fn clear(&mut self) {
        self.configs.clear();
        self.ids.clear();
    }
}

fn rule(shared: &Shared, host: &dyn Host, player: PlayerRef, which: usize) -> bool {
    let Some(rules) = shared.rules.get() else {
        return true;
    };
    let key = if which == 0 { rules.0 } else { rules.1 };
    let (Some(key), Some(level)) = (key, player.level(host)) else {
        return true;
    };
    level.game_rule_bool(host, key).unwrap_or(true)
}

pub fn on_config(shared: &Shared, payload: ConfigUp, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = cx.player().map_err(|e| format!("{e:?}"))?;
    let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
    if payload.config.len() > MAX_CONFIG {
        return Ok(());
    }
    let entity = player.entity().id();
    {
        let mut state = shared.server();
        state.configs.insert(entity, payload.config.clone());
        state.ids.insert(player.uuid(), entity);
    }
    if let Some(token) = shared.net.config_down.get() {
        let _ = token.send_to_all(host, &ConfigDown { entity: VarInt(entity as i32), config: payload.config });
    }
    Ok(())
}

pub fn on_get_all(shared: &Shared, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = cx.player().map_err(|e| format!("{e:?}"))?;
    let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
    let all: Vec<(u32, String)> = shared.server().configs.iter().map(|(k, v)| (*k, v.clone())).collect();
    if let Some(token) = shared.net.config_down.get() {
        for (entity, config) in all {
            let _ = token.send(host, player, &ConfigDown { entity: VarInt(entity as i32), config });
        }
    }
    if !rule(shared, &*host, player, 0)
        && let Some(token) = shared.net.status.get()
    {
        let _ = token.send(host, player, &TrailsStatus { enabled: false });
    }
    Ok(())
}

pub fn on_twirl(shared: &Shared, payload: TwirlUp, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = cx.player().map_err(|e| format!("{e:?}"))?;
    let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
    if !rule(shared, &*host, player, 1) {
        return Ok(());
    }
    let entity = player.entity().id();
    if let Some(token) = shared.net.twirl_down.get() {
        let twirl = crate::NetTwirl::from_twirl(&payload.twirl.to_twirl());
        let _ = token.send_to_all(host, &TwirlDown { entity: VarInt(entity as i32), twirl });
    }
    Ok(())
}

/// `ServerPlayerConfigStore.registerDisconnectCleanup`.
pub fn logged_out(shared: &Shared, host: &mut dyn ServerHost, player: u128) {
    let entity = {
        let mut state = shared.server();
        let entity = state.ids.remove(&player);
        if let Some(entity) = entity {
            state.configs.remove(&entity);
        }
        entity
    };
    if let (Some(entity), Some(token)) = (entity, shared.net.forget.get()) {
        let _ = token.send_to_all(host, &Forget { entity: VarInt(entity as i32) });
    }
}

/// The trails rule changed: every client is told (`GameRuleEvents.changeCallback`).
pub fn rule_changed(shared: &Shared, host: &mut dyn ServerHost, event: &mut GameRuleChangedEvent<'_>) {
    if event.rule != "elytra_contrails:enable_trails" {
        return;
    }
    let GameRuleValue::Bool(enabled) = event.value else {
        return;
    };
    if let Some(token) = shared.net.status.get() {
        let _ = token.send_to_all(host, &TrailsStatus { enabled });
    }
}
