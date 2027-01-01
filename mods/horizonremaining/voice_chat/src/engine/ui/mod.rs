//! The voice chat menu (V): the connection, the controls, the hotkeys and the
//! groups, drawn on the designer's own grey panels (shipped in the icon
//! resource pack). It lays itself out from a [`View`] of the voice chat each
//! frame and keeps only what is typed and focused. Every label is localised
//! through [`crate::i18n`].
use crate::i18n::strings;
use crate::{Activation, Settings, SpatialMode};

mod groups;
mod main;
mod settings;
mod volumes;
mod widgets;

use widgets::{Out, draw_tooltip, inside, slider_fraction};

#[cfg(test)]
mod tests;

/// What a hook draws, in GUI pixels. `Sprite` blits part of a texture (a
/// designer panel, an icon), `Fill` draws solid rectangles and `Label` draws text.
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Fill([f32; 4], u32),
    Label(String, [f32; 2], u32, bool),
    /// Part `src` (`[x, y, w, h]` in the sprite's own pixels) of sprite
    /// `name`, stretched into `dst` (GUI pixels). Maps to `native_sprite`.
    Sprite {
        name: String,
        src: [f32; 4],
        dst: [f32; 4],
    },
    /// A player's skin face by UUID, drawn with the game's player-face renderer.
    PlayerFace {
        uuid: u128,
        dst: [f32; 4],
    },
}

/// Which screen of the menu is showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuScreen {
    Main,
    Settings,
    Groups,
    Volumes,
    Invite,
    Advanced,
}

