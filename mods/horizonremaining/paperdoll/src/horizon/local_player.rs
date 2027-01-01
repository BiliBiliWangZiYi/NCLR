// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The client's `Player` (`Minecraft.player`) as Paper Doll reads it. Each method is the Java method of
// the same name. Most are mod API reads of the local player; the rest have no mod API getter and come
// from Horizon's local player model through the `local_player` mixin (`src/mixins/local_player.rs`),
// which fills [`STATE`] at the start of `native_client_tick_post`, right before the
// `client_tick_post` hook (`ClientTickEvents.END`) runs.

use std::sync::Mutex;

use mod_api::{ClientHost, PlayerRef};

/// The local player's fields the mod API doesn't expose, as Horizon's player model holds them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LocalPlayerState {
    /// `Entity.yHeadRot` (`Mob::head_yaw`).
    pub y_head_rot: f32,
    /// `Entity.yHeadRotO` (`Mob::previous_head_yaw`).
    pub y_head_rot_o: f32,
    /// `LivingEntity.isVisuallySwimming` (`SwimAnimation::visually`).
    pub visually_swimming: bool,
    /// `Entity.isInWater` (`SwimAnimation::in_water`).
    pub in_water: bool,
    /// `LivingEntity.getSwimAmount(1.0F)` (`SwimAnimation::amount(1.0)`).
    pub swim_amount: f32,
    /// `LivingEntity.isAutoSpinAttack` (`Extra::auto_spin_attack`).
    pub auto_spin_attack: bool,
    /// `Entity.isInvisible` (`Game::own_invisible`: the effect or the server's shared flag). The mod API's
    /// `is_invisible` answers on the server's side only.
    pub invisible: bool,
}

/// The last tick's [`LocalPlayerState`]; `None` without a local player.
pub static STATE: Mutex<Option<LocalPlayerState>> = Mutex::new(None);

/// Called by the `local_player` mixin each client tick.
pub fn on_client_tick_post(state: Option<LocalPlayerState>) {
    *STATE.lock().unwrap() = state;
}

/// `Minecraft.player`: the local player, with what the mixin read for it this tick.
pub struct Player {
    pub player: PlayerRef,
    state: LocalPlayerState,
}

impl Player {
    /// `Minecraft.getInstance().player`; `None` when it is null.
    pub fn get(host: &dyn ClientHost) -> Option<Player> {
        let player = host.local_player()?;
        let state = (*STATE.lock().unwrap()).unwrap_or_default();
        Some(Player { player, state })
    }

    pub fn y_head_rot(&self) -> f32 {
        self.state.y_head_rot
    }

    pub fn y_head_rot_o(&self) -> f32 {
        self.state.y_head_rot_o
    }

    /// `LocalPlayer.canSpawnSprintParticle`: sprinting, not flying, and `Entity`'s own conditions.
    /// (The mod API's `sprint_particles` spawns the particles; it is not this test.)
    pub fn can_spawn_sprint_particle(&self, host: &dyn ClientHost) -> bool {
        let entity = self.player.entity();
        entity.is_sprinting(host).unwrap_or(false)
            && !self.is_flying(host)
            && !self.is_spectator(host)
            && !self.is_crouching(host)
            && entity.is_alive(host).unwrap_or(false)
            && !entity.is_in_water(host).unwrap_or(self.state.in_water)
            && !entity.is_in_lava(host).unwrap_or(false)
    }

    /// `Entity.isVisuallyCrawling`: `isVisuallySwimming() && !isInWater()`.
    pub fn is_visually_crawling(&self) -> bool {
        self.state.visually_swimming && !self.state.in_water
    }

    pub fn is_visually_swimming(&self) -> bool {
        self.state.visually_swimming
    }

    /// `getSwimAmount(1.0F)`.
    pub fn get_swim_amount(&self) -> f32 {
        self.state.swim_amount
    }

    pub fn is_crouching(&self, host: &dyn ClientHost) -> bool {
        self.player.entity().is_crouching(host).unwrap_or(false)
    }

    /// `getAbilities().flying`.
    pub fn is_flying(&self, host: &dyn ClientHost) -> bool {
        self.player.abilities(host).is_some_and(|a| a.flying)
    }

    pub fn is_fall_flying(&self, host: &dyn ClientHost) -> bool {
        host.local_is_fall_flying()
    }

    pub fn is_passenger(&self, host: &dyn ClientHost) -> bool {
        self.player.entity().is_passenger(host).unwrap_or(false)
    }

    pub fn is_auto_spin_attack(&self) -> bool {
        self.state.auto_spin_attack
    }

    pub fn is_using_item(&self, host: &dyn ClientHost) -> bool {
        host.local_item_use().is_some()
    }

    pub fn is_invisible(&self) -> bool {
        self.state.invisible
    }

    pub fn is_spectator(&self, host: &dyn ClientHost) -> bool {
        self.player.is_spectator(host).unwrap_or(false)
    }
}
