//! `client/gui/ArmorStandScreen`.

use std::f64::consts::PI;

use cloth::gfx::{Cx, Gfx, KeyEvent, MouseEvent, colored};
use cloth::widgets::EditBox;
use mod_api::{Compound, Tag};
use mod_api::{ClientHost, GameMode, Text};

use crate::client::data::{ArmorStandData, KEYS, floats};
use crate::client::send;
use crate::client::state::{self, ClientStand};
use crate::client::widgets::{Btn, LockBtn, NumField, SpriteBtn, Toggle, WHITE, red, tr};
use crate::{nbt, reference};

pub const VERSION: &str = "16.0.2";

const LABELS: [&str; 8] =
    ["invisible", "base_plate", "gravity", "show_arms", "small", "name_visible", "rotation", "scale"];
const SIDE_LABELS: [&str; 7] = ["head", "body", "left_leg", "right_leg", "left_arm", "right_arm", "position"];

/// Where a click on a button goes.
pub enum Nav {
    Stay,
    Poses,
    Save,
    Glow { groups: bool },
    Close,
}

/// The widgets in the order the screen adds them, which clicks follow.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Widget {
    Name,
    Rename,
    Toggle(usize),
    Rotation,
    Size,
    Pose(usize),
    Poses,
    Copy,
    Paste,
    Save,
    Sprite(usize),
    Lock,
    Done,
    Cancel,
    Glow,
    Group,
}

struct Widgets {
    name: EditBox,
    rename: Btn,
    toggles: Vec<Toggle>,
    rotation: NumField,
    size: NumField,
    poses: Vec<NumField>,
    poses_button: Btn,
    copy: Btn,
    paste: Btn,
    save: Btn,
    sprites: Vec<SpriteBtn>,
    lock: LockBtn,
    done: Btn,
    cancel: Btn,
    glow: Btn,
    group: Btn,
}

const MIRROR_POSE: usize = 0;
const MIRROR_LEGS: usize = 1;
const MIRROR_ARMS: usize = 2;
const SWAP_TO_HEAD: usize = 3;
const SWAP_HANDS: usize = 4;
const BLOCK: usize = 5;
const ITEM: usize = 6;
const TOOL: usize = 7;

pub struct StandScreen {
    pub id: u32,
    /// The stand as last seen: a stand that is gone keeps its last values.
    last: ClientStand,
    original_position: [f64; 3],
    old_name: String,
    changed_name: String,
    data: ArmorStandData,
    initial: ArmorStandData,
    pub disabled: Vec<String>,
    pub min_scale: f64,
    pub max_scale: f64,
    allow_scrolling: bool,
    pub group: String,
    last_send_offset: [f64; 3],
    pub recorded: Vec<Compound>,
    snapshots: Vec<ClientStand>,
    widgets: Option<Widgets>,
    focus: Option<Widget>,
    width: i32,
    height: i32,
}

/// `Mth.roundToward`.
fn round_toward(value: i32, factor: i32) -> i32 {
    // `positiveCeilDiv(value, factor) * factor`
    -(-value).div_euclid(factor) * factor
}

impl StandScreen {
    pub fn new(cx: &Cx, stand: ClientStand, disabled: Vec<String>, min_scale: f64, max_scale: f64) -> Self {
        let old_name = stand.name.clone().unwrap_or_else(|| cx.string(&tr("armorposer.gui.title")));
        let mut tag = stand.save();
        if nbt::compound(&tag, "Pose").is_none_or(Compound::is_empty) {
            // `ArmorUtil.writeAllPoses`.
            let mut pose = Compound::default();
            for (key, part) in ["Head", "Body", "LeftArm", "RightArm", "LeftLeg", "RightLeg"].iter().zip(stand.pose) {
                nbt::put(&mut pose, key, Tag::List(part.iter().map(|v| nbt::float_tag(*v)).collect()));
            }
            nbt::put(&mut tag, "Pose", Tag::Compound(pose));
        }
        let mut data = ArmorStandData::default();
        data.read(&tag);
        let mut screen = StandScreen {
            id: stand.id,
            original_position: stand.position,
            changed_name: old_name.clone(),
            old_name,
            data,
            initial: ArmorStandData::default(),
            disabled,
            min_scale,
            max_scale,
            allow_scrolling: crate::config::general("allowScrolling"),
            group: String::new(),
            last_send_offset: [0.0; 3],
            recorded: Vec::new(),
            snapshots: Vec::new(),
            widgets: None,
            focus: None,
            width: 0,
            height: 0,
            last: stand,
        };
        screen.set_initial();
        screen
    }

