// SPDX-License-Identifier: GPL-3.0-or-later
use super::Game;
 use horizon_protocol::packets::{configuration::CustomPayload,play::{Clientbound as C,Serverbound as S}};
 pub(crate) trait KstNet {
fn classic_channel(channel:&str)->bool;
fn native_net_send_to_player(&mut self, player:u128, channel:&str,data:&[u8])->Result<(),String>;
fn native_send_custom_payload_to_player(&mut self, player:u128, channel:&str,data:&[u8])->Result<(),String>;
fn native_net_send_to_server(&mut self,channel:&str,data:&[u8])->Result<(),String>;
}
impl KstNet for Game<'_> {
fn classic_channel(channel:&str)->bool {
   matches!(channel, "kotost_skilltree:ask"|"kotost_skilltree:bond"|"kotost_skilltree:buy"|"kotost_skilltree:jact"|"kotost_skilltree:jewel"|"kotost_skilltree:learn"|"kotost_skilltree:note"|"kotost_skilltree:point"|"kotost_skilltree:state")
  }
fn native_net_send_to_player(&mut self, player:u128, channel:&str,data:&[u8])->Result<(),String>{
   if !Self::classic_channel(channel){return Err("unknown Skill Tree channel".into())}
   self.native_send_custom_payload_to_player(player,channel,data)
  }
fn native_send_custom_payload_to_player(&mut self, player:u128, channel:&str,data:&[u8])->Result<(),String>{
   if self.remote.is_some() || data.len()>1048576 || !(Self::classic_channel(channel)){return Err("invalid Skill Tree packet".into())}
   if self.native_send(player,C::CustomPayload(CustomPayload{channel:channel.to_owned(),data:data.to_vec()})){Ok(())}else{Err("player disconnected".into())}
  }
fn native_net_send_to_server(&mut self,channel:&str,data:&[u8])->Result<(),String>{
   if !Self::classic_channel(channel)||data.len()>32767||!self.remote.as_ref().is_some_and(|r|r.joined && r.reconfiguring.is_none()){return Err("Skill Tree channel unavailable".into())}
   self.send(S::CustomPayload(CustomPayload{channel:channel.to_owned(),data:data.to_vec()}));
   Ok(())
  }
}
