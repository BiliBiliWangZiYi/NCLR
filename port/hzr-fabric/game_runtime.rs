//! Bridge the connection's admitted callbacks to the existing inventory
//! window. No guest can access the actual player, world or packet writer.
use super::*;
use horizon_client::fabric_items::runtime::{self, Player, Request};
use horizon_protocol::packets::configuration::CustomPayload;

impl Game<'_> {
    pub(in crate::game) fn fabric_forget_column(&mut self, x: i32, z: i32) {
        if let Some(r) = self.remote.as_mut() {
            r.fabric_runtime.forget_columns(|column| column == (x, z));
        }
    }
    fn fabric_player(&self) -> Option<Player> {
        let r = self.remote.as_ref()?;
        let mut inventory = vec![runtime::Stack::default(); 41];
        let mut remaining = runtime::INVENTORY_BYTES;
        for (i, slot) in self
            .inventory
            .iter()
            .enumerate()
            .take(36)
            .chain(std::iter::once((40, &self.offhand)))
        {
            if let Some(s) = self.to_network(slot) {
                inventory[i] = r.fabric_runtime.snapshot(&r.builtin, &s).ok()?;
                remaining = remaining.checked_sub(inventory[i].snapshot_bytes())?;
            }
        }
        Some(Player {
            inventory: inventory.into(),
            entity: r.entity_id,
            uuid: r.profile,
            selected: self.selected,
            sneaking: self.keys.held(crate::game::Mapping::Sneak),
        })
    }
    pub(super) fn fabric_play_payload(&mut self, p: &CustomPayload) {
        let channel = p.channel.as_str();
        if !runtime::is_open(channel) {
            let player = if runtime::needs_player(channel) {
                let Some(p) = self.fabric_player() else {
                    log::warn!("Fabric payload {channel}: inventory snapshot unavailable");
                    return;
                };
                p
            } else {
                Player::default()
            };
            if let Some(r) = self.remote.as_mut()
                && let Err(e) = r
                    .fabric_runtime
                    .receive(channel, &p.data, &player, &r.builtin)
            {
                log::warn!("Fabric payload {channel}: {e}");
            }
            return;
        }
        let request = match Request::parse(&p.data) {
            Ok(request) => request,
            Err(e) => {
                log::warn!("Fabric open payload: {e}");
                return;
            }
        };
        let window = request.window;
        let name = request.name.clone();
        let needs_snapshot = self
            .remote
            .as_ref()
            .is_some_and(|r| r.fabric_runtime.needs_snapshot(&name));
        let Some(player) = (if needs_snapshot {
            self.fabric_player()
        } else {
            Some(Player::default())
        }) else {
            log::warn!("Fabric could not open {name}: inventory snapshot unavailable");
            self.remote_reject_container(window);
            return;
        };
        let Some(r) = self.remote.as_mut() else {
            return;
        };
        let title = plain(&request.title, &r.lang);
        match r
            .fabric_runtime
            .stage_open(request, &title, &player, &r.builtin)
        {
            Ok(open) => {
                self.remote_open_screen(open);
                if let Some(r) = self.remote.as_mut() {
                    let shown = r
                        .menu
                        .as_ref()
                        .is_some_and(|(w, k)| *w == window && k == &name);
                    r.fabric_runtime.finish_open(shown);
                }
            }
            Err(e) => {
                log::warn!("Fabric could not open {name}: {e}");
                self.mod_screen = None;
                self.remote_reject_container(window);
                self.add_chat_line(
                    horizon_client::text::Text::literal(format!(
                        "无法打开模组界面 {name}，请检查客户端 JAR 和日志。"
                    )),
                    horizon_client::chat::ChatSource::Client,
                );
            }
        }
    }
    pub(in crate::game) fn fabric_panel(&self) -> Option<&runtime::Layout> {
        let r = self.remote.as_ref()?;
        let (window, name) = r.menu.as_ref()?;
        r.fabric_runtime
            .layout(name)
            .filter(|p| p.window == *window)
    }
    pub(in crate::game) fn fabric_press(&mut self, at: [f32; 2], right: bool) -> bool {
        let Some(r) = self.remote.as_mut() else {
            return false;
        };
        let Some(window) = r.fabric_window else {
            return false;
        };
        let result = r.fabric_runtime.click(window, at, right, &r.builtin);
        match result {
            Ok((handled, packets)) => {
                for p in packets {
                    self.send(S::CustomPayload(p));
                }
                handled
            }
            Err(e) => {
                log::warn!("Fabric screen input: {e}");
                false
            }
        }
    }
    pub(in crate::game) fn fabric_key_press(&mut self, code: winit::keyboard::KeyCode) -> bool {
        let Some(r) = self.remote.as_ref() else {
            return false;
        };
        if self.mod_mappings_screen_open() || self.replay.playing() {
            return false;
        }
        let Some(key) = horizon_client::keybinds::key_name(code) else {
            return false;
        };
        let Some(name) = r.fabric_runtime.key_for(key).map(str::to_owned) else {
            return false;
        };
        let Some(player) = self.fabric_player() else {
            return false;
        };
        let Some(r) = self.remote.as_mut() else {
            return false;
        };
        match r.fabric_runtime.key(&name, &player, &r.builtin) {
            Ok(packets) => {
                let handled = !packets.is_empty();
                for p in packets {
                    self.send(S::CustomPayload(p));
                }
                handled
            }
            Err(e) => {
                log::warn!("Fabric key {name}: {e}");
                false
            }
        }
    }
}