    fn set_initial(&mut self) {
        let written = self.data.write();
        self.initial.read(&written);
    }

    pub fn set_group(&mut self, group: &str) {
        self.group = group.to_owned();
        self.set_initial();
    }

    pub fn stand(&mut self) -> ClientStand {
        if let Some(now) = state::stand(self.id) {
            self.last = now;
        }
        self.last.clone()
    }

    pub fn offset(&mut self) -> [f64; 3] {
        let at = self.stand().position;
        std::array::from_fn(|i| at[i] - self.original_position[i])
    }

    pub fn set_last_send_offset(&mut self, offset: [f64; 3]) {
        self.last_send_offset = offset;
    }

    fn disabled(&self, feature: &str) -> bool {
        self.disabled.iter().any(|d| d == feature)
    }

    fn has_levels(host: &dyn ClientHost) -> bool {
        let Some(player) = host.local_player() else { return false };
        player.game_mode(host) == Some(GameMode::Creative) || player.experience(host).is_some_and(|e| e.level >= 1)
    }

    /// The screen is shown again: `init` builds its widgets from the data.
    pub fn reset(&mut self) {
        self.widgets = None;
        self.focus = None;
    }

    /// `resize` keeps the typed name.
    pub fn resize(&mut self, cx: &Cx, width: i32, height: i32) {
        if (width, height) == (self.width, self.height) && self.widgets.is_some() {
            return;
        }
        let name = self.widgets.as_ref().map(|w| w.name.value());
        self.init(cx, width, height);
        if let Some(name) = name
            && let Some(w) = &mut self.widgets
        {
            w.name.set_value(&name);
            self.name_changed(cx);
        }
    }

