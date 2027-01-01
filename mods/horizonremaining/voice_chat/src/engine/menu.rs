use super::hud::{GREEN, GREY, RED, YELLOW};
use super::voice::Voice;
use super::{ui, voice};
use crate::audio::{self, testing};
use crate::i18n::{fmt, strings};
use crate::net::{IDLE_LEVEL_DB, Status};
use crate::proto::{self, COMPAT_27};
use std::collections::HashMap;
use std::time::{Duration, Instant};

impl Voice {
    pub(super) fn click(&mut self, button: usize) {
        let before = (self.settings.muted, self.settings.disabled);
        self.settings.click(button);
        self.save();
        if before != (self.settings.muted, self.settings.disabled) {
            self.send_state();
        }
        if before.1 != self.settings.disabled {
            self.restart_audio();
        }
    }

    pub(super) fn status_line(&self) -> (String, u32) {
        let Some(s) = self.session.as_ref() else {
            return (strings().not_on_server.to_owned(), GREY);
        };
        match &s.secret {
            None if s.asked.len() >= s.plan(self.settings.protocol).len() => {
                (strings().no_voice_server.to_owned(), GREY)
            }
            None => (strings().asking_server.to_owned(), YELLOW),
            Some(secret) => {
                let version = if secret.compat >= COMPAT_27 {
                    "2.7"
                } else {
                    "2.6.x"
                };
                match &*self.shared.status.lock().unwrap() {
                    Status::Connected => (fmt(strings().connected_proto, &[version]), GREEN),
                    Status::Failed(e) => (e.clone(), RED),
                    _ => (strings().connecting.to_owned(), YELLOW),
                }
            }
        }
    }

