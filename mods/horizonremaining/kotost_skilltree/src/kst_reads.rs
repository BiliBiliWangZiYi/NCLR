// SPDX-License-Identifier: GPL-3.0-or-later
use super::kst_ui::KstUi;

use super::{Game,lan::LanHost,kst_types::NativeClientInfo};
use horizon_client::{items::ItemStack,lan::guest::Guest};
use horizon_core::equipment_slot::EquipmentSlot;
pub(crate) trait KstReads {
fn native_player_client(&self, uuid: u128) -> Option<NativeClientInfo>;
fn native_player_equipment(
        &self,
        uuid: u128,
        slot: EquipmentSlot,
    ) -> Option<ItemStack>;
fn classic_acting(&self, uuid: u128) -> bool;
fn hub_guest(&self, uuid: u128) -> Option<(&LanHost, &Guest)>;
}
impl KstReads for Game<'_> {
fn native_player_client(&self, uuid: u128) -> Option<NativeClientInfo> {
        let (_, g) = self.hub_guest(uuid)?;
        Some(NativeClientInfo {
            brand: g.brand.clone(),
            language: g.info.language.clone(),
            view_distance: g.info.view_distance,
            chat_visibility: g.info.chat_visibility,
            main_hand: g.info.main_hand,
            particle_status: g.info.particle_status,
            sent_chunks: g.sent_chunks.len(),
            wire_bytes: g.sender.wire_bytes(),
        })
    }
fn native_player_equipment(
        &self,
        uuid: u128,
        slot: EquipmentSlot,
    ) -> Option<ItemStack> {
        if self.classic_acting(uuid) {
            return self.native_equipment(slot);
        }
        let (_, g) = self.hub_guest(uuid)?;
        match slot {
            EquipmentSlot::MainHand => g.inventory.get(g.selected).cloned().flatten(),
            EquipmentSlot::OffHand => g.offhand.clone(),
            EquipmentSlot::Head => g.armor[0].clone(),
            EquipmentSlot::Chest => g.armor[1].clone(),
            EquipmentSlot::Legs => g.armor[2].clone(),
            EquipmentSlot::Feet => g.armor[3].clone(),
            EquipmentSlot::Body | EquipmentSlot::Saddle => None,
        }
        .filter(|stack| stack.count > 0)
    }
fn classic_acting(&self, uuid: u128) -> bool {
        self.lan_acting_uuid == Some(uuid) && self.player.is_some()
    }
fn hub_guest(&self, uuid: u128) -> Option<(&LanHost, &Guest)> {
        let host = self.lan.as_ref()?;
        let g = host.hub.guests.iter().find(|g| g.uuid == uuid)?;
        Some((host, g))
    }
}