    fn init(&mut self, cx: &Cx, width: i32, height: i32) {
        (self.width, self.height) = (width, height);
        self.focus = None;
        let stand = self.stand();

        let mut name = EditBox::new("", 100, 20);
        name.dim = cloth::gfx::Dim::new(width / 2 - cx.str_width(&self.old_name) / 2, 10, 100, 20);
        name.bordered = false;
        name.max_length = 50;
        name.text_color = WHITE;
        name.set_value(&self.old_name);

        let mut rename = Btn::new(width / 2, 24, 40, 20, tr("armorposer.gui.label.rename"))
            .tip(tr("armorposer.gui.tooltip.rename"));
        rename.visible = false;
        rename.button.active = false;

        let toggles = (0..6)
            .map(|i| {
                let mut toggle = Toggle::new(110, 20 + i as i32 * 22, self.data.boolean_value(i));
                let key = LABELS[i];
                toggle.btn.tooltip = Some(tr(&format!("armorposer.gui.tooltip.{key}")));
                if self.disabled(key) {
                    toggle.btn.button.active = false;
                    toggle.btn.tooltip = Some(red(tr(&format!("armorposer.gui.tooltip.{key}.disabled"))));
                }
                toggle
            })
            .collect();

        let mut rotation = NumField::number(111, 21 + 6 * 22, 38, 17);
        rotation.set_value(self.data.rotation as i32 as f32);
        rotation.set_max_length(4);
        rotation.tooltip = Some(tr("armorposer.gui.tooltip.rotation"));
        if self.disabled("rotation") {
            (rotation.edit.editable, rotation.active) = (false, false);
            rotation.tooltip = Some(red(tr("armorposer.gui.tooltip.rotation.disabled")));
        }

        let mut size = NumField::size(111, 20 + 7 * 22, 38, 17, self.min_scale, self.max_scale);
        size.set_value(stand.scale);
        size.set_max_length(4);
        size.tooltip = Some(tr("armorposer.gui.tooltip.scale"));
        if self.disabled("resize") {
            (size.edit.editable, size.active) = (false, false);
            size.tooltip = Some(red(tr("armorposer.gui.tooltip.size.disabled")));
        }

        let left = width - 120;
        let poses = (0..21usize)
            .map(|i| {
                let (column, row) = ((i % 3) as i32, (i / 3) as i32);
                let mut field = NumField::number(1 + left + column * 35, 21 + row * 22, 28, 17);
                field.set_value(self.data.pose[i] as i32 as f32);
                field.set_max_length(4);
                let last_row = i >= 18;
                if last_row {
                    field.make_position();
                }
                let axis = ["x", "y", "z"][i % 3];
                let what = if last_row { "position" } else { "rotation" };
                field.tooltip = Some(tr(&format!("armorposer.gui.tooltip.{axis}_{what}")));
                if last_row && self.disabled("position") {
                    (field.edit.editable, field.active) = (false, false);
                    field.tooltip = Some(red(tr("armorposer.gui.tooltip.position.disabled")));
                }
                field
            })
            .collect();

        let y = height / 4 + 134;
        let button = |x: i32, y: i32, w: i32, label: &str, tip: &str| {
            Btn::new(x, y, w, 20, tr(&format!("armorposer.gui.label.{label}")))
                .tip(tr(&format!("armorposer.gui.tooltip.{tip}")))
        };
        let poses_button = button(20, y, 130, "poses", "poses");
        let copy = button(20, y + 22, 42, "copy", "copy");
        let paste = button(64, y + 22, 42, "paste", "paste");
        let save = button(108, y + 22, 42, "save", "save");

        let right = width - 20;
        let slot = |left: i32| right - 22 * left + 4;
        let tip = |key: &str| tr(&format!("armorposer.gui.tooltip.{key}"));
        let mut sprites = vec![
            SpriteBtn::new(slot(9), y, "mirror_pose", (8, 13), false, tip("mirror")),
            SpriteBtn::new(slot(8), y, "mirror_legs", (14, 14), false, tip("mirror_legs")),
            SpriteBtn::new(slot(7), y, "mirror_arms", (15, 14), false, tip("mirror_arms")),
            SpriteBtn::new(slot(6), y, "swap_to_head", (15, 13), false, tip("swap_head")),
            SpriteBtn::new(slot(5), y, "mirror_hands", (17, 14), false, tip("swap_hands")),
            SpriteBtn::new(slot(4), y, "block", (13, 12), true, tip("block")),
            SpriteBtn::new(
                slot(3),
                y,
                "item",
                (7, 9),
                true,
                tip("item").append(Text::literal("\n")).append(colored(tip("item2"), "gray")),
            ),
            SpriteBtn::new(slot(2), y, "tool", (10, 12), true, tip("tool")),
        ];
        if self.disabled("align") {
            sprites[BLOCK].alpha = 0.5;
            for i in [BLOCK, ITEM, TOOL] {
                sprites[i].btn.button.active = false;
                sprites[i].btn.tooltip = Some(red(tip("align.disabled")));
            }
        }
        let lock = LockBtn {
            btn: Btn::new(slot(1), y, 20, 20, Text::literal("")).tip(tip("lock")),
            locked: self.data.boolean_value(6),
        };
        let done = Btn::new(right - (2 * 96 + 2), y + 22, 97, 20, tr("gui.done"));
        let cancel = Btn::new(right - 95, y + 22, 97, 20, tr("gui.cancel"));
        let glow = Btn::new(0, 0, 16, 16, Text::literal("\u{1F4A1}")).tip(tip("glow"));
        let group = Btn::new(18, 0, 16, 16, Text::literal("G")).tip(tip("group"));

        self.widgets = Some(Widgets {
            name,
            rename,
            toggles,
            rotation,
            size,
            poses,
            poses_button,
            copy,
            paste,
            save,
            sprites,
            lock,
            done,
            cancel,
            glow,
            group,
        });
        if !self.group.trim().is_empty() {
            // `snapshotGroupMembers`.
            self.snapshots = state::groups::members(&self.group).iter().filter_map(|u| state::stand_by_uuid(*u)).collect();
        }
    }

    /// `updateRenameButton`, on every change of the name.
    fn name_changed(&mut self, cx: &Cx) {
        let Some(w) = &mut self.widgets else { return };
        self.changed_name = w.name.value();
        if self.old_name != self.changed_name {
            w.rename.visible = true;
            if cx.host.local_player().is_some() {
                if Self::has_levels(cx.host) {
                    w.rename.button.active = true;
                } else {
                    w.rename.button.active = false;
                    w.rename.tooltip = Some(red(tr("armorposer.gui.tooltip.rename.disabled")));
                }
            }
        } else {
            w.rename.visible = false;
            w.rename.button.active = false;
            w.rename.tooltip = Some(tr("armorposer.gui.tooltip.rename"));
        }
    }

