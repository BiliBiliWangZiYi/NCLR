//! `util/ArmorStandData`: the values the pose screen works on.

use mod_api::{Compound, Tag};

use crate::nbt;

/// The order of `ArmorStandData.pose`, the screen's fields and the written tag.
pub const KEYS: [&str; 6] = ["Head", "Body", "LeftLeg", "RightLeg", "LeftArm", "RightArm"];

#[derive(Clone)]
pub struct ArmorStandData {
    pub invisible: bool,
    pub no_base_plate: bool,
    pub no_gravity: bool,
    pub show_arms: bool,
    pub small: bool,
    pub name_visible: bool,
    pub locked: bool,
    pub rotation: f32,
    pub pose: [f32; 3 * 7],
}

impl Default for ArmorStandData {
    fn default() -> Self {
        ArmorStandData {
            invisible: false,
            no_base_plate: false,
            no_gravity: false,
            show_arms: false,
            small: false,
            name_visible: true,
            locked: true,
            rotation: 0.0,
            pose: [0.0; 21],
        }
    }
}

/// A list of exactly `N` numbers, as `Vec2.CODEC` and `Rotations.CODEC` read one.
pub fn floats<const N: usize>(tag: Option<&Tag>) -> Option<[f32; N]> {
    let Some(Tag::List(values)) = tag else { return None };
    if values.len() != N {
        return None;
    }
    let mut out = [0.0; N];
    for (o, v) in out.iter_mut().zip(values) {
        *o = nbt::number(v)? as f32;
    }
    Some(out)
}

fn float_list(values: &[f32]) -> Tag {
    Tag::List(values.iter().map(|v| nbt::float_tag(*v)).collect())
}

impl ArmorStandData {
    pub fn boolean_value(&self, index: usize) -> bool {
        match index {
            0 => self.invisible,
            1 => !self.no_base_plate,
            2 => !self.no_gravity,
            3 => self.show_arms,
            4 => self.small,
            5 => self.name_visible,
            6 => self.locked,
            _ => false,
        }
    }

    pub fn read(&mut self, c: &Compound) {
        self.pose = [0.0; 21];
        self.invisible = nbt::boolean(c, "Invisible");
        self.no_base_plate = nbt::boolean(c, "NoBasePlate");
        self.no_gravity = nbt::boolean(c, "NoGravity");
        self.show_arms = nbt::boolean(c, "ShowArms");
        self.small = nbt::boolean(c, "Small");
        self.name_visible = nbt::boolean(c, "CustomNameVisible");
        self.locked = nbt::boolean(c, "Invulnerable");
        if let Some([yaw, _]) = floats::<2>(nbt::get(c, "Rotation")) {
            self.rotation = yaw;
        }
        if let Some(pose) = nbt::compound(c, "Pose") {
            for (i, key) in KEYS.iter().enumerate() {
                if let Some(tag) = nbt::get(pose, key) {
                    let part = floats::<3>(Some(tag)).unwrap_or_default();
                    self.pose[i * 3..i * 3 + 3].copy_from_slice(&part);
                }
            }
        }
    }

    fn write_flags(&self, c: &mut Compound) {
        nbt::put(c, "Invulnerable", nbt::boolean_tag(self.locked));
        nbt::put(c, "DisabledSlots", Tag::Int(if self.locked { 4144959 } else { 0 }));
    }

    pub fn write(&self) -> Compound {
        let mut c = Compound::default();
        for (key, value) in [
            ("Invisible", self.invisible),
            ("NoBasePlate", self.no_base_plate),
            ("NoGravity", self.no_gravity),
            ("ShowArms", self.show_arms),
            ("Small", self.small),
            ("CustomNameVisible", self.name_visible),
        ] {
            nbt::put(&mut c, key, nbt::boolean_tag(value));
        }
        self.write_flags(&mut c);
        nbt::put(&mut c, "Rotation", float_list(&[self.rotation, 0.0]));
        let mut pose = Compound::default();
        for (i, key) in KEYS.iter().enumerate() {
            nbt::put(&mut pose, key, float_list(&self.pose[i * 3..i * 3 + 3]));
        }
        nbt::put(&mut c, "Pose", Tag::Compound(pose));
        c
    }

    /// `getDifference`: only what changed since `initial`.
    pub fn difference(&self, initial: &ArmorStandData) -> Compound {
        let mut c = Compound::default();
        for (key, value, was) in [
            ("Invisible", self.invisible, initial.invisible),
            ("NoBasePlate", self.no_base_plate, initial.no_base_plate),
            ("NoGravity", self.no_gravity, initial.no_gravity),
            ("ShowArms", self.show_arms, initial.show_arms),
            ("Small", self.small, initial.small),
            ("CustomNameVisible", self.name_visible, initial.name_visible),
        ] {
            if value != was {
                nbt::put(&mut c, key, nbt::boolean_tag(value));
            }
        }
        if self.locked != initial.locked {
            self.write_flags(&mut c);
        }
        if self.rotation != initial.rotation {
            nbt::put(&mut c, "Rotation", float_list(&[self.rotation, 0.0]));
        }
        let mut pose = Compound::default();
        for (i, key) in KEYS.iter().enumerate() {
            let part = i * 3..i * 3 + 3;
            if self.pose[part.clone()] != initial.pose[part.clone()] {
                nbt::put(&mut pose, key, float_list(&self.pose[part]));
            }
        }
        if !pose.is_empty() {
            nbt::put(&mut c, "Pose", Tag::Compound(pose));
        }
        c
    }
}