// `#[default]` is not a trusted attribute for the horizon-mod surface scanner,
// so keeping it here would mark every API struct named in this file as built field by field.
#[allow(clippy::derivable_impls)]
impl Default for MenuScreen {
    fn default() -> Self {
        Self::Main
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Mute,
    Disable,
    Mode,
    Volume(i32),
    PlayerVolume(u128, u32),
    CategoryVolume(String, u32),
    Gain(i32),
    ToggleNoise,
    ToggleAutoGain,
    ToggleMicTest,
    ToggleSpeakerTest,
    ToggleRecording,
    OutputBuffer(i32),
    TogglePacketBuffering,
    OpenCombo(ComboKind),
    ScrollCombo(i32),
    PickActivation(Activation),
    PickSpatial(SpatialMode),
    PickGroupKind(i16),
    /// Pointer on the level meter; the fraction along its handle track
    /// (0.0 = quiet, 1.0 = loud).
    ThresholdAt(f32),
    /// Pick a device from the open list; `None` is the OS default.
    PickDevice {
        input: bool,
        name: Option<String>,
    },
    Join(u128),
    Invite(u128),
    JoinWithPassword,
    CancelJoin,
    Leave,
    Focus(Field),
    Create,
    ShowCreate,
    CancelCreate,
    Close,
    /// Navigate to another screen, handled inside the menu (not by the session).
    Open(MenuScreen),
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Password,
    JoinPassword,
    Search,
    InviteSearch,
}

/// Which list a combobox opens under its face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComboKind {
    InputDevice,
    OutputDevice,
    Activation,
    Spatial,
    GroupKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ComboState {
    kind: ComboKind,
    scroll: usize,
}

/// A player the current group can invite.
#[derive(Clone, Debug, PartialEq)]
pub struct InviteRow {
    pub uuid: u128,
    pub name: String,
}

/// A group as the menu lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupRow {
    pub id: u128,
    pub name: String,
    pub has_password: bool,
    pub members: Vec<String>,
    pub ours: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum VolumeKey {
    Source(u128),
    Category(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct VolumeRow {
    pub uuid: u128,
    pub category: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub icon: Option<Box<[u32; 256]>>,
    pub head: bool,
    pub indented: bool,
    pub volume: u32,
    pub speaking: bool,
    pub activity: u32,
    pub distance: Option<f64>,
}

impl VolumeRow {
    pub fn key(&self) -> VolumeKey {
        self.category
            .clone()
            .map_or(VolumeKey::Source(self.uuid), VolumeKey::Category)
    }
}

/// The voice chat as the menu shows it this frame.
pub struct View {
    pub status: (String, u32),
    pub settings: Settings,
    pub level_db: f32,
    pub speech: f32,
    pub mic_test: bool,
    pub speaker_test: bool,
    pub connected: bool,
    pub recording_allowed: bool,
    pub recording: Option<std::time::Duration>,
    pub groups_enabled: bool,
    pub groups: Vec<GroupRow>,
    /// The hotkeys: what each does and the key bound to it, already named.
    pub hotkeys: Vec<(String, String)>,
    /// Input and output device names for the settings screen.
    pub devices: (Vec<String>, Vec<String>),
    pub volume_sources: Vec<VolumeRow>,
    pub can_invite: bool,
    pub invite_players: Vec<InviteRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub rect: [f32; 4],
    pub action: Action,
}

pub const NAME_MAX: usize = crate::proto::MAX_GROUP_NAME;
const PASSWORD_MAX: usize = crate::proto::MAX_GROUP_PASSWORD;
const SEARCH_MAX: usize = 48;

#[derive(Default)]
pub struct Menu {
    pub open: bool,
    pub screen: MenuScreen,
    close_requested: bool,
    pub name: String,
    pub password: String,
    pub kind: i16,
    pub focus: Option<Field>,
    /// The password group being joined, and what is typed for it.
    pub joining: Option<u128>,
    pub creating: bool,
    pub join_password: String,
    pub message: Option<(String, u32)>,
    volume_search: String,
    invite_search: String,
    scroll: usize,
    threshold_drag: bool,
    volume_drag: Option<VolumeKey>,
    combo: Option<ComboState>,
    /// The character of the key that opened the menu, typed with it.
    skip_char: Option<char>,
    widgets: Vec<Widget>,
}

impl Menu {
    pub fn open(&mut self, opened_by: Option<char>) {
        self.open = true;
        self.screen = MenuScreen::Main;
        self.skip_char = opened_by;
        self.message = None;
    }

    pub fn reset(&mut self) {
        self.open = false;
        self.screen = MenuScreen::Main;
        self.focus = None;
        self.joining = None;
        self.creating = false;
        self.join_password.clear();
        self.volume_search.clear();
        self.invite_search.clear();
        self.combo = None;
        self.threshold_drag = false;
        self.volume_drag = None;
        self.skip_char = None;
        self.widgets.clear();
    }

    pub fn close(&mut self) {
        self.reset();
        self.close_requested = true;
    }

    pub fn take_close(&mut self) -> bool {
        std::mem::take(&mut self.close_requested)
    }

    /// The game's screen is (`ours`) or isn't the menu: forget a menu the
    /// game closed.
    pub fn sync_open(&mut self, ours: bool) {
        if !ours && self.open {
            self.reset();
        }
    }

    /// The action under the pointer, from the last frame drawn.
    pub fn hit(&self, at: [f32; 2]) -> Option<Action> {
        self.widgets
            .iter()
            .rev()
            .find(|w| inside(w.rect, at))
            .map(|w| match &w.action {
                Action::ThresholdAt(_) => Action::ThresholdAt(slider_fraction(w.rect, at)),
                Action::PlayerVolume(uuid, _) => Action::PlayerVolume(
                    *uuid,
                    (slider_fraction(w.rect, at) * 200.0).round() as u32,
                ),
                Action::CategoryVolume(id, _) => Action::CategoryVolume(
                    id.clone(),
                    (slider_fraction(w.rect, at) * 200.0).round() as u32,
                ),
                other => other.clone(),
            })
    }

    /// Where the widget doing `action` was drawn last.
    #[cfg(test)]
    pub fn hit_rect(&self, action: &Action) -> Option<[f32; 4]> {
        self.widgets
            .iter()
            .find(|w| &w.action == action)
            .map(|w| w.rect)
    }

    pub fn drag(&self, at: [f32; 2]) -> Option<Action> {
        if self.threshold_drag {
            let rect = self
                .widgets
                .iter()
                .find(|w| matches!(w.action, Action::ThresholdAt(_)))?
                .rect;
            return Some(Action::ThresholdAt(slider_fraction(rect, at)));
        }
        let key = self.volume_drag.as_ref()?;
        let volume = |rect| (slider_fraction(rect, at) * 200.0).round() as u32;
        match key {
            VolumeKey::Source(uuid) => {
                let rect = self
                    .widgets
                    .iter()
                    .find(|w| matches!(w.action, Action::PlayerVolume(id, _) if id == *uuid))?
                    .rect;
                Some(Action::PlayerVolume(*uuid, volume(rect)))
            }
            VolumeKey::Category(category) => {
                let rect = self
                    .widgets
                    .iter()
                    .find(|w| matches!(&w.action, Action::CategoryVolume(id, _) if id == category))?
                    .rect;
                Some(Action::CategoryVolume(category.clone(), volume(rect)))
            }
        }
    }

    pub fn end_drag(&mut self) -> bool {
        let threshold = std::mem::take(&mut self.threshold_drag);
        let volume = self.volume_drag.take().is_some();
        threshold || volume
    }

    fn field_mut(&mut self, f: Field) -> &mut String {
        match f {
            Field::Name => &mut self.name,
            Field::Password => &mut self.password,
            Field::JoinPassword => &mut self.join_password,
            Field::Search => &mut self.volume_search,
            Field::InviteSearch => &mut self.invite_search,
        }
    }

    pub fn char_typed(&mut self, c: char) {
        if let Some(skip) = self.skip_char.take()
            && skip.eq_ignore_ascii_case(&c)
        {
            return;
        }
        let Some(f) = self.focus else { return };
        let max = match f {
            Field::Name => NAME_MAX,
            Field::Search | Field::InviteSearch => SEARCH_MAX,
            _ => PASSWORD_MAX,
        };
        let field = self.field_mut(f);
        let password = matches!(f, Field::Password | Field::JoinPassword);
        if !c.is_control() && field.chars().count() < max && !(password && c == ' ') {
            field.push(c);
        }
    }

    /// Editing keys. Returns the action Enter asks for, if any.
    pub fn key(&mut self, key: &str, shift: bool) -> Option<Action> {
        self.skip_char = None;
        match key {
            "key.keyboard.escape" => {
                if self.combo.is_some() {
                    self.combo = None;
                    return None;
                }
                if self.joining.is_some() {
                    return Some(Action::CancelJoin);
                }
                if self.focus.is_some() {
                    self.focus = None;
                    return None;
                }
                if self.creating {
                    self.creating = false;
                    return None;
                }
                // Escape on a sub-screen steps back to the main menu.
                if self.screen != MenuScreen::Main {
                    self.screen = MenuScreen::Main;
                    return None;
                }
                return Some(Action::Close);
            }
            "key.keyboard.backspace" => {
                if let Some(f) = self.focus {
                    self.field_mut(f).pop();
                }
            }
            "key.keyboard.tab" => {
                self.focus = if self.screen == MenuScreen::Volumes {
                    Some(Field::Search)
                } else if self.screen == MenuScreen::Invite {
                    Some(Field::InviteSearch)
                } else {
                    match (self.focus, shift) {
                        (Some(Field::JoinPassword), _) => Some(Field::JoinPassword),
                        (Some(Field::Name), false) | (Some(Field::Password), true) => {
                            Some(Field::Password)
                        }
                        _ => Some(Field::Name),
                    }
                };
                if self.joining.is_some() {
                    self.focus = Some(Field::JoinPassword);
                }
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => match self.focus {
                Some(Field::JoinPassword) => return Some(Action::JoinWithPassword),
                Some(Field::Search | Field::InviteSearch) | None => {}
                Some(_) => return Some(Action::Create),
            },
            "key.keyboard.up" => self.scroll = self.scroll.saturating_sub(1),
            "key.keyboard.down" => self.scroll += 1,
            _ => {}
        }
        None
    }

    /// Whether typing goes into a field, so other keys (the menu key) type.
    pub fn typing(&self) -> bool {
        self.focus.is_some()
    }

    pub fn scroll_by(&mut self, steps: i32) {
        if let Some(combo) = &mut self.combo {
            combo.scroll = (combo.scroll as i32 - steps).max(0) as usize;
            return;
        }
        self.scroll = (self.scroll as i32 - steps).max(0) as usize;
    }

    pub fn draw(
        &mut self,
        view: &View,
        size: [f32; 2],
        mouse: [f32; 2],
        measure: &dyn Fn(&str) -> f32,
    ) -> Vec<Draw> {
        let mut out = Out {
            draws: Vec::new(),
            widgets: Vec::new(),
            mouse,
            measure,
            tip: None,
        };
        out.fill([0.0, 0.0, size[0], size[1]], 0x8000_0000);
        match self.screen {
            MenuScreen::Main => self.draw_main(&mut out, view, size),
            MenuScreen::Settings
            | MenuScreen::Groups
            | MenuScreen::Volumes
            | MenuScreen::Invite
            | MenuScreen::Advanced => self.draw_sub(&mut out, view, size),
        }
        if let Some(tip) = out.tip.take() {
            draw_tooltip(&mut out, &tip, size);
        }
        self.widgets = out.widgets;
        out.draws
    }

    fn draw_sub(&mut self, out: &mut Out<'_>, view: &View, size: [f32; 2]) {
        let settings = self.screen == MenuScreen::Settings;
        let compact = settings && size[1] < 320.0;
        let narrow = matches!(
            self.screen,
            MenuScreen::Settings | MenuScreen::Volumes | MenuScreen::Invite | MenuScreen::Advanced
        );
        let w = (size[0] - 16.0)
            .min(if narrow { 320.0 } else { 340.0 })
            .max(if narrow { 220.0 } else { 240.0 });
        let h = if settings {
            if compact { 240.0 } else { 314.0 }
        } else if self.screen == MenuScreen::Advanced {
            160.0
        } else {
            (size[1] - 16.0).clamp(216.0, 240.0)
        };
        let x0 = ((size[0] - w) / 2.0).round();
        let y0 = ((size[1] - h) / 2.0).round();
        out.panel_sub([x0, y0, w, h]);

        let pad = 10.0;
        let title = match self.screen {
            MenuScreen::Settings => strings().settings,
            MenuScreen::Groups => strings().groups,
            MenuScreen::Volumes => strings().player_volumes,
            MenuScreen::Invite => strings().invite,
            MenuScreen::Advanced => strings().advanced,
            MenuScreen::Main => strings().voice_chat,
        };
        out.heading(title, x0 + pad, y0 + 7.0);
        if settings {
            out.button(
                [x0 + w - pad - 102.0, y0 + 5.0, 48.0, 14.0],
                strings().advanced,
                Action::Open(MenuScreen::Advanced),
                None,
            );
        }
        out.button(
            [x0 + w - pad - 48.0, y0 + 5.0, 48.0, 14.0],
            strings().back,
            Action::Back,
            None,
        );

        let cx = x0 + pad;
        let cw = w - pad * 2.0;
        match self.screen {
            MenuScreen::Settings => {
                self.draw_controls(out, view, cx, y0 + 22.0, cw, compact);
            }
            MenuScreen::Groups => self.draw_groups(out, view, cx, y0 + 24.0, cw, y0 + h - 8.0),
            MenuScreen::Volumes => self.draw_volumes(out, view, cx, y0 + 24.0, cw, y0 + h - 8.0),
            MenuScreen::Invite => self.draw_invites(out, view, cx, y0 + 24.0, cw, y0 + h - 8.0),
            MenuScreen::Advanced => self.draw_advanced(out, view, cx, y0 + 24.0, cw),
            MenuScreen::Main => {}
        }
        self.draw_combo(out, view);
    }

    /// What a click on the menu's own parts does; the rest is the voice
    /// chat's to do (returned).
    pub fn act(&mut self, action: Action) -> Option<Action> {
        if self.combo.is_some() && !matches!(action, Action::OpenCombo(_) | Action::ScrollCombo(_))
        {
            self.combo = None;
        }
        match action {
            Action::Focus(f) => self.focus = Some(f),
            Action::ThresholdAt(frac) => {
                self.threshold_drag = true;
                return Some(Action::ThresholdAt(frac));
            }
            Action::PlayerVolume(uuid, volume) => {
                self.volume_drag = Some(VolumeKey::Source(uuid));
                return Some(Action::PlayerVolume(uuid, volume));
            }
            Action::CategoryVolume(id, volume) => {
                self.volume_drag = Some(VolumeKey::Category(id.clone()));
                return Some(Action::CategoryVolume(id, volume));
            }
            Action::PickGroupKind(kind) => {
                self.kind = kind.rem_euclid(3);
                self.combo = None;
            }
            Action::ShowCreate => {
                self.creating = true;
                self.focus = Some(Field::Name);
                self.message = None;
                self.scroll = 0;
            }
            Action::CancelCreate => {
                self.creating = false;
                self.focus = None;
                self.message = None;
            }
            Action::OpenCombo(kind) => {
                self.focus = None;
                self.combo = match self.combo {
                    Some(combo) if combo.kind == kind => None,
                    _ => Some(ComboState { kind, scroll: 0 }),
                };
            }
            Action::ScrollCombo(d) => {
                if let Some(combo) = &mut self.combo {
                    combo.scroll = (combo.scroll as i64 + d as i64).max(0) as usize;
                }
            }
            Action::PickActivation(_) | Action::PickSpatial(_) | Action::PickDevice { .. } => {
                self.combo = None;
                self.focus = None;
                return Some(action);
            }
            Action::CancelJoin => {
                self.joining = None;
                self.join_password.clear();
                self.focus = None;
            }
            // Navigation between the menu's screens stays inside the menu.
            Action::Open(screen) => {
                self.screen = screen;
                self.focus = None;
                self.creating = false;
                self.message = None;
                self.combo = None;
                self.scroll = 0;
            }
            Action::Back => {
                if self.creating {
                    self.creating = false;
                } else {
                    self.screen = match self.screen {
                        MenuScreen::Advanced => MenuScreen::Settings,
                        MenuScreen::Invite => MenuScreen::Groups,
                        _ => MenuScreen::Main,
                    };
                }
                self.focus = None;
                self.combo = None;
            }
            Action::Close => self.close(),
            other => {
                if !matches!(other, Action::JoinWithPassword | Action::Create) {
                    self.focus = None;
                }
                return Some(other);
            }
        }
        None
    }

    pub fn say(&mut self, text: impl Into<String>, error: bool) {
        self.message = Some((text.into(), if error { 0xFF5555 } else { 0x55FF55 }));
    }
}