    /// `writeFieldsToNBT`; the position is what changed since the last write.
    pub fn write_fields(&mut self) -> Compound {
        let Some(w) = &self.widgets else { return Compound::default() };
        let mut c = Compound::default();
        let toggle = |i: usize| w.toggles[i].value;
        for (key, value) in [
            ("Invisible", toggle(0)),
            ("NoBasePlate", !toggle(1)),
            ("NoGravity", !toggle(2)),
            ("ShowArms", toggle(3)),
            ("Small", toggle(4)),
            ("CustomNameVisible", toggle(5)),
            ("Invulnerable", w.lock.locked),
        ] {
            nbt::put(&mut c, key, nbt::boolean_tag(value));
        }
        nbt::put(&mut c, "DisabledSlots", Tag::Int(if w.lock.locked { 4144959 } else { 0 }));
        nbt::put(&mut c, "Scale", nbt::double_tag(f64::from(w.size.float())));
        nbt::put(&mut c, "Rotation", Tag::List(vec![nbt::float_tag(w.rotation.float()), nbt::float_tag(0.0)]));
        let mut pose = Compound::default();
        for (i, key) in KEYS.iter().enumerate() {
            let part = (0..3).map(|j| nbt::float_tag(w.poses[i * 3 + j].float())).collect();
            nbt::put(&mut pose, key, Tag::List(part));
        }
        nbt::put(&mut c, "Pose", Tag::Compound(pose));
        let at: [f64; 3] = std::array::from_fn(|i| f64::from(w.poses[18 + i].float()));
        let moved = std::array::from_fn(|i| at[i] - self.last_send_offset[i]);
        nbt::put(&mut c, "Move", nbt::vector(moved));
        self.last_send_offset = at;
        c
    }

    /// `textFieldUpdated`.
    pub fn fields_updated(&mut self, cx: &Cx) {
        let fields = self.write_fields();
        self.update_entity(cx, &fields);
    }

    /// `updateEntity`: this stand, or every loaded stand of the group being edited.
    pub fn update_entity(&mut self, cx: &Cx, changes: &Compound) {
        if self.group.trim().is_empty() {
            let stand = self.stand();
            send::sync(cx.host, &stand, changes);
            return;
        }
        self.data.read(changes);
        let mut difference = self.data.difference(&self.initial);
        if let Some(Tag::List(values)) = nbt::get(changes, "Move") {
            let moved: Vec<f64> = values.iter().filter_map(nbt::number).collect();
            if moved.len() == 3 && moved.iter().map(|v| v * v).sum::<f64>() > 1e-9 {
                nbt::put(&mut difference, "Move", nbt::vector([moved[0], moved[1], moved[2]]));
            }
        }
        let members = state::groups::members(&self.group);
        let Some(player) = cx.host.local_player() else { return };
        if members.is_empty() {
            let group = Text::literal(self.group.clone());
            let message = Text::translate("armorposer.gui.group.empty", vec![group]);
            state::show_overlay(red(message));
            self.set_group("");
            return;
        }
        let near = nearby(player.entity().position(cx.host), 128.0);
        let stands: Vec<&ClientStand> = members.iter().filter_map(|u| near.iter().find(|s| s.uuid == *u)).collect();
        if stands.is_empty() {
            let group = Text::literal(self.group.clone());
            let message = Text::translate("armorposer.gui.group.none_loaded", vec![group]);
            state::show_overlay(colored(message, "yellow"));
            return;
        }
        if difference.is_empty() {
            return;
        }
        let written = self.data.write();
        self.initial.read(&written);
        for stand in stands {
            send::sync(cx.host, stand, &difference);
        }
    }

    /// `readFieldsFromNBT`.
    pub fn read_fields(&mut self, changes: &Compound) {
        let mut tag = self.data.write();
        nbt::merge(&mut tag, changes);
        self.data.read(&tag);
        let scale = f64::from(self.stand().scale);
        let Some(w) = &mut self.widgets else { return };
        for (i, key) in ["Invisible", "NoBasePlate", "NoGravity", "ShowArms", "Small", "CustomNameVisible"].iter().enumerate()
        {
            w.toggles[i].set(nbt::boolean(changes, key));
        }
        w.lock.locked = nbt::boolean(changes, "Invulnerable");
        w.size.set_double(nbt::double_or(changes, "Scale", scale));
        if let Some([yaw, _]) = floats::<2>(nbt::get(changes, "Rotation")) {
            w.rotation.set_value(yaw);
        }
        let empty = Compound::default();
        let pose = nbt::compound(changes, "Pose").unwrap_or(&empty);
        for (i, key) in KEYS.iter().enumerate() {
            let part = floats::<3>(nbt::get(pose, key)).unwrap_or_default();
            for (j, value) in part.into_iter().enumerate() {
                w.poses[i * 3 + j].set_value(value);
            }
        }
        if let Some(Tag::List(values)) = nbt::get(changes, "Move") {
            let offset: Vec<f64> = values.iter().filter_map(nbt::number).collect();
            if offset.len() == 3 {
                for i in 0..3 {
                    self.last_send_offset[i] += offset[i];
                    w.poses[18 + i].set_double(self.last_send_offset[i]);
                }
            }
        }
    }

