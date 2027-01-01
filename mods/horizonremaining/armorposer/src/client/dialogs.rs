//! `client/gui/SavePoseScreen` and `DeletePoseScreen`.

use cloth::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent};
use cloth::widgets::EditBox;
use mod_api::Tag;
use mod_api::Text;

use crate::client::poses::Entry;
use crate::client::presets::{self, Pose};
use crate::client::stand::StandScreen;
use crate::client::widgets::{Btn, Toggle, WHITE, tr};
use crate::client::list;
use crate::nbt;

pub enum Nav {
    Stay,
    /// Back to the pose screen.
    Back,
    /// Escape: these screens have no `onClose` of their own.
    Close,
}

/// `extractTransparentBackground`.
fn dim(g: &mut Gfx) {
    g.fill_gradient(0, 0, g.cx.width, g.cx.height, 0xC010_1010, 0xD010_1010);
}

struct SaveWidgets {
    offset: Toggle,
    actions: Toggle,
    save: Btn,
    cancel: Btn,
    name: EditBox,
}

pub struct SaveScreen {
    has_offset: bool,
    has_actions: bool,
    widgets: Option<SaveWidgets>,
    size: (i32, i32),
}

impl SaveScreen {
    /// `updateState`.
    pub fn new(stand: &mut StandScreen) -> Self {
        SaveScreen {
            has_offset: stand.offset() != [0.0; 3],
            has_actions: !stand.recorded.is_empty(),
            widgets: None,
            size: (0, 0),
        }
    }

    fn init(&mut self, cx: &Cx, width: i32, height: i32) {
        self.size = (width, height);
        let (x, y) = (width / 2, height / 2);
        let mut offset = Toggle::new(x + 30, y - 72, false);
        offset.btn.tooltip = Some(tr("armorposer.gui.tooltip.include_offset"));
        offset.btn.button.active = self.has_offset;
        let mut actions = Toggle::new(x + 30, y - 50, false);
        actions.btn.tooltip = Some(tr("armorposer.gui.tooltip.include_actions"));
        actions.btn.button.active = self.has_actions;
        let save = Btn::new(x - 66, y + 3, 60, 20, tr("armorposer.gui.label.save"));
        let cancel = Btn::new(x - 4, y + 3, 60, 20, tr("gui.cancel"));
        let mut name = EditBox::new("", 180, 20);
        name.dim = Dim::new(x - 90, y - 24, 180, 20);
        name.max_length = 31;
        name.text_color = WHITE;
        name.set_focused(cx, true);
        self.widgets = Some(SaveWidgets { offset, actions, save, cancel, name });
    }

    fn save_pose(&mut self, cx: &Cx, stand: &mut StandScreen) {
        let Some(w) = &self.widgets else { return };
        let mut pose = stand.write_fields();
        if w.offset.value {
            nbt::put(&mut pose, "Move", nbt::vector(stand.offset()));
        }
        if w.actions.value && !stand.recorded.is_empty() {
            let actions = stand.recorded.iter().map(|a| Tag::Compound(a.clone())).collect();
            nbt::put(&mut pose, "Actions", Tag::List(actions));
        }
        // The Java writes back the list it last read, which is empty if the poses screen was
        // never opened: the file is read first, so no saved pose is lost.
        let mut poses = presets::load(cx.host);
        poses.push(Pose { name: w.name.value(), data: nbt::to_snbt(&pose) });
        presets::save(cx.host, &poses);
    }

    pub fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent, stand: &mut StandScreen) -> Nav {
        let Some(w) = &mut self.widgets else { return Nav::Stay };
        if w.offset.btn.clicked(cx, e) {
            let value = !w.offset.value;
            w.offset.set(value);
        } else if w.actions.btn.clicked(cx, e) {
            let value = !w.actions.value;
            w.actions.set(value);
        } else if w.save.button.dim.contains(e.x, e.y) && !w.name.value().is_empty() && e.button == 0 {
            cx.play_down_sound();
            self.save_pose(cx, stand);
            return Nav::Back;
        } else if w.cancel.clicked(cx, e) {
            return Nav::Back;
        } else {
            w.name.mouse_clicked(cx, e);
        }
        Nav::Stay
    }

    pub fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> Nav {
        if let Some(w) = &mut self.widgets
            && w.name.key_pressed(cx, e)
        {
            return Nav::Stay;
        }
        if e.name() == "escape" { Nav::Close } else { Nav::Stay }
    }

    pub fn char_typed(&mut self, cx: &Cx, c: char) {
        if let Some(w) = &mut self.widgets {
            w.name.char_typed(cx, c);
        }
    }

    pub fn render(&mut self, g: &mut Gfx, hovered: &mut Option<Text>) {
        let (width, height) = (g.cx.width, g.cx.height);
        if self.widgets.is_none() || self.size != (width, height) {
            self.init(g.cx, width, height);
        }
        let (has_offset, has_actions) = (self.has_offset, self.has_actions);
        let Some(w) = &mut self.widgets else { return };
        dim(g);
        w.save.button.active = !w.name.value().is_empty();
        w.offset.btn.render(g, hovered);
        w.actions.btn.render(g, hovered);
        w.save.render(g, hovered);
        w.cancel.render(g, hovered);
        let (x, y) = (width / 2, height / 2);
        g.centered_text(&tr("armorposer.gui.save_pose.title"), x, 20, WHITE);
        let gray = 0xFFAA_AAAA;
        g.text_shadow(&tr("armorposer.gui.save_pose.include_offset"), x - 60, y - 66, if has_offset { WHITE } else { gray }, false);
        g.text_shadow(&tr("armorposer.gui.save_pose.include_actions"), x - 60, y - 46, if has_actions { WHITE } else { gray }, false);
        w.name.render(g, None);
    }
}

pub struct DeleteScreen {
    pub pose: Entry,
}

impl DeleteScreen {
    fn buttons(width: i32, height: i32) -> [Btn; 2] {
        let (x, y) = (width / 2, height / 2);
        [Btn::new(x - 66, y + 3, 60, 20, tr("gui.yes")), Btn::new(x - 4, y + 3, 60, 20, tr("gui.no"))]
    }

    pub fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> Nav {
        let [yes, no] = Self::buttons(cx.width, cx.height);
        if yes.clicked(cx, e) {
            // `removePose`: by name, whatever the case.
            let mut poses = presets::load(cx.host);
            let name = self.pose.raw.to_lowercase();
            poses.retain(|p| p.name.to_lowercase() != name);
            presets::save(cx.host, &poses);
            return Nav::Back;
        }
        if no.clicked(cx, e) { Nav::Back } else { Nav::Stay }
    }

    pub fn render(&mut self, g: &mut Gfx, hovered: &mut Option<Text>) {
        let (width, height) = (g.cx.width, g.cx.height);
        dim(g);
        for button in Self::buttons(width, height) {
            button.render(g, hovered);
        }
        if let Some(tag) = self.pose.tag() {
            let mut tag = tag;
            nbt::put(&mut tag, "NoBasePlate", nbt::boolean_tag(true));
            nbt::put(&mut tag, "ShowArms", nbt::boolean_tag(true));
            list::preview(g, &tag, width / 2 - 5, height / 2 - 10);
        }
        g.centered_text(&tr("armorposer.gui.delete_poose.title"), width / 2, 20, WHITE);
        g.centered_text(&tr("armorposer.gui.delete_poose.message"), width / 2, 40, 0xFFAA_0000);
    }
}
