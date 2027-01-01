// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// ClientConfig.java, with the Java defaults.

use puzzleslib::anchor_point::AnchorPoint;
use puzzleslib::config::{ConfigSpec, ConfigType, Entry, INT_ANY, Kind, Value};

use crate::config::head_rotation::HeadRotation;
use crate::paper_doll::CONFIG;

/// Every `@Config` field, in the order Forge Config API Port writes the file.
pub fn spec() -> ConfigSpec {
    let int = Kind::Int { min: INT_ANY.0, max: INT_ANY.1 };
    ConfigSpec {
        config_type: ConfigType::Client,
        entries: vec![
            Entry::new("first_person_only", &["Only show the paper doll when in first-person mode."], Kind::Bool, Value::Bool(true)),
            Entry::new("scale", &["Scale of the paper doll. Also affected by video settings GUI scale."], Kind::Int { min: 1, max: 24 }, Value::Int(4)),
            Entry::new("anchor_point", &["Define a position on the screen to align the paper doll display to."], Kind::Enum { names: &AnchorPoint::NAMES }, Value::Enum(0)),
            Entry::new("offset_y", &["Offset on y-axis from the original doll position."], int.clone(), Value::Int(0)).slider(-200.0, 200.0),
            Entry::new("display_time", &["Amount of ticks the paper doll will be kept on screen after its display conditions are no longer met. Set to 0 to always display the doll."], Kind::Int { min: 0, max: INT_ANY.1 }, Value::Int(15)).slider(0.0, 200.0),
            Entry::new("offset_x", &["Offset on x-axis from the original doll position."], int, Value::Int(0)).slider(-200.0, 200.0),
            Entry::new("model_transparency", &["Control the alpha value used when rendering the paper doll display."], Kind::Double { min: 0.05, max: 1.0 }, Value::Double(1.0)),
            // HeadMovement
            Entry::new("head_movement.max_rotation_yaw", &["The maximum position in degrees on the y-axis away from looking straight the paper doll head can be moved to."], Kind::Double { min: 0.0, max: 90.0 }, Value::Double(30.0)),
            Entry::new("head_movement.default_rotation", &["The default position in degrees the paper doll head will slowly rotate back towards after movement."], Kind::Double { min: 0.0, max: 45.0 }, Value::Double(15.0)),
            Entry::new("head_movement.max_rotation_pitch", &["The maximum position in degrees on the x-axis away from looking straight the paper doll head can be moved to."], Kind::Double { min: 0.0, max: 90.0 }, Value::Double(30.0)),
            Entry::new("head_movement.rotation_axis", &["Set the axis the player head may follow movement on."], Kind::Enum { names: &HeadRotation::NAMES }, Value::Enum(0)),
            // DisplayActions
            Entry::new("display_actions.flying", &["Display paper doll while flying in creative mode."], Kind::Bool, Value::Bool(true)),
            Entry::new("display_actions.sprinting", &["Display paper doll while sprinting."], Kind::Bool, Value::Bool(true)),
            Entry::new("display_actions.swimming", &["Display paper doll while swimming in water."], Kind::Bool, Value::Bool(true)),
            Entry::new("display_actions.gliding", &["Display paper doll while gliding using an elytra."], Kind::Bool, Value::Bool(true)),
            Entry::new("display_actions.crouching", &["Display paper doll while crouching."], Kind::Bool, Value::Bool(true)),
            Entry::new("display_actions.spin_attacking", &["Display paper doll while spin attacking with a trident."], Kind::Bool, Value::Bool(false)),
            Entry::new("display_actions.using_item", &["Display paper doll while using an item like a bow."], Kind::Bool, Value::Bool(false)),
            Entry::new("display_actions.riding", &["Display paper doll while riding a vehicle."], Kind::Bool, Value::Bool(false)),
            Entry::new("display_actions.crawling", &["Display paper doll while crawling in a tight space."], Kind::Bool, Value::Bool(true)),
        ],
    }
}

pub struct DisplayActions {
    pub sprinting: bool,
    pub swimming: bool,
    pub crawling: bool,
    pub crouching: bool,
    pub flying: bool,
    pub gliding: bool,
    pub riding: bool,
    pub spin_attacking: bool,
    pub using_item: bool,
}

pub struct HeadMovement {
    pub rotation_axis: HeadRotation,
    pub default_rotation: f64,
    pub max_rotation_yaw: f64,
    pub max_rotation_pitch: f64,
}

pub struct ClientConfig {
    pub display_actions: DisplayActions,
    pub scale: i32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub display_time: i32,
    pub anchor_point: AnchorPoint,
    pub first_person_only: bool,
    pub head_movement: HeadMovement,
    pub model_transparency: f64,
}

impl ClientConfig {
    /// `PaperDoll.CONFIG.get(ClientConfig.class)`.
    pub fn get() -> ClientConfig {
        let c = &*CONFIG;
        ClientConfig {
            display_actions: DisplayActions {
                sprinting: c.get_bool("display_actions.sprinting"),
                swimming: c.get_bool("display_actions.swimming"),
                crawling: c.get_bool("display_actions.crawling"),
                crouching: c.get_bool("display_actions.crouching"),
                flying: c.get_bool("display_actions.flying"),
                gliding: c.get_bool("display_actions.gliding"),
                riding: c.get_bool("display_actions.riding"),
                spin_attacking: c.get_bool("display_actions.spin_attacking"),
                using_item: c.get_bool("display_actions.using_item"),
            },
            scale: c.get_int("scale"),
            offset_x: c.get_int("offset_x"),
            offset_y: c.get_int("offset_y"),
            display_time: c.get_int("display_time"),
            anchor_point: AnchorPoint::from_ordinal(c.get_enum("anchor_point")),
            first_person_only: c.get_bool("first_person_only"),
            head_movement: HeadMovement {
                rotation_axis: HeadRotation::from_ordinal(c.get_enum("head_movement.rotation_axis")),
                default_rotation: c.get_double("head_movement.default_rotation"),
                max_rotation_yaw: c.get_double("head_movement.max_rotation_yaw"),
                max_rotation_pitch: c.get_double("head_movement.max_rotation_pitch"),
            },
            model_transparency: c.get_double("model_transparency"),
        }
    }

    pub fn is_always_displayed(&self) -> bool {
        self.display_time == 0
    }
}