    pub fn set_pose_field(&mut self, i: usize, value: f32) {
        if let Some(w) = &mut self.widgets {
            w.poses[i].set_value(value);
        }
    }

    fn pose_part(&self, part: usize) -> [f32; 3] {
        self.widgets.as_ref().map_or([0.0; 3], |w| std::array::from_fn(|j| w.poses[part * 3 + j].float()))
    }

    /// The mirrored `from` written to `to`: x kept, y and z turned round.
    fn mirror_into(&mut self, to: usize, from: [f32; 3]) {
        let flip = |v: f32| if v != 0.0 { -v } else { 0.0 };
        for (j, value) in [from[0], flip(from[1]), flip(from[2])].into_iter().enumerate() {
            self.set_pose_field(to * 3 + j, value);
        }
    }

    fn mirror_pair(&mut self, left: usize, right: usize) {
        let (a, b) = (self.pose_part(left), self.pose_part(right));
        self.mirror_into(left, b);
        self.mirror_into(right, a);
    }

    fn rotation_value(&self) -> f32 {
        self.widgets.as_ref().map_or(0.0, |w| w.rotation.float())
    }

    /// The three align buttons: the stand is set so that its hand sits in the middle of the block.
    fn align(&mut self, cx: &Cx, sprite: usize) {
        let position = self.stand().position;
        let desired = |value: f64, desired: f64| desired - (value - value.trunc()).abs();
        // The pose, the offsets, and what each facing adds to them.
        let (pose, base, turns): (&str, [f64; 3], [(f64, f64); 2]) = match sprite {
            BLOCK => (reference::ALIGNED_BLOCK_POSE, [1.0725, -0.655, 0.852], [(-0.7, 1.18), (0.7, -1.18)]),
            ITEM if cx.has_shift_down() => {
                (reference::ALIGNED_UPRIGHT_ITEM_POSE, [0.86, -1.41, -0.0625], [(1.12, 0.74), (-1.12, -0.74)])
            }
            ITEM => (reference::ALIGNED_FLAT_ITEM_POSE, [0.886, -0.78, 0.205], [(0.59, 0.78), (-0.59, -0.78)]),
            _ => (reference::ALIGNED_TOOL_POSE, [0.33, -1.285, 0.059999], [(0.88, -0.34), (-0.88, 0.34)]),
        };
        let [mut x, y, mut z] = std::array::from_fn(|i| desired(position[i], base[i]));
        let degree = round_toward(self.rotation_value() as i32, 90);
        match degree {
            90 => (x, z) = (z + turns[0].0, -x + turns[0].1),
            -180 => (x, z) = (-x, -z),
            -90 => (x, z) = (-z + turns[1].0, x + turns[1].1),
            _ => {}
        }
        let Some(tag) = nbt::parse(pose) else { return };
        self.read_fields(&tag);
        let mut action = Compound::default();
        nbt::put(&mut action, "Type", Tag::String("align".into()));
        nbt::put(&mut action, "PoseTag", Tag::Compound(tag));
        self.recorded.push(action);
        if let Some(w) = &mut self.widgets {
            for i in [0, 2, 3] {
                w.toggles[i].set(true);
            }
            w.rotation.set_value(degree as f32);
        }
        for (i, value) in [x, y, z].into_iter().enumerate() {
            if let Some(w) = &mut self.widgets {
                w.poses[18 + i].set_double(value);
            }
        }
        self.fields_updated(cx);
    }

    pub fn record_swap(&mut self, action: i32) {
        let mut tag = Compound::default();
        nbt::put(&mut tag, "Type", Tag::String("swap".into()));
        let name = if action == send::SWAP_WITH_HEAD { "SWAP_WITH_HEAD" } else { "SWAP_HANDS" };
        nbt::put(&mut tag, "Action", Tag::String(name.into()));
        self.recorded.push(tag);
    }

