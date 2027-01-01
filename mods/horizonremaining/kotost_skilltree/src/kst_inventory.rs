// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
pub(crate) trait KstInventory {
fn native_set_inventory_slot(
        &mut self,
        uuid: u128,
        kind: NativeInventoryKind,
        slot: usize,
        expected: Option<&ItemStack>,
        new: Option<ItemStack>,
    ) -> Result<Option<ItemStack>, String>;
fn native_edit_slots<R>(
        &mut self,
        uuid: u128,
        kind: NativeInventoryKind,
        edit: impl FnOnce(&mut Vec<Option<ItemStack>>, &mut usize) -> Result<R, String>,
    ) -> Result<(R, Option<usize>), String>;
}
impl KstInventory for Game<'_> {
fn native_set_inventory_slot(
        &mut self,
        uuid: u128,
        kind: NativeInventoryKind,
        slot: usize,
        expected: Option<&ItemStack>,
        new: Option<ItemStack>,
    ) -> Result<Option<ItemStack>, String> {
        let (old, _) = self.native_edit_slots(uuid, kind, |s, _| {
            let at = s.get_mut(slot).ok_or("no such slot")?;
            if at.as_ref() != expected {
                return Err("that stack changed".into());
            }
            Ok(std::mem::replace(at, new))
        })?;
        Ok(old)
    }
fn native_edit_slots<R>(
        &mut self,
        uuid: u128,
        kind: NativeInventoryKind,
        edit: impl FnOnce(&mut Vec<Option<ItemStack>>, &mut usize) -> Result<R, String>,
    ) -> Result<(R, Option<usize>), String> {
        // A just-disconnected player can already be absent from the hub.
        let _ = self.finish_player_autosaves(true);
        match self.native_inventory_side(uuid)? {
            Side::Live(i) => {
                self.lan.as_mut().expect("live").hub.guests.update(i,|g|{
                let mut slots = guest_slots(g, kind);
                let mut held = g.selected;
                let r = edit(&mut slots, &mut held)?;
                set_guest_slots(g, kind, slots);
                g.selected = held;
                Ok((r, Some(i)))})
            }
            Side::File(mut level) => {
                let mut slots = level_slots(&level, kind);
                let mut held = usize::try_from(level.selected_slot).unwrap_or(0);
                let r = edit(&mut slots, &mut held)?;
                set_level_slots(&mut level, kind, slots);
                level.selected_slot = held as i32;
                write_dat(
                    &playerdata::path(&self.world_root, uuid),
                    level.player_tag(),
                )
                .map_err(|e| format!("the player's file: {e}"))?;
                Ok((r, None))
            }
        }
    }
}
