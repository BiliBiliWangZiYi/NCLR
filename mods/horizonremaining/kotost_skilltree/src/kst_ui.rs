// SPDX-License-Identifier: GPL-3.0-or-later
use super::Game;
use horizon_client::{hud::HudBatch,items::ItemStack,actions::Action};
use horizon_core::equipment_slot::EquipmentSlot;
pub(crate) trait KstUi {
fn native_equipment(&self, slot: EquipmentSlot) -> Option<ItemStack>;
fn classic_sprite(&self,b:&mut HudBatch,n:&str,s:[f32;4],d:[f32;4])->bool;
fn classic_width(&self,text:&str)->f32;
fn native_sneaking(&self) -> bool;
fn classic_text(&self,b:&mut HudBatch,s:&str,at:[f32;2],rgb:u32,shadow:bool);
}
impl KstUi for Game<'_> {
fn native_equipment(&self, slot: EquipmentSlot) -> Option<ItemStack> {
        match slot {
            // The selected slot, not `held`: that is the acting hand, the off hand's stack during
            // the off-hand pass of a use (`with_hand(Hand::Off, ..)`).
            EquipmentSlot::MainHand => self.inventory.get(self.selected).cloned().flatten(),
            EquipmentSlot::OffHand => self.offhand.clone(),
            EquipmentSlot::Head => self.armor[0].clone(),
            EquipmentSlot::Chest => self.armor[1].clone(),
            EquipmentSlot::Legs => self.armor[2].clone(),
            EquipmentSlot::Feet => self.armor[3].clone(),
            EquipmentSlot::Body | EquipmentSlot::Saddle => None,
        }
        .filter(|stack| stack.count > 0)
    }
fn classic_sprite(&self,b:&mut HudBatch,n:&str,s:[f32;4],d:[f32;4])->bool{self.native_sprite(b,n,s,d,None)}
fn classic_width(&self,text:&str)->f32{HudBatch::text_width(&self.gui.atlas,text)}
fn native_sneaking(&self) -> bool {
        self.keys.held(Action::Sneak)
    }
fn classic_text(&self,b:&mut HudBatch,s:&str,at:[f32;2],rgb:u32,shadow:bool){
   self.native_text(b,s,at,rgb|0xff000000,shadow);
 }
}