    fn press(&mut self, cx: &Cx, widget: Widget) -> Nav {
        match widget {
            Widget::Rename => {
                if Self::has_levels(cx.host) && self.old_name != self.changed_name {
                    let stand = self.stand();
                    send::rename(cx.host, &stand, &self.changed_name);
                    self.old_name = self.changed_name.clone();
                    self.name_changed(cx);
                }
            }
            Widget::Toggle(i) => {
                if let Some(w) = &mut self.widgets {
                    let value = !w.toggles[i].value;
                    w.toggles[i].set(value);
                }
                self.fields_updated(cx);
            }
            Widget::Poses => return Nav::Poses,
            Widget::Save => return Nav::Save,
            Widget::Glow => return Nav::Glow { groups: false },
            Widget::Group => return Nav::Glow { groups: true },
            Widget::Copy => {
                let text = nbt::to_snbt(&self.write_fields());
                let _ = &text;
            }
            Widget::Paste => {}
            Widget::Sprite(MIRROR_POSE) => {
                for part in [0, 1] {
                    let values = self.pose_part(part);
                    self.mirror_into(part, values);
                }
                self.mirror_pair(2, 3);
                self.mirror_pair(4, 5);
                self.fields_updated(cx);
            }
            Widget::Sprite(MIRROR_LEGS) => {
                self.mirror_pair(2, 3);
                self.fields_updated(cx);
            }
            Widget::Sprite(MIRROR_ARMS) => {
                self.mirror_pair(4, 5);
                self.fields_updated(cx);
            }
            Widget::Sprite(sprite @ (SWAP_TO_HEAD | SWAP_HANDS)) => {
                let action = if sprite == SWAP_TO_HEAD { send::SWAP_WITH_HEAD } else { send::SWAP_HANDS };
                let stand = self.stand();
                send::swap(cx.host, &stand, action);
                self.record_swap(action);
            }
            Widget::Sprite(sprite) => self.align(cx, sprite),
            Widget::Lock => {
                if let Some(w) = &mut self.widgets {
                    w.lock.locked = !w.lock.locked;
                }
                self.fields_updated(cx);
            }
            Widget::Done => {
                self.fields_updated(cx);
                return Nav::Close;
            }
            Widget::Cancel => {
                if let Some(w) = &mut self.widgets {
                    for field in &mut w.poses[18..] {
                        field.set_value(0.0);
                    }
                }
                let original = self.data.write();
                if !self.group.trim().is_empty() {
                    let stand = self.stand();
                    send::sync(cx.host, &stand, &original);
                    for snapshot in &self.snapshots {
                        if state::stand_by_uuid(snapshot.uuid).is_some() {
                            send::sync(cx.host, snapshot, &snapshot.save());
                        }
                    }
                } else {
                    self.fields_updated(cx);
                    // `fields_updated` leaves the data alone, so this is what the screen opened with.
                    self.update_entity(cx, &original);
                }
                self.recorded.clear();
                return Nav::Close;
            }
            Widget::Name | Widget::Rotation | Widget::Size | Widget::Pose(_) => {}
        }
        Nav::Stay
    }

    /// The order the screen's children were added in.
    fn order() -> impl Iterator<Item = Widget> {
        [Widget::Name, Widget::Rename]
            .into_iter()
            .chain((0..6).map(Widget::Toggle))
            .chain([Widget::Rotation, Widget::Size])
            .chain((0..21).map(Widget::Pose))
            .chain([Widget::Poses, Widget::Copy, Widget::Paste, Widget::Save])
            .chain((0..8).map(Widget::Sprite))
            .chain([Widget::Lock, Widget::Done, Widget::Cancel, Widget::Glow, Widget::Group])
    }

    fn button(w: &mut Widgets, widget: Widget) -> Option<&mut Btn> {
        Some(match widget {
            Widget::Rename => &mut w.rename,
            Widget::Toggle(i) => &mut w.toggles[i].btn,
            Widget::Poses => &mut w.poses_button,
            Widget::Copy => &mut w.copy,
            Widget::Paste => &mut w.paste,
            Widget::Save => &mut w.save,
            Widget::Sprite(i) => &mut w.sprites[i].btn,
            Widget::Lock => &mut w.lock.btn,
            Widget::Done => &mut w.done,
            Widget::Cancel => &mut w.cancel,
            Widget::Glow => &mut w.glow,
            Widget::Group => &mut w.group,
            Widget::Name | Widget::Rotation | Widget::Size | Widget::Pose(_) => return None,
        })
    }

