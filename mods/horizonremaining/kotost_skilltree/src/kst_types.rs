// SPDX-License-Identifier: GPL-3.0-or-later
pub use horizon_core::equipment_slot::EquipmentSlot;
pub use mod_api::{ServerTickPhase,Command as NativeCommand,ScreenView as NativeScreenView,LootDrops as NativeLootDrops};
#[derive(Clone,Debug,Default,PartialEq)]
pub struct NativeServerPlayer {
    pub uuid: u128,
    pub name: String,
    /// The operator level, 0 to 4 (`ops.json`; single player's owner with
    /// cheats on is 4).
    pub permission: u8,
    /// `minecraft:overworld`, `minecraft:the_nether`, `minecraft:the_end`.
    pub dimension: String,
    pub position: [f64; 3],
    /// 0 survival, 1 creative, 2 adventure, 3 spectator.
    pub game_mode: i32,
    /// Health points, 20 at full; 0 once dead. API 21.
    pub health: f32,
    /// Where they look, in degrees (`yRot`, `xRot`), as their last move told
    /// the server. API 49.
    pub yaw: f32,
    pub pitch: f32,
    /// The network entity id the player has this session, the one hooks that only know entity ids
    /// (`living_incoming_damage`, `living_knockback`) give for the player; 0 when not known.
    /// API 398.
    pub entity_id: i32,
    /// The IP address the player connects from (behind a Velocity proxy: the address the proxy forwards);
    /// empty when not known. API 407.
    pub address: String,
    /// The connection's round-trip time in milliseconds, as the keep-alive measured it and the
    /// player list shows it (`ServerCommonPacketListenerImpl.latency`). The fields below are API
    /// @API:server_player_state@; 0, false or None where the server does not hold them.
    pub latency: i32,
    /// The protocol version the client connected with (the server's own: others are refused).
    pub protocol: i32,
    /// The experience level and the progress to the next one, 0 to 1.
    pub xp_level: i32,
    pub xp_progress: f32,
    /// On the ground, as the player's last accepted move said.
    pub on_ground: bool,
    /// The player's abilities as the client is told them (`Abilities.flying`, `mayfly`,
    /// `invulnerable`, `walkingSpeed`, `flyingSpeed`): speeds 0.1 and 0.05 by default.
    pub flying: bool,
    pub may_fly: bool,
    pub invulnerable: bool,
    pub walk_speed: f32,
    pub fly_speed: f32,
    /// Holding sneak (`Player.isShiftKeyDown`).
    pub sneaking: bool,
    /// The eyes' height above the feet in the current pose (`Entity.getEyeHeight`): 1.62
    /// standing, 1.27 crouching, 0.4 swimming or gliding, 0.2 asleep.
    pub eye_height: f32,
    /// The selected hotbar slot, 0 to 8.
    pub selected_slot: u8,
    /// The name a server mod shows for the player (`native_set_nickname`), if one does.
    pub nickname: Option<String>,
    /// The level a player needs to see this one, when a server mod hid them
    /// (`native_hide_player`).
    pub hidden: Option<u8>,
}
#[derive(Clone,Debug,Default,PartialEq)]
pub struct NativeClientInfo {
    /// The client's brand (`minecraft:brand`): `vanilla`, `fabric`, `horizon`...
    pub brand: String,
    /// `ClientInformation`: the language (`en_us`), the view distance it asks for, chat
    /// visibility (0 full, 1 system, 2 hidden), main hand (0 left, 1 right) and particles
    /// (0 all, 1 decreased, 2 minimal).
    pub language: String,
    pub view_distance: i8,
    pub chat_visibility: i32,
    pub main_hand: i32,
    pub particle_status: i32,
    /// The chunks the server has sent it and holds as sent.
    pub sent_chunks: usize,
    /// The bytes received from and sent to it on the wire, where the connection counts them.
    pub wire_bytes: Option<(u64, u64)>,
}
