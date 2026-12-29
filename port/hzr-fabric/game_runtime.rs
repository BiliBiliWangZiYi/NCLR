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
            let packets = match self.remote.as_mut() {
                Some(r) => match r
                    .fabric_runtime
                    .receive(channel, &p.data, &player, &r.builtin)
                {
                    Ok(packets) => packets,
                    Err(e) => {
                        log::warn!("Fabric payload {channel}: {e}");
                        return;
                    }
                },
                None => return,
            };
            for p in packets {
                self.send(S::CustomPayload(p));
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
    fn fabric_form_window(&self) -> Option<i32> {
        if self.screen != Screen::Inventory || self.mod_screen.is_none() {
            return None;
        }
        let panel = self.fabric_panel()?;
        let field = panel.form_field()?;
        (field.focused
            && field.editable
            && self.remote.as_ref()?.fabric_window == Some(panel.window))
        .then_some(panel.window)
    }
    pub(in crate::game) fn fabric_form_typing(&self) -> bool {
        self.fabric_form_window().is_some()
    }
    pub(in crate::game) fn fabric_form_text(&mut self, text: Option<&str>, backspace: bool) {
        let Some(window) = self.fabric_form_window() else {
            return;
        };
        if let Some(r) = self.remote.as_mut() {
            r.fabric_runtime.edit_form(window, |field| {
                if backspace {
                    field.delete_chars(-1);
                } else if let Some(text) = text {
                    field.insert_text(text);
                } else {
                    field.focused = false;
                }
            });
        }
    }
    pub(in crate::game) fn fabric_form_key(&mut self, event: &winit::event::KeyEvent) {
        use winit::keyboard::{KeyCode, PhysicalKey};
        let Some(window) = self.fabric_form_window() else {
            return;
        };
        let shortcut = self.edit_shortcut(event);
        let (ctrl, shift) = (self.has_control_down_with_quirk(), self.has_shift_down());
        let types_text = self.types_text();
        let Some(r) = self.remote.as_mut() else {
            return;
        };
        let clipboard = &mut self.clipboard;
        r.fabric_runtime.edit_form(window, |field| {
            if let Some(shortcut) = shortcut {
                field.shortcut(shortcut, clipboard);
            } else if matches!(event.physical_key, PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter)) {
                // Finishing text input must never submit the form.
                field.focused = false;
            } else if !matches!(event.physical_key, PhysicalKey::Code(k) if field.key(k, ctrl, shift))
                && types_text && let Some(text) = &event.text
            {
                field.insert_text(text);
            }
        });
    }
    pub(in crate::game) fn fabric_press(&mut self, at: [f32; 2], right: bool) -> bool {
        let Some(window) = self.fabric_panel().map(|p| p.window) else {
            return false;
        };
        let shift = self.has_shift_down();
        let Some(r) = self
            .remote
            .as_mut()
            .filter(|r| r.fabric_window == Some(window))
        else {
            return false;
        };
        match r.fabric_runtime.click(window, at, right, &r.builtin) {
            Ok((handled, packets)) => {
                let close = r
                    .fabric_runtime
                    .active()
                    .is_some_and(|l| l.form_should_close());
                if handled && !right {
                    let atlas = &self.gui.atlas;
                    r.fabric_runtime
                        .edit_form(window, |field| field.click(atlas, at[0], shift, false));
                }
                for p in packets {
                    self.send(S::CustomPayload(p));
                }
                if close {
                    self.close_screen();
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