    /// `setFocused`: the old widget lets go.
    fn set_focus(&mut self, cx: &Cx, focus: Option<Widget>) {
        let Some(w) = &mut self.widgets else { return };
        if self.focus != focus {
            match self.focus {
                Some(Widget::Name) => w.name.set_focused(cx, false),
                Some(Widget::Rotation) => w.rotation.set_focused(cx, false),
                Some(Widget::Size) => w.size.set_focused(cx, false),
                Some(Widget::Pose(i)) => w.poses[i].set_focused(cx, false),
                Some(other) => {
                    if let Some(b) = Self::button(w, other) {
                        b.button.focused = false;
                    }
                }
                None => {}
            }
        }
        self.focus = focus;
        match focus {
            Some(Widget::Name) => w.name.set_focused(cx, true),
            Some(Widget::Rotation) => w.rotation.set_focused(cx, true),
            Some(Widget::Size) => w.size.set_focused(cx, true),
            Some(Widget::Pose(i)) => w.poses[i].set_focused(cx, true),
            Some(other) => {
                if let Some(b) = Self::button(w, other) {
                    b.button.focused = true;
                }
            }
            None => {}
        }
    }

    pub fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> Nav {
        for widget in Self::order() {
            let Some(w) = &mut self.widgets else { break };
            let hit = match widget {
                Widget::Name => w.name.mouse_clicked(cx, e),
                Widget::Rotation => w.rotation.mouse_clicked(cx, e),
                Widget::Size => w.size.mouse_clicked(cx, e),
                Widget::Pose(i) => w.poses[i].mouse_clicked(cx, e),
                other => Self::button(w, other).is_some_and(|b| b.clicked(cx, e)),
            };
            if hit {
                self.set_focus(cx, Some(widget));
                return self.press(cx, widget);
            }
        }
        Nav::Stay
    }