    pub(super) fn volume_sources(&self) -> Vec<ui::VolumeRow> {
        let mut names: HashMap<u128, String> = self
            .session
            .as_ref()
            .map(|s| {
                s.states
                    .values()
                    .filter(|p| !p.disconnected)
                    .map(|p| (p.uuid, p.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let sources = self.shared.sources.lock().unwrap();
        for uuid in sources.keys().chain(self.settings.player_volumes.keys()) {
            names.entry(*uuid).or_insert_with(|| {
                fmt(
                    strings().audio_player,
                    &[&format!("{:08x}", uuid & 0xFFFF_FFFF)],
                )
            });
        }
        drop(sources);
        let now = Instant::now();
        let talking = self.shared.talking.lock().unwrap().clone();
        let activity = self.shared.activity.lock().unwrap().clone();
        let players = self.shared.players.lock().unwrap().clone();
        let listener = *self.shared.listener.lock().unwrap();
        let known = |uuid: u128| {
            self.session.as_ref().is_some_and(|session| {
                session.states.contains_key(&uuid)
                    || session
                        .secret
                        .as_ref()
                        .is_some_and(|secret| secret.player == uuid)
            })
        };
        let mut rows: Vec<_> = names
            .into_iter()
            .map(|(uuid, name)| ui::VolumeRow {
                uuid,
                category: None,
                name,
                description: None,
                icon: None,
                head: known(uuid),
                indented: false,
                volume: self
                    .settings
                    .player_volumes
                    .get(&uuid)
                    .copied()
                    .unwrap_or(100),
                speaking: talking
                    .get(&uuid)
                    .is_some_and(|(at, _)| now - *at < Duration::from_millis(300)),
                activity: activity.get(&uuid).map_or(0, |a| a.count),
                distance: players.get(&uuid).map(|at| {
                    (0..3)
                        .map(|axis| (at[axis] - listener.eye[axis]).powi(2))
                        .sum::<f64>()
                        .sqrt()
                }),
            })
            .collect();
        rows.sort_by(|a, b| {
            b.speaking
                .cmp(&a.speaking)
                .then_with(|| b.activity.cmp(&a.activity))
                .then_with(|| {
                    a.distance
                        .unwrap_or(f64::INFINITY)
                        .total_cmp(&b.distance.unwrap_or(f64::INFINITY))
                })
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.uuid.cmp(&b.uuid))
        });
        if let Some(session) = &self.session {
            let categories = &session.categories;
            let mut roots: Vec<_> = categories
                .values()
                .filter(|category| {
                    category.parent.as_ref().is_none_or(|parent| {
                        categories
                            .get(parent)
                            .is_none_or(|category| category.parent.is_some())
                    })
                })
                .collect();
            roots.sort_by_cached_key(|category| category.name.to_lowercase());
            for root in roots {
                let mut children: Vec<_> = categories
                    .values()
                    .filter(|category| category.parent.as_deref() == Some(root.id.as_str()))
                    .collect();
                children.sort_by_cached_key(|category| category.name.to_lowercase());
                for (category, indented) in std::iter::once((root, false))
                    .chain(children.into_iter().map(|category| (category, true)))
                {
                    rows.push(ui::VolumeRow {
                        uuid: 0,
                        category: Some(category.id.clone()),
                        name: category.name.clone(),
                        description: category.description.clone(),
                        icon: category.icon.clone(),
                        head: false,
                        indented,
                        volume: self
                            .settings
                            .category_volumes
                            .get(&category.id)
                            .copied()
                            .unwrap_or(100),
                        speaking: false,
                        activity: 0,
                        distance: None,
                    });
                }
            }
        }
        if let Some(order) = &self.volume_order {
            let rank: HashMap<_, _> = order
                .iter()
                .enumerate()
                .map(|(index, key)| (key.clone(), index))
                .collect();
            rows.sort_by_key(|row| rank.get(&row.key()).copied().unwrap_or(order.len()));
        }
        rows
    }

    pub(super) fn view(&self, hotkeys: Vec<(String, String)>) -> ui::View {
        let session = self.session.as_ref();
        let screen = self.menu.screen;
        let connected = session.is_some_and(|s| s.secret.is_some())
            && *self.shared.status.lock().unwrap() == Status::Connected;
        let recording = self.shared.recording.lock().unwrap().clone();
        let can_invite = connected && session.is_some_and(|session| session.group.is_some());
        let invite_players = if screen == ui::MenuScreen::Invite {
            session
                .map(|session| {
                    let own = session.secret.as_ref().map(|secret| secret.player);
                    let mut players: Vec<_> = session
                        .states
                        .values()
                        .filter(|player| {
                            Some(player.uuid) != own
                                && !player.disconnected
                                && player.group != session.group
                                && valid_player_name(&player.name)
                        })
                        .map(|player| ui::InviteRow {
                            uuid: player.uuid,
                            name: player.name.clone(),
                        })
                        .collect();
                    players.sort_by_cached_key(|player| player.name.to_lowercase());
                    players
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut groups: Vec<ui::GroupRow> = session
            .filter(|_| matches!(screen, ui::MenuScreen::Main | ui::MenuScreen::Groups))
            .map(|s| {
                let mut members = s.memberships();
                s.groups
                    .values()
                    .filter(|g| match screen {
                        ui::MenuScreen::Main => s.group == Some(g.id),
                        _ => !g.hidden || s.group == Some(g.id),
                    })
                    .map(|g| ui::GroupRow {
                        id: g.id,
                        name: g.name.clone(),
                        has_password: g.has_password,
                        members: members.remove(&g.id).unwrap_or_default(),
                        ours: s.group == Some(g.id),
                    })
                    .collect()
            })
            .unwrap_or_default();
        groups.sort_by_key(|g| (!g.ours, g.name.to_lowercase()));
        ui::View {
            status: self.status_line(),
            settings: self.settings.clone(),
            level_db: if connected || self.mic_test.is_some() {
                self.shared.level()
            } else {
                IDLE_LEVEL_DB
            },
            speech: if connected || self.mic_test.is_some() {
                self.shared.speech()
            } else {
                0.0
            },
            mic_test: self.mic_test.is_some(),
            speaker_test: self.speaker_test.is_some(),
            connected,
            recording_allowed: connected
                && session
                    .and_then(|s| s.secret.as_ref())
                    .is_some_and(|secret| secret.allow_recording),
            recording: recording.as_ref().map(|recording| recording.duration()),
            groups_enabled: session
                .and_then(|s| s.secret.as_ref())
                .is_some_and(|s| s.groups),
            groups,
            hotkeys: if screen == ui::MenuScreen::Settings {
                hotkeys
            } else {
                Vec::new()
            },
            devices: if screen == ui::MenuScreen::Settings {
                self.device_list.clone().unwrap_or_default()
            } else {
                Default::default()
            },
            volume_sources: if screen == ui::MenuScreen::Volumes {
                self.volume_sources()
            } else {
                Vec::new()
            },
            can_invite,
            invite_players,
        }
    }

    /// What a click or Enter in the menu asks of the voice chat.
    pub(super) fn menu_action(&mut self, action: ui::Action) {
        use ui::Action as A;
        let was_settings = self.menu.screen == ui::MenuScreen::Settings;
        let action = self.menu.act(action);
        if was_settings && self.menu.screen != ui::MenuScreen::Settings {
            self.stop_audio_tests();
        }
        let Some(action) = action else {
            return;
        };
        let group_name = |v: &Voice, id: u128| {
            v.session
                .as_ref()
                .and_then(|s| s.groups.get(&id))
                .map(|g| (g.name.clone(), g.has_password))
        };
        match action {
            A::Mode => self.click(0),
            A::Mute => self.click(1),
            A::Disable => self.click(2),
            A::Volume(d) => {
                self.settings.volume = (self.settings.volume as i32 + d).clamp(0, 200) as u32;
                self.save();
            }
            A::PlayerVolume(uuid, volume) => {
                self.settings.player_volumes.insert(uuid, volume.min(200));
                self.save();
            }
            A::CategoryVolume(id, volume) => {
                self.settings.category_volumes.insert(id, volume.min(200));
                self.save();
            }
            A::Gain(d) if !self.settings.auto_gain => {
                self.settings.mic_gain = (self.settings.mic_gain as i32 + d).clamp(25, 500) as u32;
                self.save();
            }
            A::ToggleNoise => {
                self.settings.noise_suppression = !self.settings.noise_suppression;
                self.save();
            }
            A::ToggleAutoGain => {
                self.settings.auto_gain = !self.settings.auto_gain;
                self.save();
            }
            A::ToggleMicTest => self.toggle_mic_test(),
            A::ToggleSpeakerTest => self.toggle_speaker_test(),
            A::ToggleRecording => self.toggle_recording(),
            A::OutputBuffer(change) => {
                self.settings.output_buffer =
                    (self.settings.output_buffer as i32 + change).clamp(1, 8) as u32;
                self.save();
            }
            A::TogglePacketBuffering => {
                self.settings.packet_buffering = !self.settings.packet_buffering;
                self.save();
            }
            A::PickSpatial(mode) => {
                self.settings.spatial_mode = mode;
                self.save();
            }
            A::PickActivation(activation) => {
                self.settings.activation = activation;
                self.save();
            }
            A::PickDevice { input, name } => {
                if input {
                    self.settings.input_device = name;
                } else {
                    self.settings.output_device = name;
                }
                self.save();
                self.restart_audio();
            }
            A::ThresholdAt(frac) => {
                self.set_threshold(frac);
                self.save();
            }
            A::Invite(id) => {
                let name = self
                    .session
                    .as_ref()
                    .and_then(|session| session.states.get(&id))
                    .map(|player| player.name.clone());
                if let Some(name) = name {
                    self.commands.push(format!("voicechat invite {name}"));
                    self.menu
                        .say(fmt(strings().invite_sending, &[&name]), false);
                    self.menu.screen = ui::MenuScreen::Groups;
                }
            }
            A::Join(id) => match group_name(self, id) {
                Some((_, true)) => {
                    self.menu.joining = Some(id);
                    self.menu.join_password.clear();
                    self.menu.focus = Some(ui::Field::JoinPassword);
                }
                Some((name, false)) => {
                    self.send(proto::join_group(id, None));
                    self.menu.say(fmt(strings().joining, &[&name]), false);
                }
                None => {}
            },
            A::JoinWithPassword => {
                let Some(id) = self.menu.joining.take() else {
                    return;
                };
                let password = std::mem::take(&mut self.menu.join_password);
                self.menu.focus = None;
                if password.is_empty() {
                    self.menu.say(strings().type_password_first, true);
                    self.menu.joining = Some(id);
                    self.menu.focus = Some(ui::Field::JoinPassword);
                    return;
                }
                let name = group_name(self, id).map(|(n, _)| n).unwrap_or_default();
                self.send(proto::join_group(id, Some(&password)));
                self.menu.say(fmt(strings().joining, &[&name]), false);
            }
            A::Leave => {
                self.send(proto::leave_group());
                self.menu.say(strings().leaving, false);
            }
            A::Create => {
                let name = self.menu.name.trim().to_owned();
                if name.is_empty() {
                    self.menu.say(strings().type_name_first, true);
                    self.menu.focus = Some(ui::Field::Name);
                    return;
                }
                if self.session.as_ref().is_none_or(|s| s.secret.is_none()) {
                    self.menu.say(strings().not_connected, true);
                    return;
                }
                let password = std::mem::take(&mut self.menu.password);
                let password = (!password.is_empty()).then_some(password);
                self.send(proto::create_group(
                    &name,
                    password.as_deref(),
                    self.menu.kind,
                ));
                self.menu.name.clear();
                self.menu.focus = None;
                self.menu.creating = false;
                self.menu.say(fmt(strings().creating, &[&name]), false);
            }
            _ => {}
        }
    }
}

/// Opens the menu, opened by a key typing `opened_by`.
pub fn menu_open(opened_by: Option<char>) {
    voice().menu.open(opened_by);
}

pub fn menu_is_open() -> bool {
    voice().menu.open
}

/// The game's screen is (`ours`) or isn't the menu.
pub fn menu_sync(ours: bool) {
    let mut v = voice();
    v.menu.sync_open(ours);
    if !ours {
        v.stop_audio_tests();
    }
}

/// Whether the game should close the menu now (once).
pub fn menu_take_close() -> bool {
    let mut v = voice();
    let close = v.menu.take_close();
    if close {
        v.stop_audio_tests();
    }
    close
}

/// Draws the menu; `hotkeys` are what each key does and its key's name.
pub fn menu_draw(
    size: [f32; 2],
    mouse: [f32; 2],
    measure: &dyn Fn(&str) -> f32,
    hotkeys: Vec<(String, String)>,
) -> Vec<ui::Draw> {
    let mut v = voice();
    if v.speaker_test
        .is_some_and(|started| started.elapsed() >= testing::SPEAKER_DURATION)
    {
        v.speaker_test = None;
    }
    if v.menu.screen == ui::MenuScreen::Settings
        && (v.device_list.is_none()
            || v.devices_scanned
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(1)))
    {
        v.device_list = Some(audio::list_devices());
        v.devices_scanned = Some(Instant::now());
    }
    if v.menu.screen == ui::MenuScreen::Volumes {
        if v.volume_order.is_none() {
            v.volume_order = Some(
                v.volume_sources()
                    .into_iter()
                    .map(|row| row.key())
                    .collect(),
            );
        }
    } else {
        v.volume_order = None;
    }
    let view = v.view(hotkeys);
    v.menu.draw(&view, size, mouse, measure)
}

pub fn menu_click(at: [f32; 2]) {
    let mut v = voice();
    if let Some(action) = v.menu.hit(at) {
        if !matches!(&action, ui::Action::Focus(_)) {
            v.ui_click = true;
        }
        v.menu_action(action);
    }
}

pub fn take_ui_click() -> bool {
    std::mem::take(&mut voice().ui_click)
}

pub fn menu_drag(at: [f32; 2]) {
    let mut v = voice();
    match v.menu.drag(at) {
        Some(ui::Action::ThresholdAt(frac)) => v.set_threshold(frac),
        Some(ui::Action::PlayerVolume(uuid, volume)) => {
            v.settings.player_volumes.insert(uuid, volume);
            v.apply_controls();
        }
        Some(ui::Action::CategoryVolume(id, volume)) => {
            v.settings.category_volumes.insert(id, volume);
            v.apply_controls();
        }
        _ => {}
    }
}

pub fn menu_release() {
    let mut v = voice();
    if v.menu.end_drag() {
        v.save();
    }
}

/// A key on the menu: `menu_key` (the open key) closes it unless a field
/// takes the typing.
pub fn menu_key(key: &str, shift: bool, menu_key: &str) {
    let mut v = voice();
    if key == menu_key && !v.menu.typing() {
        v.menu.close();
        return;
    }
    if let Some(action) = v.menu.key(key, shift) {
        v.menu_action(action);
    }
}

pub fn menu_char(c: char) {
    voice().menu.char_typed(c);
}

pub fn menu_scroll(steps: f64) {
    voice().menu.scroll_by(steps.signum() as i32);
}

fn valid_player_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 16
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// `key.keyboard.v` → `v`: the character a key types, for single letters
/// and digits.
pub fn key_char(key: &str) -> Option<char> {
    let name = key.strip_prefix("key.keyboard.")?;
    let mut chars = name.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

/// Loads the stored settings before the first world, for the settings page.
/// `key.keyboard.caps.lock` → `Caps Lock`.
pub fn key_label(key: &str) -> String {
    let name = key
        .strip_prefix("key.keyboard.")
        .or_else(|| key.strip_prefix("key.mouse."))
        .unwrap_or(key);
    if name == "unknown" {
        return strings().not_bound.to_owned();
    }
    name.split('.')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}