    pub fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent) {
        let Some(w) = &mut self.widgets else { return };
        match self.focus {
            Some(Widget::Name) => w.name.mouse_dragged(cx, e),
            Some(Widget::Rotation) => w.rotation.edit.mouse_dragged(cx, e),
            Some(Widget::Size) => w.size.edit.mouse_dragged(cx, e),
            Some(Widget::Pose(i)) => w.poses[i].edit.mouse_dragged(cx, e),
            _ => {}
        }
    }

    pub fn mouse_scrolled(&mut self, cx: &Cx, amount: f64) {
        if !self.allow_scrolling || amount == 0.0 {
            return;
        }
        let step = (if cx.has_shift_down() { 10.0f32 } else { 1.0 }) * if amount > 0.0 { 1.0 } else { -1.0 };
        let Some(w) = &mut self.widgets else { return };
        if w.rotation.can_consume_input() {
            let value = (w.rotation.float() + step) as i32;
            w.rotation.set_value(value as f32);
            w.rotation.edit.move_to_start();
        } else if w.size.can_consume_input() {
            let value = (f64::from(w.size.float()) + f64::from(step * 0.1)) as f32;
            w.size.set_double(f64::from(value).clamp(self.min_scale, self.max_scale));
            w.size.edit.move_to_start();
        } else if let Some(field) = w.poses.iter_mut().find(|f| f.can_consume_input()) {
            let crate::client::widgets::Kind::Number { scroll, modulo, .. } = field.kind else { return };
            let value = (field.float() + step * scroll) % modulo;
            field.set_value(value);
            field.edit.move_to_start();
        } else {
            return;
        }
        self.fields_updated(cx);
    }

    pub fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> Nav {
        // The Java compares with 15, no key in 26.3: Tab walks the pose fields as it meant to.
        if e.name() == "tab" {
            if let Some(Widget::Pose(i)) = self.focus {
                self.fields_updated(cx);
                let next = if e.has_shift_down() { (i + 20) % 21 } else { (i + 1) % 21 };
                self.set_focus(cx, Some(Widget::Pose(next)));
                if let Some(w) = &mut self.widgets {
                    w.poses[next].edit.select_all_from_start();
                }
            }
            return Nav::Stay;
        }
        let Some(w) = &mut self.widgets else { return Nav::Stay };
        let handled = if w.name.key_pressed(cx, e) {
            self.name_changed(cx);
            true
        } else {
            w.rotation.key_pressed(cx, e)
                || w.size.key_pressed(cx, e)
                || w.poses.iter_mut().any(|f| f.key_pressed(cx, e))
        };
        if handled {
            self.fields_updated(cx);
            return Nav::Stay;
        }
        if e.name() == "escape" {
            return Nav::Close;
        }
        // A focused button is pressed by Enter and Space.
        if let Some(focus) = self.focus
            && let Some(w) = &mut self.widgets
            && Self::button(w, focus).is_some_and(|b| b.visible && b.button.key_pressed(cx, e))
        {
            return self.press(cx, focus);
        }
        Nav::Stay
    }

    pub fn char_typed(&mut self, cx: &Cx, c: char) {
        let Some(w) = &mut self.widgets else { return };
        let typed = if w.name.char_typed(cx, c) {
            self.name_changed(cx);
            true
        } else {
            w.rotation.char_typed(cx, c) || w.size.char_typed(cx, c) || w.poses.iter_mut().any(|f| f.char_typed(cx, c))
        };
        if typed {
            self.fields_updated(cx);
        }
    }

    /// `tick`: with gravity on, the height can't be typed (the stand would get stuck).
    fn tick(&mut self, cx: &Cx) {
        if self.disabled("position") {
            return;
        }
        let Some(w) = &mut self.widgets else { return };
        let gravity = w.toggles[2].value;
        w.poses[19].edit.editable = !gravity;
        if gravity {
            w.poses[19].set_focused(cx, false);
            w.poses[19].tooltip = Some(red(tr("armorposer.gui.tooltip.y_position.disabled")));
        } else {
            w.poses[19].tooltip = Some(tr("armorposer.gui.tooltip.y_position"));
        }
    }

    pub fn render(&mut self, g: &mut Gfx, hovered: &mut Option<Text>) {
        self.tick(g.cx);
        let width = self.width;
        let allow_scrolling = self.allow_scrolling;
        let group = self.group.clone();
        let Some(w) = &mut self.widgets else { return };
        w.rename.render(g, hovered);
        for toggle in &w.toggles {
            toggle.btn.render(g, hovered);
        }
        for button in [&w.poses_button, &w.copy, &w.paste, &w.save] {
            button.render(g, hovered);
        }
        for sprite in &w.sprites {
            sprite.render(g, hovered);
        }
        w.lock.render(g, hovered);
        for button in [&w.done, &w.cancel, &w.glow, &w.group] {
            button.render(g, hovered);
        }
        w.name.render(g, None);
        w.rotation.render(g, hovered);
        for field in &mut w.poses {
            field.render(g, hovered);
        }
        w.size.render(g, hovered);

        for (i, label) in LABELS.iter().enumerate() {
            g.text(&tr(&format!("armorposer.gui.label.{label}")), 20, 20 + i as i32 * 22 + 6, WHITE);
        }
        let left = width - 120;
        for (label, x) in [("X", 10), ("Y", 45), ("Z", 80)] {
            g.text(&Text::literal(label), left + x, 7, WHITE);
        }
        for (i, label) in SIDE_LABELS.iter().enumerate() {
            let text = tr(&format!("armorposer.gui.label.{label}"));
            let x = left - g.cx.width(&text) - 10;
            g.text(&text, x, 20 + i as i32 * 22 + 6, WHITE);
        }
        if allow_scrolling {
            let text = Text::translate("armorposer.gui.label.scroll", vec![Text::literal(VERSION)]);
            g.rotated(0.0, 0.0, (1.5708 * 180.0 / PI) as f32, |g| g.text(&text, 21, -width + 10, 0xFFAA_AAAA));
        }
        if !group.trim().is_empty() {
            let name = colored(Text::literal(group.clone()), state::groups::color(&group));
            g.text(&Text::translate("armorposer.gui.label.editing_group", vec![name]), 40, 4, WHITE);
        }
    }
}

/// The alive armor stands whose box meets the player's grown by `range`.
pub fn nearby(player: Option<[f64; 3]>, range: f64) -> Vec<ClientStand> {
    let Some(p) = player else { return Vec::new() };
    state::stands()
        .into_iter()
        .filter(|s| {
            let half = f64::from(if s.small { 0.25f32 } else { 0.5 } * s.scale) / 2.0;
            let tall = f64::from(if s.small { 0.9875f32 } else { 1.975 } * s.scale);
            let [x, y, z] = s.position;
            (x - p[0]).abs() < 0.3 + range + half
                && (z - p[2]).abs() < 0.3 + range + half
                && y < p[1] + 1.8 + range
                && y + tall > p[1] - range
        })
        .collect()
}
